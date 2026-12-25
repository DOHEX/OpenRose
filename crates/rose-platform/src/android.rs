//! Android backend: the Bluetooth stack is Java's.
//!
//! `RoseBle` (android/rose-host) wraps `BluetoothLeScanner`, `BluetoothGatt` and, through
//! `RoseSpp`, RFCOMM `BluetoothSocket`s; GATT and SPP channels share its tokens, callbacks
//! and the [`Conn`] table here. This module
//! calls its static methods over JNI and receives its callbacks (`RoseBle.on*`, exported
//! below). `nsh package` links this crate into libnsh.so, where Java finds the callbacks.
//!
//! The JavaVM and the `RoseBle` class come from `RoseNative.init`, which
//! `RoseInitProvider` calls when the process starts, so the backend works in a process a
//! service started, before any NshView exists. The class is resolved there, on a Java
//! thread: threads Rust starts see only the system class loader.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use jni::objects::{
    GlobalRef, JByteArray, JClass, JIntArray, JObject, JObjectArray, JString, JValue,
};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong};
use jni::{JNIEnv, JavaVM};
use rose_proto::adv::manufacturer_hex;
use rose_proto::{ModelSpec, Transport, codec_for};
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::matching::{identify_device, identify_name};
use crate::{Advert, AudioChange, Capabilities, DeviceId, Error, Result, Source};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

const BLE_CLASS: &str = "io/github/dohex/openrose/android/RoseBle";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const SPP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Android reports a write done through `onCharacteristicWrite`; a stack that never does
/// fails the write instead of stalling the session.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// Connect attempts: Android's first `connectGatt` often fails with status 133. A timeout
/// is not retried: it already took [`CONNECT_TIMEOUT`], and `Platform` has the other
/// transport to try.
const CONNECT_ATTEMPTS: u32 = 3;
/// RFCOMM connect attempts; RoseLink also tries twice.
const SPP_ATTEMPTS: u32 = 2;
const RETRY_PAUSE: Duration = Duration::from_millis(600);
/// How long `audio_connected` waits for `RoseAudioLink`'s profile proxies, which bind just
/// after a process the audio link's presence event started.
const PROFILE_PROXY_WAIT: Duration = Duration::from_secs(1);

struct Java {
    vm: JavaVM,
    ble: GlobalRef,
}

static JAVA: OnceLock<Result<Java>> = OnceLock::new();

fn bt(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Bluetooth(format!("{what}: {e}"))
}

/// `RoseNative.init(Context)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseNative_init(
    mut env: JNIEnv,
    _class: JClass,
    _application: JObject,
) {
    JAVA.get_or_init(|| {
        let vm = env.get_java_vm().map_err(|e| init_error(&mut env, "get_java_vm", e))?;
        let class = env.find_class(BLE_CLASS).map_err(|e| init_error(&mut env, "find_class", e))?;
        let ble =
            env.new_global_ref(class).map_err(|e| init_error(&mut env, "new_global_ref", e))?;
        if ble.as_obj().is_null() {
            return Err(init_error(&mut env, "new_global_ref", "null reference"));
        }
        Ok(Java { vm, ble })
    });
}

fn init_error(env: &mut JNIEnv, operation: &str, error: impl std::fmt::Display) -> Error {
    let mut message = format!("RoseNative.init: {operation} ({BLE_CLASS}): {error}");
    let exception = env.exception_occurred();
    let _ = env.exception_clear();
    if let Ok(exception) = exception
        && !exception.is_null()
    {
        let description = env
            .call_method(exception, "toString", "()Ljava/lang/String;", &[])
            .and_then(|value| value.l())
            .and_then(|value| opt_string(env, &value.into()));
        if let Ok(Some(detail)) = description {
            message.push_str(": ");
            message.push_str(&detail);
        }
        let _ = env.exception_clear();
    }
    Error::Bluetooth(message)
}

/// Runs `f` on this thread's JNI environment (attached once, kept attached) inside a local
/// frame, so local references never pile up on a long-lived Tokio thread. A Java exception
/// is cleared and reported as the error.
fn with_env<T>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>) -> Result<T> {
    let java = JAVA
        .get()
        .ok_or_else(|| Error::Bluetooth("the Android Bluetooth bridge is not initialised".into()))?
        .as_ref()
        .map_err(Clone::clone)?;
    let mut env = java.vm.attach_current_thread_permanently().map_err(|e| bt("JNI attach", e))?;
    let class = <&JClass>::from(java.ble.as_obj());
    let out = env.with_local_frame(32, |env| f(env, class));
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
    out.map_err(|e| bt("JNI", e))
}

/// Calls a `RoseBle` static method that answers `null` or why it failed.
fn call_checked(
    env: &mut JNIEnv,
    class: &JClass,
    name: &str,
    sig: &str,
    args: &[JValue],
) -> jni::errors::Result<Option<String>> {
    let answer = env.call_static_method(class, name, sig, args)?.l()?;
    if answer.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&JString::from(answer))?.into()))
}

fn opt_string(env: &mut JNIEnv, s: &JString) -> jni::errors::Result<Option<String>> {
    if s.is_null() { Ok(None) } else { Ok(Some(env.get_string(s)?.into())) }
}

/// One advertising report, merged per address over the scan.
struct Seen {
    address: String,
    name: Option<String>,
    rssi: i16,
    manufacturer: Vec<(u16, Vec<u8>)>,
}

static SCAN: Mutex<Option<mpsc::UnboundedSender<Seen>>> = Mutex::new(None);

/// `RoseBle.onScan(address, name, rssi, ids, data)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseBle_onScan(
    mut env: JNIEnv,
    _class: JClass,
    address: JString,
    name: JString,
    rssi: jint,
    ids: JIntArray,
    data: JObjectArray,
) {
    let Some(tx) = SCAN.lock().unwrap().clone() else { return };
    let seen = (|| -> jni::errors::Result<Seen> {
        let n = env.get_array_length(&ids)?;
        let mut companies = vec![0; n as usize];
        env.get_int_array_region(&ids, 0, &mut companies)?;
        let mut manufacturer = Vec::with_capacity(companies.len());
        for (i, id) in companies.into_iter().enumerate() {
            let bytes = JByteArray::from(env.get_object_array_element(&data, i as i32)?);
            manufacturer.push((id as u16, env.convert_byte_array(&bytes)?));
        }
        Ok(Seen {
            address: env.get_string(&address)?.into(),
            name: opt_string(&mut env, &name)?.filter(|n| !n.is_empty()),
            rssi: rssi as i16,
            manufacturer,
        })
    })();
    match seen {
        Ok(seen) => {
            let _ = tx.send(seen);
        }
        Err(_) => {
            let _ = env.exception_clear();
        }
    }
}

fn stop_scan() {
    *SCAN.lock().unwrap() = None;
    let _ = with_env(|env, class| env.call_static_method(class, "stopScan", "()V", &[]).map(drop));
}

/// Paired devices as `(address, name)`.
fn bonded() -> Result<Vec<(String, String)>> {
    with_env(|env, class| {
        let array = JObjectArray::from(
            env.call_static_method(class, "bonded", "()[Ljava/lang/String;", &[])?.l()?,
        );
        let n = env.get_array_length(&array)?;
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let element = JString::from(env.get_object_array_element(&array, i)?);
            let entry: String = env.get_string(&element)?.into();
            if let Some((address, name)) = entry.split_once('\n') {
                out.push((address.to_owned(), name.to_owned()));
            }
        }
        Ok(out)
    })
}

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    *SCAN.lock().unwrap() = Some(tx);
    let started =
        with_env(|env, class| call_checked(env, class, "startScan", "()Ljava/lang/String;", &[]));
    match started {
        Ok(None) => {}
        Ok(Some(e)) => {
            stop_scan();
            return Err(Error::Bluetooth(format!("scan: {e}")));
        }
        Err(e) => {
            stop_scan();
            return Err(e);
        }
    }

    let mut live: HashMap<String, Seen> = HashMap::new();
    let deadline = Instant::now() + duration;
    while let Ok(Some(seen)) = timeout_at(deadline, rx.recv()).await {
        match live.get_mut(&seen.address) {
            Some(known) => {
                known.rssi = seen.rssi;
                if seen.name.is_some() {
                    known.name = seen.name;
                }
                if !seen.manufacturer.is_empty() {
                    known.manufacturer = seen.manufacturer;
                }
            }
            None => {
                live.insert(seen.address.clone(), seen);
            }
        }
    }
    stop_scan();

    let mut out: Vec<Advert> = live
        .into_values()
        .map(|s| {
            let entries: Vec<(u16, &[u8])> =
                s.manufacturer.iter().map(|(id, d)| (*id, d.as_slice())).collect();
            Advert {
                model: identify_device(s.name.as_deref(), &entries),
                manufacturer_hex: manufacturer_hex(&entries),
                device: DeviceId::from_address(s.address),
                name: s.name,
                rssi: Some(s.rssi),
                source: Source::Advertisement,
            }
        })
        .collect();
    for (address, name) in bonded().unwrap_or_default() {
        if out.iter().any(|a| a.device.control.eq_ignore_ascii_case(&address)) {
            continue;
        }
        if let Some(model) = identify_name(&name) {
            out.push(Advert {
                device: DeviceId::from_address(address),
                name: Some(name),
                rssi: None,
                manufacturer_hex: String::new(),
                model: Some(model),
                source: Source::Cache,
            });
        }
    }
    out.sort_by_key(|a| (a.model.is_none(), std::cmp::Reverse(a.rssi.unwrap_or(i16::MIN))));
    Ok(out)
}

type Reply = oneshot::Sender<std::result::Result<(), String>>;

/// The Rust end of one `RoseBle` connection.
struct Conn {
    ready: Option<Reply>,
    written: Option<Reply>,
    /// Dropped when Java reports the connection closed, which ends the link.
    notify: mpsc::Sender<Vec<u8>>,
}

static CONNS: LazyLock<Mutex<HashMap<jlong, Conn>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_TOKEN: AtomicI64 = AtomicI64::new(1);

fn conns() -> MutexGuard<'static, HashMap<jlong, Conn>> {
    CONNS.lock().unwrap()
}

fn error_of(env: &mut JNIEnv, error: &JString) -> std::result::Result<(), String> {
    match opt_string(env, error) {
        Ok(None) => Ok(()),
        Ok(Some(e)) => Err(e),
        Err(e) => {
            let _ = env.exception_clear();
            Err(format!("JNI: {e}"))
        }
    }
}

/// `RoseBle.onReady(token, error)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseBle_onReady(
    mut env: JNIEnv,
    _class: JClass,
    token: jlong,
    error: JString,
) {
    let result = error_of(&mut env, &error);
    if let Some(reply) = conns().get_mut(&token).and_then(|c| c.ready.take()) {
        let _ = reply.send(result);
    }
}

/// `RoseBle.onWritten(token, error)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseBle_onWritten(
    mut env: JNIEnv,
    _class: JClass,
    token: jlong,
    error: JString,
) {
    let result = error_of(&mut env, &error);
    if let Some(reply) = conns().get_mut(&token).and_then(|c| c.written.take()) {
        let _ = reply.send(result);
    }
}

/// `RoseBle.onNotify(token, value)`: whether the chunk reached the session, or the link
/// is already gone. `false` means the chunk was lost (the session stopped reading and
/// its queue is full, or the value could not be read), so Java closes the connection
/// rather than leave a gap in the byte stream.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseBle_onNotify(
    env: JNIEnv,
    _class: JClass,
    token: jlong,
    value: JByteArray,
) -> jboolean {
    let Ok(bytes) = env.convert_byte_array(&value) else {
        let _ = env.exception_clear();
        return JNI_FALSE;
    };
    match conns().get(&token).map(|c| c.notify.try_send(bytes)) {
        Some(Err(TrySendError::Full(_))) => JNI_FALSE,
        _ => JNI_TRUE,
    }
}

/// `RoseBle.onClosed(token)`: ends the link and fails whatever waits.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseBle_onClosed(
    _env: JNIEnv,
    _class: JClass,
    token: jlong,
) {
    conns().remove(&token);
}

pub(crate) async fn open_gatt(
    device: &DeviceId,
    model: &'static ModelSpec,
) -> Result<(Link, Handle)> {
    let transport = codec_for(model).transport();
    let gatt = Channel { what: "connect", wait: CONNECT_TIMEOUT, timed_out: "LE connect (20 s)" };
    retrying(CONNECT_ATTEMPTS, || {
        gatt.open(|env, class, token| ask_gatt(env, class, token, &device.control, &transport))
    })
    .await
}

/// Over the Classic address: the one RFCOMM pages, and the audio link's.
pub(crate) async fn open_spp(device: &DeviceId, spp_uuid: &'static str) -> Result<(Link, Handle)> {
    let address = device.audio.map_or_else(|| device.control.clone(), |mac| mac.to_string());
    let spp =
        Channel { what: "SPP connect", wait: SPP_CONNECT_TIMEOUT, timed_out: "SPP connect (15 s)" };
    retrying(SPP_ATTEMPTS, || {
        spp.open(|env, class, token| {
            let address = env.new_string(&address)?;
            let uuid = env.new_string(spp_uuid)?;
            let args = [JValue::Long(token), JValue::Object(&address), JValue::Object(&uuid)];
            call_checked(
                env,
                class,
                "connectSpp",
                "(JLjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &args,
            )
        })
    })
    .await
}

/// Tries `open` up to `attempts` times, but gives up on a timeout.
async fn retrying<F, Fut>(attempts: u32, mut open: F) -> Result<(Link, Handle)>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<(Link, Handle)>>,
{
    let mut last = Error::Bluetooth("no connect attempt".into());
    for attempt in 0..attempts {
        if attempt > 0 {
            sleep(RETRY_PAUSE).await;
        }
        match open().await {
            Ok(connected) => return Ok(connected),
            Err(e @ Error::Timeout(_)) => return Err(e),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn ask_gatt(
    env: &mut JNIEnv,
    class: &JClass,
    token: jlong,
    address: &str,
    t: &Transport,
) -> jni::errors::Result<Option<String>> {
    let address = env.new_string(address)?;
    let service = env.new_string(t.service)?;
    let write = env.new_string(t.write)?;
    let notify = env.new_string(t.notify)?;
    call_checked(
        env,
        class,
        "connect",
        "(JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        &[
            JValue::Long(token),
            JValue::Object(&address),
            JValue::Object(&service),
            JValue::Object(&write),
            JValue::Object(&notify),
        ],
    )
}

/// How one kind of `RoseBle` channel opens.
struct Channel {
    /// Prefixes the reason Java refused to start.
    what: &'static str,
    /// For `onReady`.
    wait: Duration,
    timed_out: &'static str,
}

impl Channel {
    /// Registers a token, has `ask` start the Java side under it, and waits for `onReady`.
    async fn open(
        &self,
        ask: impl FnOnce(&mut JNIEnv, &JClass, jlong) -> jni::errors::Result<Option<String>>,
    ) -> Result<(Link, Handle)> {
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let (ready, ready_rx) = oneshot::channel();
        let (notify, notifications) = mpsc::channel(64);
        conns().insert(token, Conn { ready: Some(ready), written: None, notify });
        let handle = Handle { token };

        match with_env(|env, class| ask(env, class, token)) {
            Ok(None) => {}
            Ok(Some(e)) => {
                conns().remove(&token);
                return Err(Error::Bluetooth(format!("{}: {e}", self.what)));
            }
            Err(e) => {
                conns().remove(&token);
                return Err(e);
            }
        }

        match timeout(self.wait, ready_rx).await {
            Ok(Ok(Ok(()))) => {
                Ok((Link { writer: Box::new(Writer { token }), notifications }, handle))
            }
            Ok(Ok(Err(e))) => Err(Error::Bluetooth(e)),
            Ok(Err(_)) => Err(Error::Bluetooth("connection closed before it was ready".into())),
            Err(_) => {
                handle.close();
                Err(Error::Timeout(self.timed_out))
            }
        }
    }
}

struct Writer {
    token: jlong,
}

impl Writer {
    async fn write_frame(&self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        let (reply, written) = oneshot::channel();
        match conns().get_mut(&self.token) {
            Some(c) => c.written = Some(reply),
            None => return Err(TransportError::Disconnected),
        }
        let token = self.token;
        let asked = with_env(|env, class| {
            let bytes = env.byte_array_from_slice(frame)?;
            call_checked(
                env,
                class,
                "write",
                "(J[B)Ljava/lang/String;",
                &[JValue::Long(token), JValue::Object(&bytes)],
            )
        });
        match asked {
            Ok(None) => {}
            Ok(Some(e)) if e == "not connected" => return Err(TransportError::Disconnected),
            Ok(Some(e)) => return Err(TransportError::Write(e)),
            Err(e) => return Err(TransportError::Write(e.to_string())),
        }
        match timeout(WRITE_TIMEOUT, written).await {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(e))) => Err(TransportError::Write(e)),
            Ok(Err(_)) => Err(TransportError::Disconnected),
            Err(_) => Err(TransportError::Write("no write callback within 5 s".into())),
        }
    }
}

impl FrameWriter for Writer {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(self.write_frame(frame))
    }
}

pub(crate) struct Handle {
    token: jlong,
}

impl Handle {
    pub(crate) async fn disconnect(&self) {
        self.close();
    }

    /// Asks Java to disconnect; its `onClosed` removes the connection. Never holds the
    /// connection table while calling Java, which calls back into it.
    fn close(&self) {
        let open = conns().contains_key(&self.token);
        if open {
            let token = self.token;
            let _ = with_env(|env, class| {
                env.call_static_method(class, "disconnect", "(J)V", &[JValue::Long(token)])
                    .map(drop)
            });
        }
        conns().remove(&self.token);
    }
}

/// `RoseAudioLink.state` codes.
const AUDIO_UNKNOWN: jint = -1;
const AUDIO_NONE: jint = 0;
const AUDIO_MEDIA: jint = 2;
const AUDIO_POLL: Duration = Duration::from_millis(100);

fn audio_state(address: &str) -> Result<jint> {
    let state = with_env(|env, class| {
        let address = env.new_string(address)?;
        let args = [JValue::Object(&address)];
        env.call_static_method(class, "audioLinkState", "(Ljava/lang/String;)I", &args)?.i()
    })?;
    if state == AUDIO_UNKNOWN {
        return Err(Error::Bluetooth("the audio profiles are not available yet".into()));
    }
    Ok(state)
}

/// Asks the hook to connect or disconnect; returns once the stack accepted.
async fn request_audio(address: &str, connect: bool) -> Result<()> {
    let address = address.to_owned();
    let answer = tokio::task::spawn_blocking(move || {
        with_env(|env, class| {
            let address = env.new_string(&address)?;
            let args = [JValue::Object(&address), JValue::Bool(connect.into())];
            call_checked(env, class, "audioLink", "(Ljava/lang/String;Z)Ljava/lang/String;", &args)
        })
    })
    .await
    .map_err(|e| bt("audio link", e))??;
    answer.map_or(Ok(()), |why| Err(Error::Bluetooth(why)))
}

async fn wait_audio(
    address: &str,
    done: fn(jint) -> bool,
    limit: Duration,
    what: &'static str,
) -> Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        if done(audio_state(address)?) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout(what));
        }
        sleep(AUDIO_POLL).await;
    }
}

pub(crate) async fn audio_connected(mac: Mac) -> Result<bool> {
    let address = mac.to_string();
    let deadline = Instant::now() + PROFILE_PROXY_WAIT;
    loop {
        match audio_state(&address) {
            Ok(state) => return Ok(state != AUDIO_NONE),
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(_) => sleep(AUDIO_POLL).await,
        }
    }
}

/// Done once the media link (A2DP) is up; the call link may follow.
pub(crate) async fn connect_audio(mac: Mac) -> Result<()> {
    let address = mac.to_string();
    if audio_state(&address)? == AUDIO_MEDIA {
        return Ok(());
    }
    request_audio(&address, true).await?;
    wait_audio(&address, |s| s == AUDIO_MEDIA, Duration::from_secs(10), "audio connect (10 s)")
        .await
}

pub(crate) async fn disconnect_audio(mac: Mac) -> Result<()> {
    let address = mac.to_string();
    if audio_state(&address)? == AUDIO_NONE {
        return Ok(());
    }
    request_audio(&address, false).await?;
    wait_audio(&address, |s| s == AUDIO_NONE, Duration::from_secs(5), "audio disconnect (5 s)")
        .await?;
    sleep(Duration::from_millis(250)).await;
    Ok(())
}

pub(crate) async fn pause_playback() -> Result<usize> {
    let paused =
        with_env(|env, class| env.call_static_method(class, "pausePlayback", "()I", &[])?.i())?;
    Ok(paused as usize)
}

/// Android makes a newly connected A2DP device the active output itself.
pub(crate) async fn route_output(_mac: Mac) -> Result<bool> {
    Ok(true)
}

static AUDIO_CHANGES: LazyLock<tokio::sync::broadcast::Sender<AudioChange>> =
    LazyLock::new(|| tokio::sync::broadcast::channel(16).0);

/// `RoseAudioLink.onAudioChanged(address)`: an A2DP or headset connection state changed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_dohex_openrose_android_RoseAudioLink_onAudioChanged(
    mut env: JNIEnv,
    _class: JClass,
    address: JString,
) {
    let Ok(Some(address)) = opt_string(&mut env, &address) else { return };
    if let Ok(mac) = address.parse() {
        let _ = AUDIO_CHANGES.send(AudioChange { mac });
    }
}

/// Fed by the profile broadcasts `RoseAudioLink` registers at process start.
pub(crate) fn audio_changes() -> Result<tokio::sync::broadcast::Receiver<AudioChange>> {
    Ok(AUDIO_CHANGES.subscribe())
}
