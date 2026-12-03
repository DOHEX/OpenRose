//! Classic RFCOMM / SPP control channel through BlueZ's `org.bluez.ProfileManager1`.
//!
//! Each SPP UUID is lazily registered once as a client-only `org.bluez.Profile1`
//! (`Role = "client"`, `AutoConnect = false`) on a dedicated system D-Bus thread.
//! Connecting checks that the device is already known and paired in BlueZ, then
//! calls `Device1.ConnectProfile(uuid)` on a separate system bus connection so
//! BlueZ can deliver `Profile1.NewConnection(device, fd, props)` without
//! deadlocking.
//!
//! Disconnecting closes the RFCOMM socket and best-effort calls
//! `Device1.DisconnectProfile(uuid)`, leaving A2DP / HFP untouched.

use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::time::Duration;

use dbus::Path;
use dbus::arg::{OwnedFd as DbusOwnedFd, PropMap, RefArg, Variant};
use dbus::blocking::Connection;
use dbus::blocking::stdintf::org_freedesktop_dbus::ObjectManager;
use dbus::channel::{MatchingReceiver, Sender};
use dbus::message::MatchRule;
use rose_session::{FrameWriter, Link, TransportError, WriteFuture};
use tokio::io::unix::AsyncFd;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;
use tokio::time::timeout;

use crate::{Error, Result};

const BLUEZ: &str = "org.bluez";
const PROFILE_MANAGER: &str = "org.bluez.ProfileManager1";
const PROFILE_IFACE: &str = "org.bluez.Profile1";
const DEVICE_IFACE: &str = "org.bluez.Device1";
const DBUS_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const READ_BUF_SIZE: usize = 1024;

/// Deterministic D-Bus object path for a client `Profile1` handling `uuid`.
fn profile_path_for(uuid: &str) -> String {
    let clean: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    format!("/io/github/dohex/openrose/spp/{}", clean.to_ascii_lowercase())
}

/// Extracts `AA:BB:CC:DD:EE:FF` from any BlueZ object path containing a `dev_…` segment.
fn device_address(path: &str) -> Option<String> {
    let dev = path.split('/').find_map(|seg| seg.strip_prefix("dev_"))?;
    let addr = dev.replace('_', ":").to_ascii_uppercase();
    (addr.len() == 17).then_some(addr)
}

/// Shared state between callers and the background `Profile1` D-Bus thread.
#[derive(Default)]
struct ProfileState {
    registered: HashSet<String>,
    /// Pending `ConnectProfile` calls keyed by `(profile_path, UPPERCASE_MAC)`.
    waiters: HashMap<(String, String), oneshot::Sender<OwnedFd>>,
    /// Active connections keyed by `(profile_path, UPPERCASE_MAC)` so
    /// `Profile1.RequestDisconnection` / `Release` can close them immediately.
    active: HashMap<(String, String), Shutdown>,
}

/// Trigger to immediately wake and terminate a running RFCOMM stream.
#[derive(Clone)]
struct Shutdown {
    fd: Arc<AsyncFd<OwnedFd>>,
    closed: Arc<AtomicBool>,
}

impl Shutdown {
    fn trigger(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            // SAFETY: `self.fd` owns an open socket descriptor for the lifetime of the Arc.
            unsafe {
                libc::shutdown(self.fd.as_raw_fd(), libc::SHUT_RDWR);
            }
        }
    }
}

struct RegisterCmd {
    uuid: String,
    path: String,
    reply: std_mpsc::Sender<std::result::Result<(), String>>,
}

struct Registry {
    state: Arc<Mutex<ProfileState>>,
    cmd_tx: std_mpsc::Sender<RegisterCmd>,
}

static REGISTRY: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

fn registry() -> Result<Arc<Registry>> {
    let mut guard = REGISTRY.lock().unwrap();
    if let Some(reg) = guard.as_ref() {
        return Ok(reg.clone());
    }
    let reg = Arc::new(start_registry().map_err(|e| Error::Bluetooth(format!("SPP profile: {e}")))?);
    *guard = Some(reg.clone());
    Ok(reg)
}

/// Whether this process currently holds an active SPP connection to `address`.
pub(super) fn is_connected(address: &str) -> bool {
    let target = address.to_ascii_uppercase();
    let guard = REGISTRY.lock().unwrap();
    guard
        .as_ref()
        .is_some_and(|reg| reg.state.lock().unwrap().active.keys().any(|(_, a)| a == &target))
}

fn start_registry() -> std::result::Result<Registry, String> {
    let state = Arc::new(Mutex::new(ProfileState::default()));
    let (cmd_tx, cmd_rx) = std_mpsc::channel::<RegisterCmd>();
    let (ready_tx, ready_rx) = std_mpsc::channel::<std::result::Result<(), String>>();
    let thread_state = state.clone();

    std::thread::Builder::new()
        .name("bluez-spp-profile".into())
        .spawn(move || {
            let conn = match Connection::new_system() {
                Ok(c) => {
                    let _ = ready_tx.send(Ok(()));
                    c
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("system bus: {e}")));
                    return;
                }
            };

            let cb_state = thread_state.clone();
            conn.start_receive(
                MatchRule::new_method_call(),
                Box::new(move |msg, conn| {
                    if msg.interface().as_deref() != Some(PROFILE_IFACE) {
                        return false;
                    }
                    let Some(path) = msg.path().map(|p| p.to_string()) else {
                        return false;
                    };
                    let Some(member) = msg.member().map(|m| m.to_string()) else {
                        return false;
                    };
                    handle_profile_call(&cb_state, conn, &msg, &path, &member);
                    true
                }),
            );

            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    let res = register_profile(&conn, &thread_state, &cmd.path, &cmd.uuid);
                    let _ = cmd.reply.send(res);
                }
                if conn.process(Duration::from_millis(50)).is_err() {
                    // System bus went away; drop active connections and clear registry.
                    let mut st = thread_state.lock().unwrap();
                    for (_, s) in st.active.drain() {
                        s.trigger();
                    }
                    st.registered.clear();
                    st.waiters.clear();
                    *REGISTRY.lock().unwrap() = None;
                    return;
                }
            }
        })
        .map_err(|e| format!("spawn profile thread: {e}"))?;

    ready_rx.recv().map_err(|_| "profile thread exited early".to_owned())??;
    Ok(Registry { state, cmd_tx })
}

fn register_profile(
    conn: &Connection,
    state: &Arc<Mutex<ProfileState>>,
    path: &str,
    uuid: &str,
) -> std::result::Result<(), String> {
    if state.lock().unwrap().registered.contains(path) {
        return Ok(());
    }
    let proxy = conn.with_proxy(BLUEZ, "/org/bluez", DBUS_TIMEOUT);
    let mut opts: PropMap = HashMap::new();
    opts.insert("Role".into(), Variant(Box::new("client".to_owned())));
    opts.insert("AutoConnect".into(), Variant(Box::new(false)));
    opts.insert("Name".into(), Variant(Box::new("OpenRose SPP".to_owned())));
    let dbus_path = Path::new(path).map_err(|e| format!("profile path {path}: {e}"))?;
    match proxy.method_call::<(), _, _, _>(PROFILE_MANAGER, "RegisterProfile", (dbus_path, uuid, opts))
    {
        Ok(()) => {}
        Err(e) if e.name() == Some("org.bluez.Error.AlreadyExists") => {}
        Err(e) => {
            return Err(format!(
                "{PROFILE_MANAGER}.RegisterProfile: {}",
                e.message().unwrap_or("failed")
            ));
        }
    }
    state.lock().unwrap().registered.insert(path.to_owned());
    Ok(())
}

fn handle_profile_call(
    state: &Arc<Mutex<ProfileState>>,
    conn: &Connection,
    msg: &dbus::Message,
    path: &str,
    member: &str,
) {
    match member {
        "NewConnection" => {
            let reply = match msg.read3::<Path<'static>, DbusOwnedFd, PropMap>() {
                Ok((device, fd, _props)) => {
                    // SAFETY: `DbusOwnedFd::into_raw_fd` transfers ownership of the fd.
                    let owned = unsafe { OwnedFd::from_raw_fd(fd.into_raw_fd()) };
                    if let Some(addr) = device_address(&device)
                        && let Some(waiter) = state
                            .lock()
                            .unwrap()
                            .waiters
                            .remove(&(path.to_owned(), addr))
                    {
                        let _ = waiter.send(owned);
                    }
                    msg.method_return()
                }
                Err(_) => dbus::Message::error(
                    msg,
                    &dbus::strings::ErrorName::from("org.bluez.Error.InvalidArguments"),
                    c"bad NewConnection arguments",
                ),
            };
            let _ = conn.send(reply);
        }
        "RequestDisconnection" => {
            if let Ok(device) = msg.read1::<Path<'static>>()
                && let Some(addr) = device_address(&device)
                && let Some(shutdown) = state
                    .lock()
                    .unwrap()
                    .active
                    .remove(&(path.to_owned(), addr))
            {
                shutdown.trigger();
            }
            let _ = conn.send(msg.method_return());
        }
        "Release" => {
            let mut st = state.lock().unwrap();
            st.registered.remove(path);
            let keys: Vec<_> = st.active.keys().filter(|(p, _)| p == path).cloned().collect();
            for key in keys {
                if let Some(shutdown) = st.active.remove(&key) {
                    shutdown.trigger();
                }
            }
            let _ = conn.send(msg.method_return());
        }
        _ => {}
    }
}

impl Registry {
    async fn ensure_registered(&self, uuid: &str) -> Result<String> {
        let path = profile_path_for(uuid);
        if self.state.lock().unwrap().registered.contains(&path) {
            return Ok(path);
        }
        let cmd_tx = self.cmd_tx.clone();
        let uuid = uuid.to_owned();
        let path_clone = path.clone();
        let res = tokio::task::spawn_blocking(move || {
            let (reply_tx, reply_rx) = std_mpsc::channel();
            cmd_tx
                .send(RegisterCmd { uuid, path: path_clone, reply: reply_tx })
                .map_err(|_| "profile thread stopped".to_owned())?;
            reply_rx.recv().map_err(|_| "profile registration aborted".to_owned())?
        })
        .await
        .map_err(|e| Error::Bluetooth(format!("SPP register join: {e}")))?;
        res.map_err(|e| Error::Bluetooth(format!("SPP register: {e}")))?;
        Ok(path)
    }
}

struct WaiterGuard {
    state: Arc<Mutex<ProfileState>>,
    key: Option<(String, String)>,
}

impl WaiterGuard {
    fn disarm(&mut self) {
        self.key = None;
    }
}

impl Drop for WaiterGuard {
    fn drop(&mut self) {
        if let Some(key) = self.key.take() {
            self.state.lock().unwrap().waiters.remove(&key);
        }
    }
}

/// Finds the device object path in BlueZ and verifies it is paired.
fn find_paired_device(address: &str) -> Result<Path<'static>> {
    let conn = Connection::new_system().map_err(|e| Error::Bluetooth(format!("system bus: {e}")))?;
    let objects = conn
        .with_proxy(BLUEZ, "/", DBUS_TIMEOUT)
        .get_managed_objects()
        .map_err(|e| Error::Bluetooth(format!("GetManagedObjects: {e}")))?;
    for (path, ifaces) in objects {
        let Some(dev) = ifaces.get(DEVICE_IFACE) else {
            continue;
        };
        let same = dev
            .get("Address")
            .and_then(|v| v.as_str())
            .is_some_and(|a| a.eq_ignore_ascii_case(address));
        if !same {
            continue;
        }
        let paired = dev.get("Paired").and_then(|v| v.as_u64()).is_some_and(|b| b != 0);
        if !paired {
            return Err(Error::Transport(format!(
                "device {address} is not paired in BlueZ; pair it first to use SPP"
            )));
        }
        return Ok(path);
    }
    Err(Error::DeviceNotFound(address.to_owned()))
}

fn connect_profile_call(path: Path<'static>, uuid: String) -> std::result::Result<(), String> {
    let conn = Connection::new_system().map_err(|e| format!("system bus: {e}"))?;
    let proxy = conn.with_proxy(BLUEZ, path, DBUS_TIMEOUT);
    proxy
        .method_call::<(), _, _, _>(DEVICE_IFACE, "ConnectProfile", (uuid,))
        .map_err(|e| format!("{DEVICE_IFACE}.ConnectProfile: {}", e.message().unwrap_or("failed")))
}

fn disconnect_profile_call(address: &str, uuid: &str) {
    let Ok(conn) = Connection::new_system() else {
        return;
    };
    let Ok(objects) = conn.with_proxy(BLUEZ, "/", DISCONNECT_TIMEOUT).get_managed_objects() else {
        return;
    };
    let Some((path, _)) = objects.into_iter().find(|(_, ifaces)| {
        ifaces
            .get(DEVICE_IFACE)
            .and_then(|d| d.get("Address"))
            .and_then(|v| v.as_str())
            .is_some_and(|a| a.eq_ignore_ascii_case(address))
    }) else {
        return;
    };
    let proxy = conn.with_proxy(BLUEZ, path, DISCONNECT_TIMEOUT);
    let _ = proxy.method_call::<(), _, _, _>(DEVICE_IFACE, "DisconnectProfile", (uuid,));
}

pub(super) async fn connect(address: &str, uuid: &str) -> Result<(Link, SppHandle)> {
    let addr_owned = address.to_owned();
    let device_path = tokio::task::spawn_blocking(move || find_paired_device(&addr_owned))
        .await
        .map_err(|e| Error::Bluetooth(format!("BlueZ lookup: {e}")))??;

    let reg = registry()?;
    let profile_path = reg.ensure_registered(uuid).await?;
    let key = (profile_path.clone(), address.to_ascii_uppercase());

    let (fd_tx, mut fd_rx) = oneshot::channel();
    reg.state.lock().unwrap().waiters.insert(key.clone(), fd_tx);
    let mut guard = WaiterGuard { state: reg.state.clone(), key: Some(key.clone()) };

    let uuid_owned = uuid.to_owned();
    let mut connect_task =
        tokio::task::spawn_blocking(move || connect_profile_call(device_path, uuid_owned));

    // BlueZ delivers `NewConnection` while `ConnectProfile` is in flight.
    let fd = timeout(CONNECT_TIMEOUT, async {
        tokio::select! {
            received = &mut fd_rx => {
                received.map_err(|_| Error::Bluetooth("SPP profile channel closed".into()))
            }
            call = &mut connect_task => {
                match call {
                    Ok(Ok(())) => {
                        // ConnectProfile returned before fd_rx polled; give fd_rx a brief moment.
                        timeout(Duration::from_secs(2), &mut fd_rx)
                            .await
                            .map_err(|_| Error::Timeout("SPP NewConnection"))?
                            .map_err(|_| Error::Bluetooth("SPP profile channel closed".into()))
                    }
                    Ok(Err(e)) => Err(Error::Bluetooth(e)),
                    Err(e) => Err(Error::Bluetooth(format!("ConnectProfile join: {e}"))),
                }
            }
        }
    })
    .await
    .map_err(|_| Error::Timeout("SPP connect (20 s)"))??;

    guard.disarm();

    let (link, shutdown, reader) = stream_link(fd, Some((reg.state.clone(), key.clone())))?;
    reg.state.lock().unwrap().active.insert(key.clone(), shutdown.clone());

    let handle = SppHandle {
        address: address.to_owned(),
        uuid: uuid.to_owned(),
        registry_key: Some((reg.state.clone(), key)),
        shutdown,
        reader: Mutex::new(Some(reader)),
    };
    Ok((link, handle))
}

// --------------------------------------------------------------- stream I/O

fn set_nonblocking(fd: &OwnedFd) -> io::Result<()> {
    // SAFETY: `fd` is a valid open descriptor; F_GETFL/F_SETFL do not take pointers.
    let flags = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    let rc = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn is_disconnect_err(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(
            libc::EPIPE
                | libc::ECONNRESET
                | libc::ENOTCONN
                | libc::ESHUTDOWN
                | libc::EBADF
                | libc::EHOSTDOWN
                | libc::EHOSTUNREACH
        )
    )
}

/// Wraps any connected stream socket fd (RFCOMM in production, UnixStream in tests)
/// as a [`Link`], a [`Shutdown`] trigger, and a reader task handle.
type ActiveEntry = (Arc<Mutex<ProfileState>>, (String, String));

fn stream_link(
    fd: OwnedFd,
    cleanup_entry: Option<ActiveEntry>,
) -> Result<(Link, Shutdown, AbortHandle)> {
    set_nonblocking(&fd).map_err(|e| Error::Bluetooth(format!("SPP nonblocking: {e}")))?;
    // SAFETY: `fd` is an exclusively owned socket descriptor and stays open until `AsyncFd` drops.
    let async_fd = Arc::new(
        unsafe { AsyncFd::register(fd) }
            .map_err(|e| Error::Bluetooth(format!("SPP AsyncFd: {e}")))?,
    );
    let closed = Arc::new(AtomicBool::new(false));
    let shutdown = Shutdown { fd: async_fd.clone(), closed: closed.clone() };

    let (tx, notifications) = mpsc::channel(64);
    let read_fd = async_fd.clone();
    let read_closed = closed.clone();
    let reader = tokio::spawn(async move {
        let mut buf = [0u8; READ_BUF_SIZE];
        loop {
            if read_closed.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut guard) = read_fd.readable().await else {
                break;
            };
            let n = loop {
                // SAFETY: `buf` is valid for writes up to `buf.len()` bytes.
                let rc = unsafe {
                    libc::read(read_fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len())
                };
                if rc < 0 {
                    let err = io::Error::last_os_error();
                    if err.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    if err.kind() == io::ErrorKind::WouldBlock {
                        guard.clear_ready();
                        break None;
                    }
                    read_closed.store(true, Ordering::SeqCst);
                    break Some(0);
                }
                break Some(rc as usize);
            };
            match n {
                None => continue,
                Some(0) => break,
                Some(count) => {
                    if tx.send(buf[..count].to_vec()).await.is_err() {
                        break;
                    }
                }
            }
        }
        if let Some((state, key)) = cleanup_entry {
            state.lock().unwrap().active.remove(&key);
        }
    });

    let writer = SppWriter { fd: async_fd, closed };
    Ok((Link { writer: Box::new(writer), notifications }, shutdown, reader.abort_handle()))
}

struct SppWriter {
    fd: Arc<AsyncFd<OwnedFd>>,
    closed: Arc<AtomicBool>,
}

impl SppWriter {
    async fn write_all(&self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        let mut offset = 0;
        while offset < frame.len() {
            if self.closed.load(Ordering::SeqCst) {
                return Err(TransportError::Disconnected);
            }
            let mut guard = self.fd.writable().await.map_err(|_| TransportError::Disconnected)?;
            let slice = &frame[offset..];
            // SAFETY: `slice` points to readable initialized bytes for `slice.len()`.
            let rc = unsafe {
                libc::send(
                    self.fd.as_raw_fd(),
                    slice.as_ptr().cast(),
                    slice.len(),
                    libc::MSG_NOSIGNAL,
                )
            };
            if rc < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if err.kind() == io::ErrorKind::WouldBlock {
                    guard.clear_ready();
                    continue;
                }
                if is_disconnect_err(&err) {
                    self.closed.store(true, Ordering::SeqCst);
                    return Err(TransportError::Disconnected);
                }
                return Err(TransportError::Write(err.to_string()));
            }
            if rc == 0 {
                self.closed.store(true, Ordering::SeqCst);
                return Err(TransportError::Disconnected);
            }
            offset += rc as usize;
        }
        Ok(())
    }
}

impl FrameWriter for SppWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(self.write_all(frame))
    }
}

// ------------------------------------------------------------------ handle

pub(crate) struct SppHandle {
    address: String,
    uuid: String,
    registry_key: Option<ActiveEntry>,
    shutdown: Shutdown,
    reader: Mutex<Option<AbortHandle>>,
}

impl SppHandle {
    pub(super) async fn disconnect(&self) {
        self.shutdown.trigger();
        if let Some(reader) = self.reader.lock().unwrap().take() {
            reader.abort();
        }
        if let Some((state, key)) = &self.registry_key {
            state.lock().unwrap().active.remove(key);
        }
        if !self.address.is_empty() && !self.uuid.is_empty() {
            let address = self.address.clone();
            let uuid = self.uuid.clone();
            let _ = timeout(
                DISCONNECT_TIMEOUT,
                tokio::task::spawn_blocking(move || disconnect_profile_call(&address, &uuid)),
            )
            .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    use super::*;

    #[test]
    fn profile_path_and_device_address_parsing() {
        assert_eq!(
            profile_path_for("0cf12d31-fac3-4553-bd80-d6832e7b3931"),
            "/io/github/dohex/openrose/spp/0cf12d31fac34553bd80d6832e7b3931"
        );
        assert_eq!(
            device_address("/org/bluez/hci0/dev_D1_02_03_04_14_87"),
            Some("D1:02:03:04:14:87".into())
        );
        assert_eq!(
            device_address("/org/bluez/hci0/dev_d1_02_03_04_14_87/sep1/fd0"),
            Some("D1:02:03:04:14:87".into())
        );
        assert_eq!(device_address("/org/bluez/hci0"), None);
    }

    #[tokio::test]
    async fn stream_link_writes_reads_chunks_and_closes_on_peer_eof() {
        let (local, mut peer) = UnixStream::pair().unwrap();
        let (mut link, shutdown, reader) = stream_link(local.into(), None).unwrap();

        let tx = b"hello spp";
        link.writer.write(tx).await.unwrap();
        let mut got = [0u8; 9];
        peer.read_exact(&mut got).unwrap();
        assert_eq!(&got, tx);

        // Peer writes split chunks; reader forwards them in order.
        peer.write_all(&[0x09, 0xFF, 0x00]).unwrap();
        peer.write_all(&[0x01, 0x02]).unwrap();
        let mut received = Vec::new();
        while received.len() < 5 {
            let chunk = timeout(Duration::from_secs(2), link.notifications.recv())
                .await
                .unwrap()
                .unwrap();
            received.extend_from_slice(&chunk);
        }
        assert_eq!(received, [0x09, 0xFF, 0x00, 0x01, 0x02]);

        // Closing the peer socket ends the notifications channel cleanly.
        drop(peer);
        let ended = timeout(Duration::from_secs(2), link.notifications.recv()).await.unwrap();
        assert!(ended.is_none());
        assert_eq!(link.writer.write(b"after").await, Err(TransportError::Disconnected));

        shutdown.trigger();
        reader.abort();
    }

    #[tokio::test]
    async fn stream_link_shutdown_unblocks_reader_and_rejects_writes() {
        let (local, _peer) = UnixStream::pair().unwrap();
        let (mut link, shutdown, reader) = stream_link(local.into(), None).unwrap();

        shutdown.trigger();
        let ended = timeout(Duration::from_secs(2), link.notifications.recv()).await.unwrap();
        assert!(ended.is_none());
        assert_eq!(link.writer.write(b"nope").await, Err(TransportError::Disconnected));
        reader.abort();
    }

    #[cfg(feature = "fake")]
    #[tokio::test]
    async fn stream_link_drives_real_session_over_split_byte_stream() {
        use crate::fake::headphone::SimHeadphone;

        let (local, peer) = UnixStream::pair().unwrap();
        let (link, shutdown, reader) = stream_link(local.into(), None).unwrap();

        let hf = &rose_registry::by_id("HEADFREE")[0];
        let mut sim = SimHeadphone::new(hf).expect("HeadFeel simulator");

        // Background fake RFCOMM device: reads frames, writes replies 3 bytes at a time.
        let device_task = tokio::task::spawn_blocking(move || {
            let mut peer = peer;
            let _ = peer.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buf = [0u8; 256];
            let mut acc = Vec::new();
            while let Ok(n) = peer.read(&mut buf) {
                if n == 0 {
                    break;
                }
                acc.extend_from_slice(&buf[..n]);
                while acc.len() >= 10 {
                    let frame_len = usize::from(u16::from_le_bytes([acc[7], acc[8]]));
                    if acc.len() < frame_len {
                        break;
                    }
                    let req: Vec<u8> = acc.drain(..frame_len).collect();
                    for reply in sim.write(&req) {
                        for chunk in reply.chunks(3) {
                            if peer.write_all(chunk).is_err() {
                                return;
                            }
                        }
                    }
                }
            }
        });

        let (session, _log) = rose_session::start(hf, link);
        let mut state = session.state();
        let loaded = timeout(
            Duration::from_secs(15),
            state.wait_for(|s| s.phase == rose_session::Phase::Loaded),
        )
        .await
        .is_ok();
        assert!(loaded, "HeadFeel session loaded over fragmented RFCOMM stream");

        shutdown.trigger();
        session.close().await;
        reader.abort();
        let _ = device_task.await;
    }

    #[tokio::test]
    async fn stream_link_reconstructs_fragmented_protocol_frames_without_fake() {
        use rose_proto::{Event, codec_for};

        let (local, mut peer) = UnixStream::pair().unwrap();
        let (mut link, shutdown, reader) = stream_link(local.into(), None).unwrap();

        let hf = &rose_registry::by_id("HEADFREE")[0];
        let mut codec = codec_for(hf);

        // Two ZT frames written in tiny odd-sized fragments across the socket.
        let mut wire = Vec::new();
        wire.extend_from_slice(&[0x09, 0xFF, 0x00, 0x00, 0x01, 0x06, 0x03, 0x0B, 0x00, 0x01, 0x1E]);
        wire.extend_from_slice(&[0x09, 0xFF, 0x00, 0x00, 0x01, 0x02, 0x01, 0x0B, 0x00, 0x01, 0x18]);
        for chunk in wire.chunks(2) {
            peer.write_all(chunk).unwrap();
        }
        drop(peer);

        let mut events = Vec::new();
        while let Some(chunk) = timeout(Duration::from_secs(2), link.notifications.recv())
            .await
            .unwrap()
        {
            events.extend(codec.feed(&chunk));
        }
        assert_eq!(events, vec![Event::GameMode(false), Event::EqPreset(1)]);

        shutdown.trigger();
        reader.abort();
    }
}
