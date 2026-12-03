//! macOS IOBluetooth worker: paired-device enumeration, Classic RFCOMM / SPP
//! control channels, Classic audio link connect/disconnect, and connect /
//! disconnect event forwarding.
//!
//! All `IOBluetooth*` objects live exclusively on one dedicated thread running
//! a `CFRunLoop`, so both CLI processes (which have no `AppKit` run loop) and
//! GUI apps receive IOBluetooth callbacks without blocking the main thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, mpsc as std_mpsc};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_core_foundation::{CFRunLoop, CFRetained, kCFRunLoopDefaultMode};
use objc2_foundation::NSString;
use objc2_io_bluetooth::{
    BluetoothRFCOMMChannelID, IOBluetoothDevice, IOBluetoothRFCOMMChannel,
    IOBluetoothRFCOMMChannelDelegate, IOBluetoothSDPUUID, IOBluetoothUserNotification,
};
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use super::audio;
use crate::matching::PairedClassic;
use crate::{AudioChange, Error, Result};

const AUDIO_CONNECT_TIMEOUT: Duration = Duration::from_secs(25);
const AUDIO_DISCONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const AUDIO_POLL: Duration = Duration::from_millis(150);
const SPP_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const RUNLOOP_SLICE_SECS: f64 = 0.05;
const K_IO_RETURN_SUCCESS: c_int = 0;

/// Thread-safe handle to wake the IOBluetooth worker's `CFRunLoop`.
struct RunLoopWake(CFRetained<CFRunLoop>);

// SAFETY: `CFRunLoopWakeUp` is documented thread-safe by CoreFoundation.
unsafe impl Send for RunLoopWake {}
// SAFETY: `CFRunLoopWakeUp` is documented thread-safe by CoreFoundation.
unsafe impl Sync for RunLoopWake {}

impl RunLoopWake {
    fn wake(&self) {
        self.0.wake_up();
    }
}

struct WorkerClient {
    tx: std_mpsc::Sender<Cmd>,
    wake: RunLoopWake,
}

impl WorkerClient {
    fn send(&self, cmd: Cmd) -> Result<()> {
        self.tx
            .send(cmd)
            .map_err(|_| Error::Bluetooth("IOBluetooth worker stopped".into()))?;
        self.wake.wake();
        Ok(())
    }
}

static WORKER: LazyLock<std::result::Result<WorkerClient, String>> = LazyLock::new(start_worker);

fn worker() -> Result<&'static WorkerClient> {
    WORKER.as_ref().map_err(|e| Error::Bluetooth(e.clone()))
}

enum Cmd {
    PairedDevices {
        reply: oneshot::Sender<Vec<PairedClassic>>,
    },
    OpenClassic {
        mac: Mac,
        reply: oneshot::Sender<Result<()>>,
    },
    CloseClassic {
        mac: Mac,
        reply: oneshot::Sender<Result<()>>,
    },
    IsClassicConnected {
        mac: Mac,
        reply: oneshot::Sender<bool>,
    },
    OpenSpp {
        mac: Mac,
        uuid: Uuid,
        reply: oneshot::Sender<Result<SppOpened>>,
    },
    WriteSpp {
        id: u64,
        data: Vec<u8>,
        reply: oneshot::Sender<std::result::Result<(), TransportError>>,
    },
    CloseSpp {
        id: u64,
        reply: oneshot::Sender<()>,
    },
    WatchAudioChanges {
        tx: broadcast::Sender<AudioChange>,
    },
}

type SppOpened = (u64, u16, mpsc::Receiver<Vec<u8>>);

// ---------------------------------------------------------------- delegates

struct RfcommIvars {
    rx_tx: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    closed: Arc<AtomicBool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = RfcommIvars]
    struct RfcommDelegate;

    unsafe impl NSObjectProtocol for RfcommDelegate {}

    unsafe impl IOBluetoothRFCOMMChannelDelegate for RfcommDelegate {
        #[unsafe(method(rfcommChannelData:data:length:))]
        unsafe fn rfcomm_data(
            &self,
            _channel: Option<&IOBluetoothRFCOMMChannel>,
            data: *mut c_void,
            length: usize,
        ) {
            if data.is_null() || length == 0 {
                return;
            }
            // SAFETY: IOBluetooth passes a valid buffer of `length` bytes for the callback duration.
            let slice = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) };
            let guard = self.ivars().rx_tx.lock().unwrap();
            if let Some(tx) = guard.as_ref() {
                let _ = tx.try_send(slice.to_vec());
            }
        }

        #[unsafe(method(rfcommChannelClosed:))]
        unsafe fn rfcomm_closed(&self, _channel: Option<&IOBluetoothRFCOMMChannel>) {
            self.ivars().closed.store(true, Ordering::SeqCst);
            self.ivars().rx_tx.lock().unwrap().take();
        }
    }
);

impl RfcommDelegate {
    fn new(tx: mpsc::Sender<Vec<u8>>, closed: Arc<AtomicBool>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(RfcommIvars { rx_tx: Mutex::new(Some(tx)), closed });
        // SAFETY: `NSObject`'s `init` is valid on a freshly allocated subclass.
        unsafe { msg_send![super(this), init] }
    }
}

struct ConnectObserverIvars {
    tx: Mutex<Option<broadcast::Sender<AudioChange>>>,
    disconnect_notes: RefCell<HashMap<Mac, Retained<IOBluetoothUserNotification>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = ConnectObserverIvars]
    struct ConnectObserver;

    unsafe impl NSObjectProtocol for ConnectObserver {}

    impl ConnectObserver {
        #[unsafe(method(onDeviceConnected:device:))]
        unsafe fn on_device_connected(
            &self,
            _note: Option<&IOBluetoothUserNotification>,
            device: Option<&IOBluetoothDevice>,
        ) {
            let Some(dev) = device else { return };
            // SAFETY: querying device address and registering disconnect notification on the run loop thread.
            unsafe {
                if let Some(mac) = device_mac(dev) {
                    if let Some(tx) = self.ivars().tx.lock().unwrap().as_ref() {
                        let _ = tx.send(AudioChange { mac });
                    }
                    let obj: &AnyObject = &*(self as *const Self).cast::<AnyObject>();
                    if let Some(note) = dev.registerForDisconnectNotification_selector(
                        Some(obj),
                        Some(sel!(onDeviceDisconnected:device:)),
                    ) {
                        self.ivars().disconnect_notes.borrow_mut().insert(mac, note);
                    }
                }
            }
        }

        #[unsafe(method(onDeviceDisconnected:device:))]
        unsafe fn on_device_disconnected(
            &self,
            _note: Option<&IOBluetoothUserNotification>,
            device: Option<&IOBluetoothDevice>,
        ) {
            let Some(dev) = device else { return };
            // SAFETY: querying device address on the run loop thread.
            if let Some(mac) = unsafe { device_mac(dev) } {
                self.ivars().disconnect_notes.borrow_mut().remove(&mac);
                if let Some(tx) = self.ivars().tx.lock().unwrap().as_ref() {
                    let _ = tx.send(AudioChange { mac });
                }
            }
        }
    }
);

impl ConnectObserver {
    fn new(tx: broadcast::Sender<AudioChange>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ConnectObserverIvars {
            tx: Mutex::new(Some(tx)),
            disconnect_notes: RefCell::new(HashMap::new()),
        });
        unsafe { msg_send![super(this), init] }
    }
}

struct ActiveSpp {
    channel: Retained<IOBluetoothRFCOMMChannel>,
    _delegate: Retained<RfcommDelegate>,
    closed: Arc<AtomicBool>,
    mtu: u16,
}

static NEXT_SPP_ID: AtomicU64 = AtomicU64::new(1);

fn start_worker() -> std::result::Result<WorkerClient, String> {
    let (cmd_tx, cmd_rx) = std_mpsc::channel::<Cmd>();
    let (ready_tx, ready_rx) = std_mpsc::channel::<std::result::Result<RunLoopWake, String>>();

    std::thread::Builder::new()
        .name("iobluetooth-worker".into())
        .spawn(move || {
            let Some(rl) = CFRunLoop::current() else {
                let _ = ready_tx.send(Err("CFRunLoop::current returned None".into()));
                return;
            };
            let _ = ready_tx.send(Ok(RunLoopWake(rl)));

            let mut spp_channels: HashMap<u64, ActiveSpp> = HashMap::new();
            let mut _connect_observer: Option<Retained<ConnectObserver>> = None;
            let mut _connect_note: Option<Retained<IOBluetoothUserNotification>> = None;

            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    handle_cmd(
                        cmd,
                        &mut spp_channels,
                        &mut _connect_observer,
                        &mut _connect_note,
                    );
                }
                // SAFETY: `kCFRunLoopDefaultMode` is a constant CoreFoundation mode; we run
                // a short slice so both IOBluetooth callbacks and queued commands progress.
                unsafe {
                    CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, RUNLOOP_SLICE_SECS, true);
                }
            }
        })
        .map_err(|e| format!("spawn iobluetooth worker: {e}"))?;

    let wake = ready_rx
        .recv()
        .map_err(|_| "iobluetooth worker exited before starting".to_owned())??;
    Ok(WorkerClient { tx: cmd_tx, wake })
}

fn handle_cmd(
    cmd: Cmd,
    spp_channels: &mut HashMap<u64, ActiveSpp>,
    connect_observer: &mut Option<Retained<ConnectObserver>>,
    connect_note: &mut Option<Retained<IOBluetoothUserNotification>>,
) {
    match cmd {
        Cmd::PairedDevices { reply } => {
            let _ = reply.send(unsafe { read_paired_devices() });
        }
        Cmd::OpenClassic { mac, reply } => {
            let _ = reply.send(unsafe { open_classic_device(mac) });
        }
        Cmd::CloseClassic { mac, reply } => {
            let _ = reply.send(unsafe { close_classic_device(mac) });
        }
        Cmd::IsClassicConnected { mac, reply } => {
            let _ = reply.send(unsafe { is_classic_connected(mac) });
        }
        Cmd::OpenSpp { mac, uuid, reply } => {
            let res = unsafe { open_spp_channel(mac, uuid, spp_channels) };
            let _ = reply.send(res);
        }
        Cmd::WriteSpp { id, data, reply } => {
            let res = unsafe { write_spp_channel(id, &data, spp_channels) };
            let _ = reply.send(res);
        }
        Cmd::CloseSpp { id, reply } => {
            if let Some(active) = spp_channels.remove(&id) {
                active.closed.store(true, Ordering::SeqCst);
                // SAFETY: closing the RFCOMM channel on the owning worker thread.
                unsafe {
                    let _ = active.channel.setDelegate(None);
                    let _ = active.channel.closeChannel();
                }
            }
            let _ = reply.send(());
        }
        Cmd::WatchAudioChanges { tx } => {
            if connect_observer.is_some() {
                return;
            }
            let obs = ConnectObserver::new(tx);
            // SAFETY: registering for global IOBluetooth connect notifications on our run loop thread.
            let note = unsafe {
                let obj: &AnyObject = &*(Retained::as_ptr(&obs).cast::<AnyObject>());
                IOBluetoothDevice::registerForConnectNotifications_selector(
                    Some(obj),
                    Some(sel!(onDeviceConnected:device:)),
                )
            };
            *connect_observer = Some(obs);
            *connect_note = note;
        }
    }
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn device_mac(dev: &IOBluetoothDevice) -> Option<Mac> {
    let addr = unsafe { dev.addressString()? }.to_string();
    addr.replace('-', ":").parse::<Mac>().ok()
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn device_by_mac(mac: Mac) -> Option<Retained<IOBluetoothDevice>> {
    let addr_str = NSString::from_str(&mac.to_string().replace(':', "-"));
    unsafe { IOBluetoothDevice::deviceWithAddressString(Some(&addr_str)) }
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn read_paired_devices() -> Vec<PairedClassic> {
    let Some(arr) = (unsafe { IOBluetoothDevice::pairedDevices() }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let count = arr.count();
    for i in 0..count {
        let obj = arr.objectAtIndex(i);
        let Ok(dev) = obj.downcast::<IOBluetoothDevice>() else {
            continue;
        };
        let Some(mac) = (unsafe { device_mac(&dev) }) else {
            continue;
        };
        let name = unsafe { dev.name() }.to_string();
        let name = (!name.is_empty()).then_some(name);
        out.push(PairedClassic { mac, name });
    }
    out
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn open_classic_device(mac: Mac) -> Result<()> {
    let dev = unsafe { device_by_mac(mac) }
        .ok_or_else(|| Error::DeviceNotFound(mac.to_string()))?;
    if !unsafe { dev.isPaired() } {
        return Err(Error::Bluetooth(format!(
            "{mac} is not paired in macOS Bluetooth settings"
        )));
    }
    let status = unsafe { dev.openConnection() };
    if status == K_IO_RETURN_SUCCESS {
        Ok(())
    } else {
        Err(Error::Bluetooth(format!(
            "IOBluetooth openConnection({mac}) failed (IOReturn 0x{status:08x})"
        )))
    }
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn close_classic_device(mac: Mac) -> Result<()> {
    let Some(dev) = (unsafe { device_by_mac(mac) }) else {
        return Ok(());
    };
    if !unsafe { dev.isConnected() } {
        return Ok(());
    }
    let status = unsafe { dev.closeConnection() };
    if status == K_IO_RETURN_SUCCESS {
        Ok(())
    } else {
        Err(Error::Bluetooth(format!(
            "IOBluetooth closeConnection({mac}) failed (IOReturn 0x{status:08x})"
        )))
    }
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn is_classic_connected(mac: Mac) -> bool {
    unsafe { device_by_mac(mac).is_some_and(|d| d.isConnected()) }
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn open_spp_channel(
    mac: Mac,
    uuid: Uuid,
    spp_channels: &mut HashMap<u64, ActiveSpp>,
) -> Result<(u64, u16, mpsc::Receiver<Vec<u8>>)> {
    let dev = unsafe { device_by_mac(mac) }
        .ok_or_else(|| Error::DeviceNotFound(mac.to_string()))?;
    if !unsafe { dev.isPaired() } {
        return Err(Error::Bluetooth(format!(
            "{mac} is not paired in macOS Bluetooth settings; pair it before using SPP"
        )));
    }

    let bytes = *uuid.as_bytes();
    let sdp_uuid = unsafe {
        IOBluetoothSDPUUID::uuidWithBytes_length(bytes.as_ptr().cast::<c_void>(), bytes.len() as u32)
    }
    .ok_or_else(|| Error::Transport(format!("invalid SPP UUID {uuid}")))?;

    let mut record = unsafe { dev.getServiceRecordForUUID(Some(&sdp_uuid)) };
    if record.is_none() {
        let _ = unsafe { dev.performSDPQuery(None) };
        record = unsafe { dev.getServiceRecordForUUID(Some(&sdp_uuid)) };
    }
    let record = record.ok_or_else(|| {
        Error::Bluetooth(format!("SPP service {uuid} not found in SDP records for {mac}"))
    })?;

    let mut channel_id: BluetoothRFCOMMChannelID = 0;
    let status = unsafe { record.getRFCOMMChannelID(&mut channel_id) };
    if status != K_IO_RETURN_SUCCESS {
        return Err(Error::Bluetooth(format!(
            "SDP record for {uuid} has no RFCOMM channel ID (IOReturn 0x{status:08x})"
        )));
    }

    let (rx_tx, rx) = mpsc::channel(64);
    let closed = Arc::new(AtomicBool::new(false));
    let delegate = RfcommDelegate::new(rx_tx, closed.clone());
    let mut channel: Option<Retained<IOBluetoothRFCOMMChannel>> = None;
    let status = unsafe {
        let delegate_obj: &AnyObject = &*(Retained::as_ptr(&delegate).cast::<AnyObject>());
        dev.openRFCOMMChannelSync_withChannelID_delegate(
            Some(&mut channel),
            channel_id,
            Some(delegate_obj),
        )
    };
    if status != K_IO_RETURN_SUCCESS {
        return Err(Error::Bluetooth(format!(
            "openRFCOMMChannelSync({mac}, ch={channel_id}) failed (IOReturn 0x{status:08x})"
        )));
    }
    let channel = channel
        .ok_or_else(|| Error::Bluetooth("openRFCOMMChannelSync returned nil channel".into()))?;
    let mtu = unsafe { channel.getMTU() }.max(64);
    let id = NEXT_SPP_ID.fetch_add(1, Ordering::Relaxed);
    spp_channels.insert(id, ActiveSpp { channel, _delegate: delegate, closed, mtu });
    Ok((id, mtu, rx))
}

/// # Safety
/// Must be called on the IOBluetooth worker thread.
unsafe fn write_spp_channel(
    id: u64,
    data: &[u8],
    spp_channels: &mut HashMap<u64, ActiveSpp>,
) -> std::result::Result<(), TransportError> {
    let Some(active) = spp_channels.get(&id) else {
        return Err(TransportError::Disconnected);
    };
    if active.closed.load(Ordering::SeqCst) || !unsafe { active.channel.isOpen() } {
        return Err(TransportError::Disconnected);
    }
    let mtu = usize::from(active.mtu.max(1));
    for chunk in data.chunks(mtu) {
        let mut buf = chunk.to_vec();
        let status = unsafe {
            active
                .channel
                .writeSync_length(buf.as_mut_ptr().cast::<c_void>(), buf.len() as u16)
        };
        if status != K_IO_RETURN_SUCCESS {
            return Err(TransportError::Write(format!(
                "IOBluetooth RFCOMM writeSync failed (IOReturn 0x{status:08x})"
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- public async API

pub(super) async fn paired_devices() -> Vec<PairedClassic> {
    let Ok(w) = worker() else {
        return Vec::new();
    };
    let (tx, rx) = oneshot::channel();
    if w.send(Cmd::PairedDevices { reply: tx }).is_err() {
        return Vec::new();
    }
    rx.await.unwrap_or_default()
}

pub(super) async fn connect_audio(mac: Mac) -> Result<()> {
    let w = worker()?;
    let (tx, rx) = oneshot::channel();
    w.send(Cmd::OpenClassic { mac, reply: tx })?;
    rx.await
        .map_err(|_| Error::Bluetooth("IOBluetooth worker dropped connect_audio reply".into()))??;

    let deadline = Instant::now() + AUDIO_CONNECT_TIMEOUT;
    loop {
        let up = tokio::task::spawn_blocking(move || audio::has_bluetooth_audio_device(mac))
            .await
            .unwrap_or(false);
        if up {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout("waiting for Bluetooth audio profile on macOS"));
        }
        sleep(AUDIO_POLL).await;
    }
}

pub(super) async fn disconnect_audio(mac: Mac) -> Result<()> {
    let w = worker()?;
    let (tx, rx) = oneshot::channel();
    w.send(Cmd::CloseClassic { mac, reply: tx })?;
    rx.await
        .map_err(|_| Error::Bluetooth("IOBluetooth worker dropped disconnect_audio reply".into()))??;

    let deadline = Instant::now() + AUDIO_DISCONNECT_TIMEOUT;
    loop {
        let audio_up = tokio::task::spawn_blocking(move || audio::has_bluetooth_audio_device(mac))
            .await
            .unwrap_or(false);
        let (conn_tx, conn_rx) = oneshot::channel();
        let classic_up = if w.send(Cmd::IsClassicConnected { mac, reply: conn_tx }).is_ok() {
            conn_rx.await.unwrap_or(false)
        } else {
            false
        };
        if !audio_up && !classic_up {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout("waiting for Bluetooth audio link to disconnect"));
        }
        sleep(AUDIO_POLL).await;
    }
}

pub(super) fn watch_audio_changes(tx: broadcast::Sender<AudioChange>) {
    if let Ok(w) = worker() {
        let _ = w.send(Cmd::WatchAudioChanges { tx });
    }
}

pub(super) async fn connect_spp(mac: Mac, uuid_str: &str) -> Result<(Link, SppHandle)> {
    let uuid = Uuid::parse_str(uuid_str)
        .map_err(|e| Error::Transport(format!("bad SPP UUID {uuid_str}: {e}")))?;
    let w = worker()?;
    let (tx, rx) = oneshot::channel();
    w.send(Cmd::OpenSpp { mac, uuid, reply: tx })?;
    let (id, _mtu, data_rx) = timeout(SPP_CONNECT_TIMEOUT, rx)
        .await
        .map_err(|_| Error::Timeout("opening macOS RFCOMM SPP channel"))?
        .map_err(|_| Error::Bluetooth("IOBluetooth worker dropped SPP reply".into()))??;

    let link = Link { notifications: data_rx, writer: Box::new(SppWriter { id }) };
    Ok((link, SppHandle { id }))
}

struct SppWriter {
    id: u64,
}

impl FrameWriter for SppWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        let id = self.id;
        let data = frame.to_vec();
        Box::pin(async move {
            let w = worker().map_err(|e| TransportError::Write(e.to_string()))?;
            let (tx, rx) = oneshot::channel();
            w.send(Cmd::WriteSpp { id, data, reply: tx })
                .map_err(|_| TransportError::Disconnected)?;
            rx.await.map_err(|_| TransportError::Disconnected)?
        })
    }
}

pub(crate) struct SppHandle {
    id: u64,
}

impl SppHandle {
    pub(super) async fn disconnect(&self) {
        if let Ok(w) = worker() {
            let (tx, rx) = oneshot::channel();
            if w.send(Cmd::CloseSpp { id: self.id, reply: tx }).is_ok() {
                let _ = timeout(Duration::from_secs(3), rx).await;
            }
        }
    }
}
