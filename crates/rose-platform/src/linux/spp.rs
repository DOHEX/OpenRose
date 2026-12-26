//! Classic RFCOMM / SPP control channel through BlueZ's `org.bluez.ProfileManager1`.
//!
//! Each SPP UUID is lazily registered once as a client-only `org.bluez.Profile1`
//! (`Role = "client"`, `AutoConnect = false`) on the shared system bus
//! connection, which also answers BlueZ's `Profile1` calls. Connecting checks
//! that the device is already known and paired in BlueZ, then calls
//! `Device1.ConnectProfile(uuid)`; BlueZ delivers
//! `Profile1.NewConnection(device, fd, props)` while that call is in flight.
//!
//! Disconnecting closes the RFCOMM socket and best-effort calls
//! `Device1.DisconnectProfile(uuid)`, leaving A2DP / HFP untouched.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dbus::Path;
use dbus::arg::{PropMap, Variant, prop_cast};
use dbus::channel::{MatchingReceiver, Sender};
use dbus::message::{MatchRule, Message};
use dbus::nonblock::{Proxy, SyncConnection};
use rose_session::{FrameWriter, Link, TransportError, WriteFuture};
use socket2::Socket;
use tokio::io::unix::AsyncFd;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;
use tokio::time::timeout;

use super::bus::{self, BLUEZ, DEVICE};
use crate::{Error, Result};

const PROFILE_MANAGER: &str = "org.bluez.ProfileManager1";
const PROFILE_IFACE: &str = "org.bluez.Profile1";
const DBUS_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DISCONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const READ_BUF_SIZE: usize = 1024;

/// Deterministic D-Bus object path for a client `Profile1` handling `uuid`.
fn profile_path_for(uuid: &str) -> String {
    let clean: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    format!("/io/github/dohex/openrose/spp/{}", clean.to_ascii_lowercase())
}

/// Shared state between callers and the `Profile1` handler.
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
    socket: Arc<AsyncFd<Socket>>,
    closed: Arc<AtomicBool>,
}

impl Shutdown {
    fn trigger(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            let _ = self.socket.get_ref().shutdown(std::net::Shutdown::Both);
        }
    }
}

/// The `Profile1` handler on one system bus connection.
struct Registry {
    conn: Arc<SyncConnection>,
    state: Arc<Mutex<ProfileState>>,
}

static REGISTRY: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

fn registry() -> Result<Arc<Registry>> {
    let mut guard = REGISTRY.lock().unwrap();
    if let Some(reg) = guard.as_ref() {
        return Ok(reg.clone());
    }
    let conn = bus::SYSTEM.get().map_err(|e| Error::Bluetooth(format!("SPP profile: {e}")))?;
    let state = Arc::new(Mutex::new(ProfileState::default()));
    let handler_state = state.clone();
    conn.start_receive(
        MatchRule::new_method_call().with_interface(PROFILE_IFACE),
        Box::new(move |msg, conn| {
            handle_profile_call(&handler_state, conn, &msg);
            true
        }),
    );
    let reg = Arc::new(Registry { conn, state });
    *guard = Some(reg.clone());
    Ok(reg)
}

/// The system bus connection was lost, and BlueZ dropped this process's
/// profiles with it: open links end, and the next connect registers again.
pub(super) fn bus_lost() {
    let Some(reg) = REGISTRY.lock().unwrap().take() else {
        return;
    };
    let mut st = reg.state.lock().unwrap();
    for (_, s) in st.active.drain() {
        s.trigger();
    }
    st.registered.clear();
    st.waiters.clear();
}

/// Whether this process currently holds an active SPP connection to `address`.
pub(super) fn is_connected(address: &str) -> bool {
    let target = address.to_ascii_uppercase();
    let guard = REGISTRY.lock().unwrap();
    guard
        .as_ref()
        .is_some_and(|reg| reg.state.lock().unwrap().active.keys().any(|(_, a)| a == &target))
}

async fn register_profile(
    conn: &SyncConnection,
    path: &str,
    uuid: &str,
) -> std::result::Result<(), String> {
    let proxy = Proxy::new(BLUEZ, "/org/bluez", DBUS_TIMEOUT, conn);
    let mut opts: PropMap = HashMap::new();
    opts.insert("Role".into(), Variant(Box::new("client".to_owned())));
    opts.insert("AutoConnect".into(), Variant(Box::new(false)));
    opts.insert("Name".into(), Variant(Box::new("OpenRose SPP".to_owned())));
    let dbus_path = Path::new(path).map_err(|e| format!("profile path {path}: {e}"))?;
    match proxy
        .method_call::<(), _, _, _>(PROFILE_MANAGER, "RegisterProfile", (dbus_path, uuid, opts))
        .await
    {
        Ok(()) => Ok(()),
        Err(e) if e.name() == Some("org.bluez.Error.AlreadyExists") => Ok(()),
        Err(e) => {
            Err(format!("{PROFILE_MANAGER}.RegisterProfile: {}", e.message().unwrap_or("failed")))
        }
    }
}

fn handle_profile_call(state: &Mutex<ProfileState>, conn: &SyncConnection, msg: &Message) {
    let (Some(path), Some(member)) = (msg.path(), msg.member()) else {
        return;
    };
    let path = path.to_string();
    match &*member {
        "NewConnection" => {
            let reply = match msg.read3::<Path<'static>, OwnedFd, PropMap>() {
                Ok((device, fd, _props)) => {
                    if let Some(addr) = bus::path_address(&device)
                        && let Some(waiter) = state.lock().unwrap().waiters.remove(&(path, addr))
                    {
                        let _ = waiter.send(fd);
                    }
                    msg.method_return()
                }
                Err(_) => Message::error(
                    msg,
                    &"org.bluez.Error.InvalidArguments".into(),
                    c"bad NewConnection arguments",
                ),
            };
            let _ = conn.send(reply);
        }
        "RequestDisconnection" => {
            if let Ok(device) = msg.read1::<Path<'static>>()
                && let Some(addr) = bus::path_address(&device)
                && let Some(shutdown) = state.lock().unwrap().active.remove(&(path, addr))
            {
                shutdown.trigger();
            }
            let _ = conn.send(msg.method_return());
        }
        "Release" => {
            let mut st = state.lock().unwrap();
            st.registered.remove(&path);
            let keys: Vec<_> = st.active.keys().filter(|(p, _)| *p == path).cloned().collect();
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
        register_profile(&self.conn, &path, uuid)
            .await
            .map_err(|e| Error::Bluetooth(format!("SPP register: {e}")))?;
        self.state.lock().unwrap().registered.insert(path.clone());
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
async fn find_paired_device(conn: &SyncConnection, address: &str) -> Result<Path<'static>> {
    let objects = bus::objects(conn, DBUS_TIMEOUT)
        .await
        .map_err(|e| Error::Bluetooth(format!("GetManagedObjects: {e}")))?;
    let (path, ifaces) =
        bus::device(&objects, address).ok_or_else(|| Error::DeviceNotFound(address.to_owned()))?;
    let paired = ifaces.get(DEVICE).and_then(|d| prop_cast::<bool>(d, "Paired")) == Some(&true);
    if !paired {
        return Err(Error::Transport(format!(
            "device {address} is not paired in BlueZ; pair it first to use SPP"
        )));
    }
    Ok(path.clone())
}

async fn disconnect_profile(address: String, uuid: String) {
    let Ok(conn) = bus::SYSTEM.get() else {
        return;
    };
    let Ok(objects) = bus::objects(&conn, DISCONNECT_TIMEOUT).await else {
        return;
    };
    let Some((path, _)) = bus::device(&objects, &address) else {
        return;
    };
    let proxy = Proxy::new(BLUEZ, path.clone(), DISCONNECT_TIMEOUT, &*conn);
    let _ = proxy.method_call::<(), _, _, _>(DEVICE, "DisconnectProfile", (uuid,)).await;
}

async fn profile_fd(
    mut fd_rx: oneshot::Receiver<OwnedFd>,
    connect_call: impl Future<Output = Result<(), dbus::Error>>,
) -> Result<OwnedFd> {
    let closed = || Error::Bluetooth("SPP profile channel closed".into());
    tokio::select! {
        biased;
        received = &mut fd_rx => received.map_err(|_| closed()),
        call = connect_call => {
            call.map_err(|e| Error::Bluetooth(format!(
                "{DEVICE}.ConnectProfile: {}",
                e.message().unwrap_or("failed")
            )))?;
            fd_rx.try_recv().map_err(|e| match e {
                oneshot::error::TryRecvError::Empty =>
                    Error::Bluetooth("ConnectProfile completed without SPP NewConnection".into()),
                oneshot::error::TryRecvError::Closed => closed(),
            })
        }
    }
}

pub(super) async fn connect(address: &str, uuid: &str) -> Result<(Link, SppHandle)> {
    let conn = bus::SYSTEM.get().map_err(Error::Bluetooth)?;
    let device_path = find_paired_device(&conn, address).await?;

    let reg = registry()?;
    let profile_path = reg.ensure_registered(uuid).await?;
    let key = (profile_path.clone(), address.to_ascii_uppercase());

    let (fd_tx, fd_rx) = oneshot::channel();
    reg.state.lock().unwrap().waiters.insert(key.clone(), fd_tx);
    let mut guard = WaiterGuard { state: reg.state.clone(), key: Some(key.clone()) };

    let connect_call = Proxy::new(BLUEZ, device_path, DBUS_TIMEOUT, &*reg.conn)
        .method_call::<(), _, _, _>(DEVICE, "ConnectProfile", (uuid,));

    let fd = timeout(CONNECT_TIMEOUT, profile_fd(fd_rx, connect_call))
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
    let socket = Socket::from(fd);
    socket.set_nonblocking(true).map_err(|e| Error::Bluetooth(format!("SPP nonblocking: {e}")))?;
    // SAFETY: `Socket` owns its descriptor, keeps it open until dropped, and
    // always reports the same one; `AsyncFd` owns the `Socket`.
    let socket = Arc::new(
        unsafe { AsyncFd::register(socket) }
            .map_err(|e| Error::Bluetooth(format!("SPP AsyncFd: {e}")))?,
    );
    let closed = Arc::new(AtomicBool::new(false));
    let shutdown = Shutdown { socket: socket.clone(), closed: closed.clone() };

    let (tx, notifications) = mpsc::channel(64);
    let read_socket = socket.clone();
    let read_closed = closed.clone();
    let reader = tokio::spawn(async move {
        let mut buf = [0u8; READ_BUF_SIZE];
        loop {
            if read_closed.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut guard) = read_socket.readable().await else {
                break;
            };
            match guard.try_io(|s| Read::read(&mut s.get_ref(), &mut buf)) {
                Err(_would_block) => {}
                Ok(Ok(0)) => break,
                Ok(Ok(count)) => {
                    if tx.send(buf[..count].to_vec()).await.is_err() {
                        break;
                    }
                }
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => {}
                Ok(Err(_)) => {
                    read_closed.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }
        if let Some((state, key)) = cleanup_entry {
            state.lock().unwrap().active.remove(&key);
        }
    });

    let writer = SppWriter { socket, closed };
    Ok((Link { writer: Box::new(writer), notifications }, shutdown, reader.abort_handle()))
}

struct SppWriter {
    socket: Arc<AsyncFd<Socket>>,
    closed: Arc<AtomicBool>,
}

impl SppWriter {
    async fn write_all(&self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        let mut offset = 0;
        while offset < frame.len() {
            if self.closed.load(Ordering::SeqCst) {
                return Err(TransportError::Disconnected);
            }
            let mut guard =
                self.socket.writable().await.map_err(|_| TransportError::Disconnected)?;
            let slice = &frame[offset..];
            match guard.try_io(|s| s.get_ref().send_with_flags(slice, libc::MSG_NOSIGNAL)) {
                Err(_would_block) => {}
                Ok(Ok(0)) => {
                    self.closed.store(true, Ordering::SeqCst);
                    return Err(TransportError::Disconnected);
                }
                Ok(Ok(sent)) => offset += sent,
                Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => {}
                Ok(Err(e)) if is_disconnect_err(&e) => {
                    self.closed.store(true, Ordering::SeqCst);
                    return Err(TransportError::Disconnected);
                }
                Ok(Err(e)) => return Err(TransportError::Write(e.to_string())),
            }
        }
        Ok(())
    }
}

impl FrameWriter for SppWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(async move {
            timeout(WRITE_TIMEOUT, self.write_all(frame))
                .await
                .map_err(|_| TransportError::Write("SPP write timed out".into()))?
        })
    }
}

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
            let _ = timeout(
                DISCONNECT_TIMEOUT,
                tokio::spawn(disconnect_profile(self.address.clone(), self.uuid.clone())),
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

    #[tokio::test]
    async fn new_connection_wins_when_both_replies_are_ready() {
        let (fd_tx, fd_rx) = oneshot::channel();
        let (socket, _peer) = UnixStream::pair().unwrap();
        fd_tx.send(socket.into()).unwrap();
        let call = std::future::ready(Err(dbus::Error::new_failed("late error")));
        profile_fd(fd_rx, call).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn successful_connect_profile_requires_a_delivered_socket_without_waiting() {
        let (_fd_tx, fd_rx) = oneshot::channel();
        let start = tokio::time::Instant::now();
        let error = profile_fd(fd_rx, async { Ok(()) }).await.unwrap_err();
        assert!(error.to_string().contains("NewConnection"));
        assert_eq!(start.elapsed(), Duration::ZERO);

        let (fd_tx, fd_rx) = oneshot::channel();
        let (socket, _peer) = UnixStream::pair().unwrap();
        profile_fd(fd_rx, async {
            fd_tx.send(socket.into()).unwrap();
            Ok(())
        })
        .await
        .unwrap();
    }

    #[test]
    fn profile_path_parsing() {
        assert_eq!(
            profile_path_for("0cf12d31-fac3-4553-bd80-d6832e7b3931"),
            "/io/github/dohex/openrose/spp/0cf12d31fac34553bd80d6832e7b3931"
        );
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

        peer.write_all(&[0x09, 0xFF, 0x00]).unwrap();
        peer.write_all(&[0x01, 0x02]).unwrap();
        let mut received = Vec::new();
        while received.len() < 5 {
            let chunk =
                timeout(Duration::from_secs(2), link.notifications.recv()).await.unwrap().unwrap();
            received.extend_from_slice(&chunk);
        }
        assert_eq!(received, [0x09, 0xFF, 0x00, 0x01, 0x02]);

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
        use rose_proto::sim::SimHeadphone;

        let (local, peer) = UnixStream::pair().unwrap();
        let (link, shutdown, reader) = stream_link(local.into(), None).unwrap();

        let hf = &rose_proto::models::by_id("HEADFREE")[0];
        let mut sim = SimHeadphone::new(hf);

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

        let (session, _log) = rose_session::start(hf, link, None);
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

        let hf = &rose_proto::models::by_id("HEADFREE")[0];
        let mut codec = codec_for(hf);

        let mut wire = Vec::new();
        wire.extend_from_slice(&[0x09, 0xFF, 0x00, 0x00, 0x01, 0x06, 0x03, 0x0B, 0x00, 0x01, 0x1E]);
        wire.extend_from_slice(&[0x09, 0xFF, 0x00, 0x00, 0x01, 0x02, 0x01, 0x0B, 0x00, 0x01, 0x18]);
        for chunk in wire.chunks(2) {
            peer.write_all(chunk).unwrap();
        }
        drop(peer);

        let mut events = Vec::new();
        while let Some(chunk) =
            timeout(Duration::from_secs(2), link.notifications.recv()).await.unwrap()
        {
            events.extend(codec.feed(&chunk));
        }
        assert_eq!(events, vec![Event::GameMode(false), Event::EqPreset(1)]);

        shutdown.trigger();
        reader.abort();
    }
}
