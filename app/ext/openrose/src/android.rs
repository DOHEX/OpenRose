//! The Java host on Android: `RoseHost` in `android/rose-host`.
//!
//! `RoseHost` is created once per process (by `RoseInitProvider`) and hands itself to
//! [`Java_io_github_dohex_openrose_android_RoseHost_nativeStart`]. From then on every
//! snapshot of the hub goes to `RoseHost.onSnapshot`, which starts and stops the
//! foreground service and draws the notifications. The other way round, the service
//! connects a remembered device (`nativeConnect`), switches the noise mode the system's own
//! headphone screens asked for (`nativeSetNoise`, through the LSPosed hooks) and reports the
//! companion associations (`nativeSetCompanions`) and the battery saver (`nativeSetBatteryRestricted`).
//! Java's methods are called on the object, never looked up by class name, so Rust threads
//! need no class loader.

use std::sync::{Mutex, OnceLock};

use jni::objects::{
    GlobalRef, JByteBuffer, JClass, JIntArray, JObject, JObjectArray, JString, JValue,
};
use jni::sys::jint;
use jni::{JNIEnv, JavaVM};
use nsh_core::prelude::PropEnum;
use tokio::sync::oneshot;

use crate::command::{CommandArg, CommandKind, next_noise_mode};
use crate::hub::{Hub, WriteReport, hub};
use crate::names::{NoiseModeName, WriteResult};
use crate::view::{CellView, HandoffView, ScopeApp, ScopeRestarted, Snapshot, model_by_key};

struct Host {
    vm: JavaVM,
    host: GlobalRef,
}

static HOST: OnceLock<Host> = OnceLock::new();

static SCAN_PENDING: Mutex<Option<oneshot::Sender<Option<String>>>> = Mutex::new(None);
const ON_SNAPSHOT: &str = "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;IIIILjava/lang/String;)V";
const ON_HANDOFF: &str =
    "(ZLjava/lang/String;ZILjava/lang/String;Ljava/lang/String;IIILjava/lang/String;)V";
const SET_COMPANION: &str =
    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;";
const OPEN_QR_SCANNER: &str = "()Ljava/lang/String;";
const OPEN_BATTERY_SETTINGS: &str = "()Ljava/lang/String;";
const SET_LANGUAGE: &str = "(Ljava/lang/String;)V";
const SET_PROMPT: &str = "(ZI)V";
const SET_OFF_AS_WIND: &str = "([Ljava/lang/String;)V";
const SCOPE_APPS: &str = "()[Ljava/lang/String;";
const RESTART_SCOPE: &str = "([Ljava/lang/String;)[Ljava/lang/String;";

/// Runs `f` with this thread attached to the VM (kept attached: hub and engine threads
/// live as long as the process) inside a local frame. A Java exception is cleared and
/// returned as the error.
fn with_host<T>(
    f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let host = HOST.get().ok_or("the Android host has not started")?;
    let mut env =
        host.vm.attach_current_thread_permanently().map_err(|e| format!("JNI attach: {e}"))?;
    let result = env.with_local_frame(16, |env| f(env, host.host.as_obj()));
    result.map_err(|e| {
        let _ = env.exception_clear();
        format!("JNI: {e}")
    })
}

/// `RoseHost.nativeStart(RoseHost)`: once per process.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeStart(
    env: JNIEnv,
    _class: JClass,
    host: JObject,
) {
    let started = (|| -> jni::errors::Result<Host> {
        Ok(Host { vm: env.get_java_vm()?, host: env.new_global_ref(host)? })
    })();
    let Ok(started) = started else {
        let _ = env.exception_clear();
        return;
    };
    if HOST.set(started).is_err() {
        return;
    }
    let hub = hub();
    hub.run(async move {
        let mut snapshots = hub.watch_snapshot();
        loop {
            let snapshot = snapshots.borrow_and_update().clone();
            let _ = report(&snapshot);
            if snapshots.changed().await.is_err() {
                break;
            }
        }
    });
}

/// `RoseHost.nativeStartHandoff(dir, name)`: once per process, with the app's files
/// directory and the device's name, so handoff answers claims with no screen open. The
/// saved case battery (`case_battery`) lives in the same directory.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeStartHandoff(
    mut env: JNIEnv,
    _class: JClass,
    dir: JString,
    name: JString,
) {
    let read = |env: &mut JNIEnv, s: &JString| env.get_string(s).map(String::from);
    let (Ok(dir), Ok(name)) = (read(&mut env, &dir), read(&mut env, &name)) else {
        let _ = env.exception_clear();
        return;
    };
    crate::case_battery::init(std::path::Path::new(&dir));
    crate::handoff::start(dir.into(), name);
}

/// Hands one snapshot to `RoseHost.onSnapshot(link, address, modelKey, modelName, left,
/// right, case, charging, noise)`; a battery slot the device did not report is -1, and
/// `charging` has bit 0 for the left earbud, bit 1 for the right one and bit 2 for the case.
fn report(snapshot: &Snapshot) -> Result<(), String> {
    let model_name = snapshot.model_key.as_deref().and_then(model_by_key).map(|m| m.display_name);
    let battery = snapshot.values.battery.as_ref();
    let percent = |cell: Option<&CellView>| cell.and_then(|c| c.percent).map_or(-1, |p| p as i32);
    let left = percent(battery.and_then(|b| b.left.as_ref()));
    let right = percent(battery.and_then(|b| b.right.as_ref()));
    let case = percent(battery.and_then(|b| b.case.as_ref()));
    let charges = |cell: Option<&CellView>| cell.and_then(|c| c.charging).unwrap_or(false);
    let charging = i32::from(charges(battery.and_then(|b| b.left.as_ref())))
        | i32::from(charges(battery.and_then(|b| b.right.as_ref()))) << 1
        | i32::from(charges(battery.and_then(|b| b.case.as_ref()))) << 2;
    with_host(|env, host| {
        let link = JObject::from(env.new_string(snapshot.link.js_name())?);
        let address = optional(env, snapshot.address.as_deref())?;
        let model_key = optional(env, snapshot.model_key.as_deref())?;
        let model_name = optional(env, model_name)?;
        let noise = optional(env, snapshot.values.noise_mode.map(|m| m.js_name()))?;
        env.call_method(
            host,
            "onSnapshot",
            ON_SNAPSHOT,
            &[
                JValue::Object(&link),
                JValue::Object(&address),
                JValue::Object(&model_key),
                JValue::Object(&model_name),
                JValue::Int(left),
                JValue::Int(right),
                JValue::Int(case),
                JValue::Int(charging),
                JValue::Object(&noise),
            ],
        )
        .map(drop)
    })?;
    if let Some(handoff) = snapshot.handoff.as_ref() {
        report_handoff(handoff)?;
    }
    Ok(())
}

/// Hands the handoff state to `RoseHost.onHandoff(...)`, which keeps the foreground service
/// running while paired devices exist and posts transient notices for handoff outcomes.
fn report_handoff(handoff: &HandoffView) -> Result<(), String> {
    let standby = handoff.error.is_none() && !handoff.peers.is_empty();
    let headphone_name = handoff
        .headphone
        .as_ref()
        .map(|hp| model_by_key(&hp.model_key).map_or(hp.model_key.as_str(), |m| m.display_name));
    let last = handoff.last.as_ref();
    let last_seq = last.map_or(0, |e| i32::try_from(e.seq).unwrap_or(i32::MAX));
    let last_kind = last.map(|e| e.kind.js_name());
    let last_peer = last.and_then(|e| e.peer.as_deref());
    let last_release_ms =
        last.and_then(|e| e.release_ms).map_or(-1, |ms| i32::try_from(ms).unwrap_or(i32::MAX));
    let last_connect_ms =
        last.and_then(|e| e.connect_ms).map_or(-1, |ms| i32::try_from(ms).unwrap_or(i32::MAX));
    let last_ok = last.and_then(|e| e.ok).map_or(-1, i32::from);
    let last_failure = last.and_then(|e| e.failure).map(|f| f.js_name());
    with_host(|env, host| {
        let headphone_name = optional(env, headphone_name)?;
        let last_kind = optional(env, last_kind)?;
        let last_peer = optional(env, last_peer)?;
        let last_failure = optional(env, last_failure)?;
        env.call_method(
            host,
            "onHandoff",
            ON_HANDOFF,
            &[
                JValue::Bool(u8::from(standby)),
                JValue::Object(&headphone_name),
                JValue::Bool(u8::from(handoff.claiming)),
                JValue::Int(last_seq),
                JValue::Object(&last_kind),
                JValue::Object(&last_peer),
                JValue::Int(last_release_ms),
                JValue::Int(last_connect_ms),
                JValue::Int(last_ok),
                JValue::Object(&last_failure),
            ],
        )
        .map(drop)
    })
}

fn optional<'local>(
    env: &mut JNIEnv<'local>,
    value: Option<&str>,
) -> jni::errors::Result<JObject<'local>> {
    match value {
        Some(value) => Ok(env.new_string(value)?.into()),
        None => Ok(JObject::null()),
    }
}

/// The noise mode whose TSX name (`PropEnum::js_name`) is `name`.
fn noise_by_name(name: &str) -> Option<NoiseModeName> {
    NoiseModeName::ALL.into_iter().find(|mode| mode.js_name() == name)
}

/// `RoseHost.nativeConnect(address, modelKey)`: connects a device the host remembers,
/// with no scan first. The outcome arrives as snapshots; false when no connect started
/// (a model key this version's table no longer has), so no snapshot will follow.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeConnect(
    mut env: JNIEnv,
    _class: JClass,
    address: JString,
    model_key: JString,
) -> jni::sys::jboolean {
    let read = |env: &mut JNIEnv, s: &JString| env.get_string(s).map(String::from);
    let (Ok(address), Ok(key)) = (read(&mut env, &address), read(&mut env, &model_key)) else {
        let _ = env.exception_clear();
        return jni::sys::JNI_FALSE;
    };
    let Some(model) = model_by_key(&key) else {
        return jni::sys::JNI_FALSE;
    };
    let hub = hub();
    hub.run(async move {
        let _ = hub.connect_model(address, model).await;
    });
    jni::sys::JNI_TRUE
}

/// `RoseHost.nativeDisconnect()`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeDisconnect(
    _env: JNIEnv,
    _class: JClass,
) {
    let hub = hub();
    hub.run(hub.disconnect());
}

/// `RoseHost.nativeCycleNoise()`: the notification's noise button. The new mode arrives as
/// snapshots once the device reports it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeCycleNoise(
    _env: JNIEnv,
    _class: JClass,
) {
    let hub = hub();
    hub.run(cycle_noise(hub));
}

/// Switches to the next noise mode ([`next_noise_mode`]).
async fn cycle_noise(hub: &Hub) -> WriteReport {
    let snapshot = hub.snapshot();
    let modes: Vec<NoiseModeName> = snapshot
        .model_key
        .as_deref()
        .and_then(model_by_key)
        .map(|spec| spec.noise_modes.iter().map(|m| (*m).into()).collect())
        .unwrap_or_default();
    let current = snapshot.values.noise_mode;
    let Some(mode) = next_noise_mode(current, snapshot.values.anc_cycle.as_deref(), &modes) else {
        return WriteReport::failed(WriteResult::Invalid, "no other noise mode to switch to");
    };
    hub.send(CommandArg {
        kind: Some(CommandKind::SetNoiseMode),
        mode: Some(mode),
        ..CommandArg::default()
    })
    .await
}

/// `RoseHost.nativeHandoffClaim()`: the standby notification's "Switch here" button.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeHandoffClaim(
    _env: JNIEnv,
    _class: JClass,
) {
    hub().run(async {
        let _ = crate::handoff::claim().await;
    });
}

/// `RoseHost.nativeNetworkChanged()`: the default network changed (Wi‑Fi ⇄ mobile data).
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeNetworkChanged(
    _env: JNIEnv,
    _class: JClass,
) {
    crate::handoff::network_changed();
}

/// `RoseHost.nativeSetNoise(String mode)`: a noise mode by its TSX name (`"autoAnc"`), which
/// the system's headphone screens picked (the hooks forward it). The new mode arrives as
/// snapshots once the device reports it; an unknown name or a mode the model lacks does nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetNoise(
    mut env: JNIEnv,
    _class: JClass,
    mode: JString,
) {
    let Ok(name) = env.get_string(&mode).map(String::from) else {
        let _ = env.exception_clear();
        return;
    };
    let Some(mode) = noise_by_name(&name) else {
        return;
    };
    let hub = hub();
    hub.run(hub.send(CommandArg {
        kind: Some(CommandKind::SetNoiseMode),
        mode: Some(mode),
        ..CommandArg::default()
    }));
}

/// `RoseHost.nativeSetCompanions(String[] addresses)`: the devices the app is the
/// companion of, after each change.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetCompanions(
    mut env: JNIEnv,
    _class: JClass,
    addresses: JObjectArray,
) {
    let read = (|| -> jni::errors::Result<Vec<String>> {
        let count = env.get_array_length(&addresses)?;
        let mut all = Vec::with_capacity(count as usize);
        for i in 0..count {
            let item = JString::from(env.get_object_array_element(&addresses, i)?);
            all.push(env.get_string(&item)?.into());
        }
        Ok(all)
    })();
    match read {
        Ok(addresses) => hub().set_companions(addresses),
        Err(_) => {
            let _ = env.exception_clear();
        }
    }
}

/// `RoseHost.nativeSetBatteryRestricted(boolean)`: whether the battery saver may freeze the
/// app, when the host starts and each time an activity comes to the front.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetBatteryRestricted(
    _env: JNIEnv,
    _class: JClass,
    restricted: jni::sys::jboolean,
) {
    hub().set_battery_restricted(restricted != 0);
}

/// `RoseHost.nativeSetLsposed(boolean)`: whether OpenRose's LSPosed module is enabled (LSPosed
/// handed its service), at start and each time that changes.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetLsposed(
    _env: JNIEnv,
    _class: JClass,
    enabled: jni::sys::jboolean,
) {
    hub().set_lsposed(enabled != 0);
}

/// `RoseHost.nativeSetFocus(int)`: the system's focus notification protocol, once at start.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetFocus(
    _env: JNIEnv,
    _class: JClass,
    protocol: jint,
) {
    hub().set_focus_protocol(protocol);
}

/// Asks `RoseHost.setCompanion` to associate with the device or to drop the association.
pub(crate) fn set_companion(
    address: &str,
    model_key: Option<&str>,
    name: &str,
    on: bool,
) -> Result<(), String> {
    let refused = with_host(|env, host| {
        let address = JObject::from(env.new_string(address)?);
        let model_key = optional(env, model_key)?;
        let name = JObject::from(env.new_string(name)?);
        let answer = env
            .call_method(
                host,
                "setCompanion",
                SET_COMPANION,
                &[
                    JValue::Object(&address),
                    JValue::Object(&model_key),
                    JValue::Object(&name),
                    JValue::Bool(on.into()),
                ],
            )?
            .l()?;
        if answer.is_null() {
            Ok(None)
        } else {
            Ok(Some(env.get_string(&JString::from(answer))?.into()))
        }
    })?;
    refused.map_or(Ok(()), Err)
}

/// Asks `RoseHost.openBatterySettings` to show the app's battery settings.
pub(crate) fn open_battery_settings() -> Result<(), String> {
    let refused = with_host(|env, host| {
        let answer =
            env.call_method(host, "openBatterySettings", OPEN_BATTERY_SETTINGS, &[])?.l()?;
        if answer.is_null() {
            Ok(None)
        } else {
            Ok(Some(env.get_string(&JString::from(answer))?.into()))
        }
    })?;
    refused.map_or(Ok(()), Err)
}

/// Asks `RoseHost.setLanguage` to write the notifications in the app's language.
pub(crate) fn set_language(tag: &str) -> Result<(), String> {
    with_host(|env, host| {
        let tag = JObject::from(env.new_string(tag)?);
        env.call_method(host, "setLanguage", SET_LANGUAGE, &[JValue::Object(&tag)])?;
        Ok(())
    })
}

/// Asks `RoseHost.setPrompt` to pop the connection notification up (with the island) or keep it quiet.
pub(crate) fn set_prompt(on: bool, island_timeout: u32) -> Result<(), String> {
    let timeout =
        i32::try_from(island_timeout).map_err(|_| format!("island timeout {island_timeout} s"))?;
    with_host(|env, host| {
        env.call_method(
            host,
            "setPrompt",
            SET_PROMPT,
            &[JValue::Bool(on.into()), JValue::Int(timeout)],
        )?;
        Ok(())
    })
}

/// Hands `RoseHost.setOffAsWind` the devices whose 关闭 on Xiaomi's screens stands for wind.
pub(crate) fn set_off_as_wind(addresses: &[String]) -> Result<(), String> {
    with_host(|env, host| {
        let array =
            env.new_object_array(addresses.len() as i32, "java/lang/String", JObject::null())?;
        for (i, address) in addresses.iter().enumerate() {
            let address = env.new_string(address)?;
            env.set_object_array_element(&array, i as i32, address)?;
        }
        env.call_method(host, "setOffAsWind", SET_OFF_AS_WIND, &[JValue::Object(&array)])?;
        Ok(())
    })
}

/// Asks `RoseHost.scopeApps` for the apps the LSPosed module is injected into: package and
/// label pairs, flattened, a label null where the package is not visible.
pub(crate) fn scope_apps() -> Result<Vec<ScopeApp>, String> {
    with_host(|env, host| {
        let pairs = JObjectArray::from(env.call_method(host, "scopeApps", SCOPE_APPS, &[])?.l()?);
        let count = env.get_array_length(&pairs)?;
        let mut apps = Vec::with_capacity(count as usize / 2);
        for i in (0..count - 1).step_by(2) {
            let package = JString::from(env.get_object_array_element(&pairs, i)?);
            let label = JString::from(env.get_object_array_element(&pairs, i + 1)?);
            let package = env.get_string(&package)?.into();
            let label = if label.is_null() { None } else { Some(env.get_string(&label)?.into()) };
            apps.push(ScopeApp { package, label });
        }
        Ok(apps)
    })
}

/// Asks `RoseHost.restartScope` to kill these packages' processes as root and how each came
/// out; blocks while su asks the user and the system starts them again, so off the hub's async
/// threads. `Err("nosu")` without a su to run, `Err("denied")` when su refused or did not
/// answer (`RoseScope.NO_SU`, `RoseScope.DENIED`), else the reason.
pub(crate) fn restart_scope(packages: &[String]) -> Result<Vec<ScopeRestarted>, String> {
    with_host(|env, host| {
        let array =
            env.new_object_array(packages.len() as i32, "java/lang/String", JObject::null())?;
        for (i, package) in packages.iter().enumerate() {
            let package = env.new_string(package)?;
            env.set_object_array_element(&array, i as i32, package)?;
        }
        let answer = JObjectArray::from(
            env.call_method(host, "restartScope", RESTART_SCOPE, &[JValue::Object(&array)])?.l()?,
        );
        let count = env.get_array_length(&answer)?;
        if count == 0 {
            return Ok(Err("no answer".to_owned()));
        }
        let first = JString::from(env.get_object_array_element(&answer, 0)?);
        if !first.is_null() {
            return Ok(Err(env.get_string(&first)?.into()));
        }
        let mut apps = Vec::with_capacity(count as usize / 2);
        for i in (1..count - 1).step_by(2) {
            let package = JString::from(env.get_object_array_element(&answer, i)?);
            let state = JString::from(env.get_object_array_element(&answer, i + 1)?);
            apps.push(ScopeRestarted {
                package: env.get_string(&package)?.into(),
                state: env.get_string(&state)?.into(),
            });
        }
        Ok(Ok(apps))
    })?
}

/// Android 13+ asks before an app posts notifications; on the engine thread.
pub(crate) async fn notification_permission() -> Result<(), String> {
    use nsh::permissions::{Permission, request};
    let answers = request(&["android.permission.POST_NOTIFICATIONS"])
        .await
        .map_err(|e| format!("notification permission: {e}"))?;
    if answers.iter().all(|a| *a == Permission::Granted) {
        Ok(())
    } else {
        Err("notifications are not allowed for OpenRose".to_owned())
    }
}

/// Requests Android CAMERA permission and opens `QrScanActivity`, resolving with the decoded
/// QR string or `None` when the user cancels.
pub(crate) async fn scan_qr() -> Result<Option<String>, String> {
    use nsh::permissions::{Permission, request};
    let answers = request(&["android.permission.CAMERA"])
        .await
        .map_err(|e| format!("camera permission: {e}"))?;
    if !answers.iter().all(|a| *a == Permission::Granted) {
        return Err("camera permission denied".to_owned());
    }
    let (tx, rx) = oneshot::channel();
    {
        let mut guard = SCAN_PENDING.lock().expect("scan channel mutex is never poisoned");
        *guard = Some(tx);
    }
    let refused = with_host(|env, host| {
        let answer = env.call_method(host, "openQrScanner", OPEN_QR_SCANNER, &[])?.l()?;
        if answer.is_null() {
            Ok(None)
        } else {
            Ok(Some(env.get_string(&JString::from(answer))?.into()))
        }
    })?;
    if let Some(reason) = refused {
        if let Ok(mut guard) = SCAN_PENDING.lock() {
            let _ = guard.take();
        }
        return Err(reason);
    }
    Ok(rx.await.ok().flatten())
}

/// `RoseHost.nativeScanResult(String code)`: delivers the scanned QR string, or null on cancel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeScanResult(
    mut env: JNIEnv,
    _class: JClass,
    code: JString,
) {
    let value = if code.is_null() {
        None
    } else {
        match env.get_string(&code) {
            Ok(s) => Some(String::from(s)),
            Err(_) => {
                let _ = env.exception_clear();
                None
            }
        }
    };
    if let Ok(mut guard) = SCAN_PENDING.lock()
        && let Some(tx) = guard.take()
    {
        let _ = tx.send(value);
    }
}

/// `QrScanActivity.nativeDecodeQr(ByteBuffer yPlane, int width, int height, int rowStride, int[] corners)`:
/// decodes the first QR code in a direct Camera2 luma buffer, returning null if none found; on a hit it writes the
/// code's four corners in frame pixels into `corners` as `x0, y0, … x3, y3`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_QrScanActivity_nativeDecodeQr<
    'local,
>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JByteBuffer<'local>,
    width: jint,
    height: jint,
    row_stride: jint,
    corners: JIntArray<'local>,
) -> JString<'local> {
    let (Ok(w), Ok(h), Ok(stride)) =
        (usize::try_from(width), usize::try_from(height), usize::try_from(row_stride))
    else {
        return JString::default();
    };
    let (Ok(ptr), Ok(cap)) =
        (env.get_direct_buffer_address(&buffer), env.get_direct_buffer_capacity(&buffer))
    else {
        let _ = env.exception_clear();
        return JString::default();
    };
    if ptr.is_null() || cap == 0 {
        return JString::default();
    }
    // SAFETY: Android's ImageReader Y plane ByteBuffer stays valid and pinned for the duration
    // of this synchronous JNI call inside `try (Image image = ...)`.
    let luma = unsafe { std::slice::from_raw_parts(ptr, cap) };
    let Some((decoded, bounds)) = crate::handoff::decode_qr_luma(luma, w, h, stride) else {
        return JString::default();
    };
    if env.set_int_array_region(&corners, 0, bounds.as_flattened()).is_err() {
        let _ = env.exception_clear();
    }
    env.new_string(decoded).unwrap_or_else(|_| {
        let _ = env.exception_clear();
        JString::default()
    })
}
