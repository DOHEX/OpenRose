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

use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue};
use jni::{JNIEnv, JavaVM};

use crate::command::{CommandArg, CommandKind};
use crate::hub::hub;
use crate::names::{LinkState, NoiseModeName};
use crate::view::{CellView, Snapshot, model_by_key};

struct Host {
    vm: JavaVM,
    host: GlobalRef,
}

static HOST: OnceLock<Host> = OnceLock::new();

const ON_SNAPSHOT: &str = "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;IIIILjava/lang/String;)V";
const SET_COMPANION: &str =
    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;";
const OPEN_BATTERY_SETTINGS: &str = "()Ljava/lang/String;";
const SET_LANGUAGE: &str = "(Ljava/lang/String;)V";
const SET_PROMPT: &str = "(ZI)V";

/// Runs `f` with this thread attached to the VM (kept attached: hub and engine threads
/// live as long as the process) inside a local frame. A Java exception is cleared and
/// returned as the error.
fn with_host<T>(
    f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let host = HOST.get().ok_or("the Android host has not started")?;
    let mut env = host
        .vm
        .attach_current_thread_permanently()
        .map_err(|e| format!("JNI attach: {e}"))?;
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
        Ok(Host {
            vm: env.get_java_vm()?,
            host: env.new_global_ref(host)?,
        })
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
            // A host that cannot be reached misses this one; the next change tries again.
            let _ = report(&snapshot);
            if snapshots.changed().await.is_err() {
                break;
            }
        }
    });
}

/// `RoseHost.nativeStartHandoff(dir, name)`: once per process, with the app's files
/// directory and the device's name, so handoff answers claims with no screen open.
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
    crate::handoff::start(dir.into(), name);
}

/// Hands one snapshot to `RoseHost.onSnapshot(link, address, modelKey, modelName, left,
/// right, case, charging, noise)`; a battery slot the device did not report is -1, and
/// `charging` has bit 0 for the left earbud, bit 1 for the right one and bit 2 for the case.
fn report(snapshot: &Snapshot) -> Result<(), String> {
    let model_name = snapshot
        .model_key
        .as_deref()
        .and_then(model_by_key)
        .map(|m| m.display_name);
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
        let link = JObject::from(env.new_string(link_name(snapshot.link))?);
        let address = optional(env, snapshot.address.as_deref())?;
        let model_key = optional(env, snapshot.model_key.as_deref())?;
        let model_name = optional(env, model_name)?;
        let noise = optional(env, snapshot.values.noise_mode.map(noise_name))?;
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

/// The names TSX uses for the same values.
fn link_name(link: LinkState) -> &'static str {
    match link {
        LinkState::Idle => "idle",
        LinkState::Connecting => "connecting",
        LinkState::Connected => "connected",
        LinkState::Lost => "lost",
        LinkState::Failed => "failed",
    }
}

fn noise_name(mode: NoiseModeName) -> &'static str {
    match mode {
        NoiseModeName::Anc => "anc",
        NoiseModeName::Normal => "normal",
        NoiseModeName::Transparency => "transparency",
        NoiseModeName::Wind => "wind",
        NoiseModeName::AutoAnc => "autoAnc",
        NoiseModeName::DeepAnc => "deepAnc",
        NoiseModeName::DynamicAnc => "dynamicAnc",
    }
}

/// The mode `noise_name` gives this name.
fn noise_by_name(name: &str) -> Option<NoiseModeName> {
    use NoiseModeName::*;
    [Anc, Normal, Transparency, Wind, AutoAnc, DeepAnc, DynamicAnc]
        .into_iter()
        .find(|mode| noise_name(*mode) == name)
}

/// `RoseHost.nativeConnect(address, modelKey)`: connects a device the host remembers,
/// with no scan first. The outcome arrives as snapshots.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeConnect(
    mut env: JNIEnv,
    _class: JClass,
    address: JString,
    model_key: JString,
) {
    let read = |env: &mut JNIEnv, s: &JString| env.get_string(s).map(String::from);
    let (Ok(address), Ok(key)) = (read(&mut env, &address), read(&mut env, &model_key)) else {
        let _ = env.exception_clear();
        return;
    };
    // A key from an older registry: the device has to be connected from the app again.
    let Some(model) = model_by_key(&key) else {
        return;
    };
    let hub = hub();
    hub.run(async move {
        let _ = hub.connect_model(address, model).await;
    });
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
    hub.run(hub.cycle_noise());
}

/// `RoseHost.nativeSetNoise(String mode)`: a noise mode by the name `noise_name` gives it, which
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

/// `RoseHost.nativeSetFocus(int)`: the system's focus notification protocol, once at start.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseHost_nativeSetFocus(
    _env: JNIEnv,
    _class: JClass,
    protocol: jni::sys::jint,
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
        let answer = env
            .call_method(host, "openBatterySettings", OPEN_BATTERY_SETTINGS, &[])?
            .l()?;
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
    let timeout = i32::try_from(island_timeout).map_err(|_| format!("island timeout {island_timeout} s"))?;
    with_host(|env, host| {
        env.call_method(host, "setPrompt", SET_PROMPT, &[JValue::Bool(on.into()), JValue::Int(timeout)])?;
        Ok(())
    })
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
