//! macOS CoreBluetooth GATT backend: scanning, cached/connected peripheral
//! discovery, GATT service/characteristic binding, and notifications.
//!
//! One process-wide `CBCentralManager` runs on a dedicated serial GCD queue.
//! All CoreBluetooth calls and delegate callbacks execute on that same queue,
//! so Objective-C objects never cross threads unsafely and both CLI and GUI
//! hosts work identically.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, Message, define_class, msg_send};
use objc2_core_bluetooth::{
    CBAdvertisementDataLocalNameKey, CBAdvertisementDataManufacturerDataKey, CBCentralManager,
    CBCentralManagerDelegate, CBCharacteristic, CBCharacteristicProperties,
    CBCharacteristicWriteType, CBManagerState, CBPeripheral, CBPeripheralDelegate, CBService,
    CBUUID,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSNumber, NSString, NSUUID};
use rose_proto::Transport;
use rose_registry::MODELS;
use rose_session::{FrameWriter, Link, TransportError, WriteFuture};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{sleep, timeout};

use super::classic;
use crate::matching::{
    advert_hex, canonical_uuid, identify_device, match_classic_mac, parse_manufacturer_blob,
};
use crate::{Advert, DeviceId, Error, Result, Source};

const POWER_ON_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const FIND_SCAN_TIMEOUT: Duration = Duration::from_secs(6);

// ---------------------------------------------------------------- shared state

#[derive(Default)]
struct ScannedEntry {
    name: Option<String>,
    rssi: Option<i16>,
    manufacturer_raw: Option<Vec<u8>>,
    source: Option<Source>,
}

struct SessionSlot {
    services_waiter: Option<oneshot::Sender<std::result::Result<(), String>>>,
    chars_waiter: Option<oneshot::Sender<std::result::Result<(), String>>>,
    notify_waiter: Option<oneshot::Sender<std::result::Result<(), String>>>,
    write_waiter: Option<oneshot::Sender<std::result::Result<(), String>>>,
    notify_uuid: Option<String>,
    rx_tx: Option<mpsc::Sender<Vec<u8>>>,
}

struct SharedState {
    power_tx: watch::Sender<CBManagerState>,
    scanning: bool,
    scan_results: HashMap<String, ScannedEntry>,
    connect_waiters: HashMap<String, oneshot::Sender<std::result::Result<(), String>>>,
    sessions: HashMap<String, SessionSlot>,
}

impl SharedState {
    fn new(power_tx: watch::Sender<CBManagerState>) -> Self {
        Self {
            power_tx,
            scanning: false,
            scan_results: HashMap::new(),
            connect_waiters: HashMap::new(),
            sessions: HashMap::new(),
        }
    }
}

/// Objective-C objects owned strictly by the serial CoreBluetooth dispatch queue.
struct QueueOwned {
    central: Retained<CBCentralManager>,
    delegate: Retained<BleDelegate>,
    peripherals: HashMap<String, Retained<CBPeripheral>>,
    write_chars: HashMap<String, (Retained<CBCharacteristic>, CBCharacteristicWriteType)>,
    notify_chars: HashMap<String, Retained<CBCharacteristic>>,
}

/// Access wrapper: every touch of `QueueOwned` happens inside `queue.exec_async` / `exec_sync`.
struct SerializedQueueOwned(Mutex<QueueOwned>);

// SAFETY: `SerializedQueueOwned` is only ever locked inside `Central.queue`,
// which is a serial `DispatchQueue`.
unsafe impl Send for SerializedQueueOwned {}
// SAFETY: same serial-queue confinement as `Send`.
unsafe impl Sync for SerializedQueueOwned {}

struct Central {
    queue: DispatchRetained<DispatchQueue>,
    owned: Arc<SerializedQueueOwned>,
    state: Arc<Mutex<SharedState>>,
    power_rx: watch::Receiver<CBManagerState>,
}

// SAFETY: `DispatchQueue` is thread-safe; `owned` is only accessed on `queue`.
unsafe impl Send for Central {}
// SAFETY: `DispatchQueue` is thread-safe; `owned` is only accessed on `queue`.
unsafe impl Sync for Central {}

static CENTRAL: LazyLock<Central> = LazyLock::new(init_central);

fn central() -> &'static Central {
    &CENTRAL
}

// ---------------------------------------------------------------- delegate

struct DelegateIvars {
    state: Arc<Mutex<SharedState>>,
    owned: OnceLock<Arc<SerializedQueueOwned>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = DelegateIvars]
    struct BleDelegate;

    unsafe impl NSObjectProtocol for BleDelegate {}

    unsafe impl CBCentralManagerDelegate for BleDelegate {
        #[unsafe(method(centralManagerDidUpdateState:))]
        unsafe fn did_update_state(&self, central: &CBCentralManager) {
            let state = unsafe { central.state() };
            let guard = self.ivars().state.lock().unwrap();
            let _ = guard.power_tx.send(state);
        }

        #[unsafe(method(centralManager:didDiscoverPeripheral:advertisementData:RSSI:))]
        unsafe fn did_discover_peripheral(
            &self,
            _central: &CBCentralManager,
            peripheral: &CBPeripheral,
            advertisement_data: &NSDictionary<NSString, AnyObject>,
            rssi: &NSNumber,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            if let Some(owned) = self.ivars().owned.get() {
                owned.0.lock().unwrap().peripherals.insert(id.clone(), peripheral.retain());
            }
            let local_name = unsafe {
                advertisement_data
                    .objectForKey(CBAdvertisementDataLocalNameKey)
                    .and_then(|o| o.downcast::<NSString>().ok())
                    .map(|s| s.to_string())
            };
            let periph_name = unsafe { peripheral.name() }.map(|s| s.to_string());
            let name = local_name.or(periph_name).filter(|s| !s.is_empty());

            let mfg_raw = unsafe {
                advertisement_data
                    .objectForKey(CBAdvertisementDataManufacturerDataKey)
                    .and_then(|o| o.downcast::<NSData>().ok())
                    .map(|d| d.to_vec())
            };
            let rssi_val = rssi.shortValue();
            let rssi_opt = (rssi_val != 127).then_some(rssi_val);

            let mut state = self.ivars().state.lock().unwrap();
            if !state.scanning {
                return;
            }
            let entry = state.scan_results.entry(id).or_default();
            if name.is_some() {
                entry.name = name;
            }
            if rssi_opt.is_some() {
                entry.rssi = rssi_opt;
            }
            if mfg_raw.as_ref().is_some_and(|v| !v.is_empty()) {
                entry.manufacturer_raw = mfg_raw;
            }
            entry.source = Some(Source::Advertisement);
        }

        #[unsafe(method(centralManager:didConnectPeripheral:))]
        unsafe fn did_connect_peripheral(
            &self,
            _central: &CBCentralManager,
            peripheral: &CBPeripheral,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(waiter) = state.connect_waiters.remove(&id) {
                let _ = waiter.send(Ok(()));
            }
        }

        #[unsafe(method(centralManager:didFailToConnectPeripheral:error:))]
        unsafe fn did_fail_to_connect(
            &self,
            _central: &CBCentralManager,
            peripheral: &CBPeripheral,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let msg = err_string(error, "failed to connect");
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(waiter) = state.connect_waiters.remove(&id) {
                let _ = waiter.send(Err(msg));
            }
        }

        #[unsafe(method(centralManager:didDisconnectPeripheral:error:))]
        unsafe fn did_disconnect_peripheral(
            &self,
            _central: &CBCentralManager,
            peripheral: &CBPeripheral,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let msg = err_string(error, "disconnected");
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(waiter) = state.connect_waiters.remove(&id) {
                let _ = waiter.send(Err(msg.clone()));
            }
            if let Some(mut slot) = state.sessions.remove(&id) {
                if let Some(w) = slot.services_waiter.take() {
                    let _ = w.send(Err(msg.clone()));
                }
                if let Some(w) = slot.chars_waiter.take() {
                    let _ = w.send(Err(msg.clone()));
                }
                if let Some(w) = slot.notify_waiter.take() {
                    let _ = w.send(Err(msg.clone()));
                }
                if let Some(w) = slot.write_waiter.take() {
                    let _ = w.send(Err(msg));
                }
                // Dropping `rx_tx` signals disconnect to `rose-session`.
                slot.rx_tx.take();
            }
            if let Some(owned) = self.ivars().owned.get() {
                let mut o = owned.0.lock().unwrap();
                o.write_chars.remove(&id);
                o.notify_chars.remove(&id);
            }
        }
    }

    unsafe impl CBPeripheralDelegate for BleDelegate {
        #[unsafe(method(peripheral:didDiscoverServices:))]
        unsafe fn did_discover_services(
            &self,
            peripheral: &CBPeripheral,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(slot) = state.sessions.get_mut(&id)
                && let Some(waiter) = slot.services_waiter.take()
            {
                let res = match error {
                    Some(e) => Err(e.localizedDescription().to_string()),
                    None => Ok(()),
                };
                let _ = waiter.send(res);
            }
        }

        #[unsafe(method(peripheral:didDiscoverCharacteristicsForService:error:))]
        unsafe fn did_discover_characteristics(
            &self,
            peripheral: &CBPeripheral,
            _service: &CBService,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(slot) = state.sessions.get_mut(&id)
                && let Some(waiter) = slot.chars_waiter.take()
            {
                let res = match error {
                    Some(e) => Err(e.localizedDescription().to_string()),
                    None => Ok(()),
                };
                let _ = waiter.send(res);
            }
        }

        #[unsafe(method(peripheral:didUpdateNotificationStateForCharacteristic:error:))]
        unsafe fn did_update_notify_state(
            &self,
            peripheral: &CBPeripheral,
            _characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(slot) = state.sessions.get_mut(&id)
                && let Some(waiter) = slot.notify_waiter.take()
            {
                let res = match error {
                    Some(e) => Err(e.localizedDescription().to_string()),
                    None => Ok(()),
                };
                let _ = waiter.send(res);
            }
        }

        #[unsafe(method(peripheral:didWriteValueForCharacteristic:error:))]
        unsafe fn did_write_value(
            &self,
            peripheral: &CBPeripheral,
            _characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let mut state = self.ivars().state.lock().unwrap();
            if let Some(slot) = state.sessions.get_mut(&id)
                && let Some(waiter) = slot.write_waiter.take()
            {
                let res = match error {
                    Some(e) => Err(e.localizedDescription().to_string()),
                    None => Ok(()),
                };
                let _ = waiter.send(res);
            }
        }

        #[unsafe(method(peripheral:didUpdateValueForCharacteristic:error:))]
        unsafe fn did_update_value(
            &self,
            peripheral: &CBPeripheral,
            characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            if error.is_some() {
                return;
            }
            let id = unsafe { peripheral.identifier().UUIDString().to_string() };
            let uuid = canonical_uuid(&unsafe { characteristic.UUID().UUIDString().to_string() });
            let Some(data) = (unsafe { characteristic.value() }) else {
                return;
            };
            let bytes = data.to_vec();
            let state = self.ivars().state.lock().unwrap();
            if let Some(slot) = state.sessions.get(&id)
                && slot.notify_uuid.as_deref() == Some(uuid.as_str())
                && let Some(tx) = slot.rx_tx.as_ref()
            {
                let _ = tx.try_send(bytes);
            }
        }
    }
);

impl BleDelegate {
    fn new(state: Arc<Mutex<SharedState>>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(DelegateIvars { state, owned: OnceLock::new() });
        // SAFETY: `NSObject`'s `init` is valid on a freshly allocated subclass.
        unsafe { msg_send![super(this), init] }
    }
}

fn err_string(error: Option<&NSError>, fallback: &str) -> String {
    error.map_or_else(|| fallback.to_owned(), |e| e.localizedDescription().to_string())
}

fn init_central() -> Central {
    let (power_tx, power_rx) = watch::channel(CBManagerState::Unknown);
    let state = Arc::new(Mutex::new(SharedState::new(power_tx)));
    let queue = DispatchQueue::new("io.github.dohex.openrose.ble", DispatchQueueAttr::SERIAL);
    let delegate = BleDelegate::new(state.clone());
    let central = unsafe {
        let proto = ProtocolObject::from_ref(&*delegate);
        CBCentralManager::initWithDelegate_queue(
            CBCentralManager::alloc(),
            Some(proto),
            Some(&queue),
        )
    };
    let owned = Arc::new(SerializedQueueOwned(Mutex::new(QueueOwned {
        central,
        delegate: delegate.clone(),
        peripherals: HashMap::new(),
        write_chars: HashMap::new(),
        notify_chars: HashMap::new(),
    })));
    let _ = delegate.ivars().owned.set(owned.clone());
    Central { queue, owned, state, power_rx }
}

async fn ensure_powered_on() -> Result<&'static Central> {
    let c = central();
    let mut rx = c.power_rx.clone();
    let deadline = tokio::time::Instant::now() + POWER_ON_TIMEOUT;
    loop {
        let current = *rx.borrow_and_update();
        match current {
            CBManagerState::PoweredOn => return Ok(c),
            CBManagerState::Unsupported => return Err(Error::NoAdapter),
            CBManagerState::PoweredOff => {
                return Err(Error::Bluetooth("Bluetooth is powered off".into()));
            }
            CBManagerState::Unauthorized => {
                return Err(Error::Bluetooth(
                    "Bluetooth permission denied in macOS Privacy & Security settings".into(),
                ));
            }
            _ => {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                if remaining.is_zero() {
                    return Err(Error::NoAdapter);
                }
                if timeout(remaining, rx.changed()).await.is_err() {
                    return Err(Error::NoAdapter);
                }
            }
        }
    }
}

fn known_service_cbuuids() -> Retained<NSArray<CBUUID>> {
    let mut seen = HashSet::new();
    let mut uuids = Vec::new();
    for m in MODELS {
        let svc = rose_proto::codec_for(m).transport().service;
        if seen.insert(svc) {
            let s = NSString::from_str(svc);
            // SAFETY: `CBUUID::UUIDWithString` accepts any valid 16/32/128-bit UUID string.
            uuids.push(unsafe { CBUUID::UUIDWithString(&s) });
        }
    }
    NSArray::from_retained_slice(&uuids)
}

// ---------------------------------------------------------------- scan

pub(super) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let c = ensure_powered_on().await?;
    {
        let mut s = c.state.lock().unwrap();
        s.scan_results.clear();
        s.scanning = true;
    }

    let owned = c.owned.clone();
    c.queue.exec_async(move || {
        let o = owned.0.lock().unwrap();
        // SAFETY: invoked on the central's serial GCD queue while powered on.
        unsafe { o.central.scanForPeripheralsWithServices_options(None, None) };
    });

    sleep(duration).await;

    let (stop_tx, stop_rx) = oneshot::channel();
    let owned = c.owned.clone();
    let state_ref = c.state.clone();
    c.queue.exec_async(move || {
        let mut o = owned.0.lock().unwrap();
        // SAFETY: stopping scan and querying already-connected peripherals on the serial queue.
        unsafe {
            o.central.stopScan();
            let svc_uuids = known_service_cbuuids();
            let connected = o.central.retrieveConnectedPeripheralsWithServices(&svc_uuids);
            let mut s = state_ref.lock().unwrap();
            s.scanning = false;
            for i in 0..connected.count() {
                let p = connected.objectAtIndex(i);
                let id = p.identifier().UUIDString().to_string();
                let name = p.name().map(|n| n.to_string()).filter(|n| !n.is_empty());
                o.peripherals.insert(id.clone(), p);
                s.scan_results.entry(id).or_insert_with(|| ScannedEntry {
                    name,
                    rssi: None,
                    manufacturer_raw: None,
                    source: Some(Source::Cache),
                });
            }
        }
        let _ = stop_tx.send(());
    });
    let _ = stop_rx.await;

    let paired = classic::paired_devices().await;
    let raw_entries: Vec<(String, ScannedEntry)> = {
        let mut s = c.state.lock().unwrap();
        s.scan_results.drain().collect()
    };

    let mut matched_macs = HashSet::new();
    let mut adverts = Vec::with_capacity(raw_entries.len() + paired.len());
    for (uuid, entry) in raw_entries {
        let mfg_pair = entry.manufacturer_raw.as_deref().and_then(parse_manufacturer_blob);
        let mfg_slice: Vec<(u16, &[u8])> = mfg_pair.into_iter().collect();
        let manufacturer_hex = advert_hex(&mfg_slice);
        let model = identify_device(entry.name.as_deref(), &mfg_slice);
        let audio = match_classic_mac(entry.name.as_deref(), model, &paired);
        if let Some(mac) = audio {
            matched_macs.insert(mac);
        }
        adverts.push(Advert {
            device: DeviceId { control: uuid, audio },
            name: entry.name,
            rssi: entry.rssi,
            manufacturer_hex,
            model,
            source: entry.source.unwrap_or(Source::Advertisement),
        });
    }

    // Include paired ROSE Classic devices not seen over LE (e.g. non-advertising or SPP-only).
    for p in paired {
        if matched_macs.contains(&p.mac) {
            continue;
        }
        let model = identify_device(p.name.as_deref(), &[]);
        if model.is_some() {
            adverts.push(Advert {
                device: DeviceId::from_address(p.mac.to_string()),
                name: p.name,
                rssi: None,
                manufacturer_hex: String::new(),
                model,
                source: Source::Cache,
            });
        }
    }

    adverts.sort_by(|a, b| {
        b.model
            .is_some()
            .cmp(&a.model.is_some())
            .then_with(|| b.rssi.unwrap_or(i16::MIN).cmp(&a.rssi.unwrap_or(i16::MIN)))
    });
    Ok(adverts)
}

// ---------------------------------------------------------------- connect

async fn resolve_peripheral_id(c: &'static Central, device: &DeviceId) -> Result<String> {
    let target = device.control.clone();
    // 1. Direct lookup in retained cache or `retrievePeripheralsWithIdentifiers`.
    let (tx, rx) = oneshot::channel();
    let owned = c.owned.clone();
    let target_clone = target.clone();
    c.queue.exec_async(move || {
        let mut o = owned.0.lock().unwrap();
        if let Some((k, _)) = o
            .peripherals
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&target_clone))
        {
            let _ = tx.send(Some(k.clone()));
            return;
        }
        let ns_str = NSString::from_str(&target_clone);
        if let Some(ns_uuid) = NSUUID::initWithUUIDString(NSUUID::alloc(), &ns_str) {
            let arr = NSArray::from_retained_slice(&[ns_uuid]);
            // SAFETY: invoked on the central's serial GCD queue.
            let found = unsafe { o.central.retrievePeripheralsWithIdentifiers(&arr) };
            if found.count() > 0 {
                let p = found.objectAtIndex(0);
                let id = unsafe { p.identifier().UUIDString().to_string() };
                o.peripherals.insert(id.clone(), p);
                let _ = tx.send(Some(id));
                return;
            }
        }
        let _ = tx.send(None);
    });
    if let Ok(Some(id)) = rx.await {
        return Ok(id);
    }

    // 2. Fallback: short scan and match either by UUID or by `device.audio` MAC.
    let found = scan(FIND_SCAN_TIMEOUT).await?;
    if let Some(a) = found.iter().find(|a| {
        a.device.control.eq_ignore_ascii_case(&target)
            || (device.audio.is_some() && a.device.audio == device.audio)
    }) {
        // Make sure it's actually a CoreBluetooth peripheral (not a Classic-only cache entry).
        let (tx, rx) = oneshot::channel();
        let owned = c.owned.clone();
        let cand = a.device.control.clone();
        c.queue.exec_async(move || {
            let o = owned.0.lock().unwrap();
            let present = o.peripherals.contains_key(&cand);
            let _ = tx.send(present);
        });
        if rx.await.unwrap_or(false) {
            return Ok(a.device.control.clone());
        }
    }

    Err(Error::DeviceNotFound(target))
}

pub(super) async fn connect(device: &DeviceId, transport: &Transport) -> Result<(Link, GattHandle)> {
    let c = ensure_powered_on().await?;
    let id = resolve_peripheral_id(c, device).await?;

    let (conn_tx, conn_rx) = oneshot::channel();
    let (rx_tx, rx) = mpsc::channel(64);
    let expected_service = canonical_uuid(transport.service);
    let expected_write = canonical_uuid(transport.write);
    let expected_notify = canonical_uuid(transport.notify);

    {
        let mut s = c.state.lock().unwrap();
        s.connect_waiters.insert(id.clone(), conn_tx);
        s.sessions.insert(
            id.clone(),
            SessionSlot {
                services_waiter: None,
                chars_waiter: None,
                notify_waiter: None,
                write_waiter: None,
                notify_uuid: Some(expected_notify.clone()),
                rx_tx: Some(rx_tx),
            },
        );
    }

    let owned = c.owned.clone();
    let id_clone = id.clone();
    c.queue.exec_async(move || {
        let o = owned.0.lock().unwrap();
        if let Some(p) = o.peripherals.get(&id_clone) {
            // SAFETY: setting peripheral delegate and initiating connect on the serial queue.
            unsafe {
                let proto = ProtocolObject::from_ref(&*o.delegate);
                p.setDelegate(Some(proto));
                o.central.connectPeripheral_options(p, None);
            }
        }
    });

    let connect_res = timeout(CONNECT_TIMEOUT, conn_rx).await;
    match connect_res {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(e))) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Bluetooth(format!("connect: {e}")));
        }
        Ok(Err(_)) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Bluetooth("connect cancelled".into()));
        }
        Err(_) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Timeout("connecting to peripheral"));
        }
    }

    // Discover services.
    let (svc_tx, svc_rx) = oneshot::channel();
    {
        let mut s = c.state.lock().unwrap();
        if let Some(slot) = s.sessions.get_mut(&id) {
            slot.services_waiter = Some(svc_tx);
        }
    }
    let owned = c.owned.clone();
    let id_clone = id.clone();
    c.queue.exec_async(move || {
        let o = owned.0.lock().unwrap();
        if let Some(p) = o.peripherals.get(&id_clone) {
            // SAFETY: invoking `discoverServices:nil` on the central's serial queue.
            unsafe { p.discoverServices(None) };
        }
    });
    match timeout(DISCOVERY_TIMEOUT, svc_rx).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(e))) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Bluetooth(format!("discoverServices: {e}")));
        }
        _ => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Timeout("discovering GATT services"));
        }
    }

    // Locate control service and discover its characteristics.
    let (svc_found_tx, svc_found_rx) = oneshot::channel();
    let (chars_tx, chars_rx) = oneshot::channel();
    {
        let mut s = c.state.lock().unwrap();
        if let Some(slot) = s.sessions.get_mut(&id) {
            slot.chars_waiter = Some(chars_tx);
        }
    }
    let owned = c.owned.clone();
    let id_clone = id.clone();
    let expected_svc_clone = expected_service.clone();
    c.queue.exec_async(move || {
        let o = owned.0.lock().unwrap();
        let Some(p) = o.peripherals.get(&id_clone) else {
            let _ = svc_found_tx.send(Err(Vec::new()));
            return;
        };
        let mut found_uuids = Vec::new();
        let mut matched: Option<Retained<CBService>> = None;
        // SAFETY: inspecting discovered services on the serial queue.
        if let Some(services) = unsafe { p.services() } {
            for i in 0..services.count() {
                let svc = services.objectAtIndex(i);
                let u = canonical_uuid(&unsafe { svc.UUID().UUIDString().to_string() });
                if u == expected_svc_clone {
                    matched = Some(svc);
                    break;
                }
                found_uuids.push(u);
            }
        }
        match matched {
            Some(svc) => {
                // SAFETY: discovering characteristics of the matched service on the serial queue.
                unsafe { p.discoverCharacteristics_forService(None, &svc) };
                let _ = svc_found_tx.send(Ok(()));
            }
            None => {
                let _ = svc_found_tx.send(Err(found_uuids));
            }
        }
    });

    if let Ok(Err(found)) = svc_found_rx.await {
        cleanup_peripheral(c, &id).await;
        return Err(Error::ServiceNotFound { service: transport.service, found });
    }
    match timeout(DISCOVERY_TIMEOUT, chars_rx).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(e))) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Bluetooth(format!("discoverCharacteristics: {e}")));
        }
        _ => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Timeout("discovering GATT characteristics"));
        }
    }

    // Bind write & notify characteristics and enable notifications.
    let (bind_tx, bind_rx) = oneshot::channel();
    let (notify_tx, notify_rx) = oneshot::channel();
    {
        let mut s = c.state.lock().unwrap();
        if let Some(slot) = s.sessions.get_mut(&id) {
            slot.notify_waiter = Some(notify_tx);
        }
    }
    let owned = c.owned.clone();
    let id_clone = id.clone();
    let expected_svc_clone = expected_service;
    let expected_write_clone = expected_write;
    let expected_notify_clone = expected_notify;
    c.queue.exec_async(move || {
        let mut o = owned.0.lock().unwrap();
        let Some(p) = o.peripherals.get(&id_clone).cloned() else {
            let _ = bind_tx.send(Err("peripheral disappeared".into()));
            return;
        };
        let mut write_c: Option<Retained<CBCharacteristic>> = None;
        let mut notify_c: Option<Retained<CBCharacteristic>> = None;
        // SAFETY: reading discovered services & characteristics on the serial queue.
        if let Some(services) = unsafe { p.services() } {
            for i in 0..services.count() {
                let svc = services.objectAtIndex(i);
                if canonical_uuid(&unsafe { svc.UUID().UUIDString().to_string() })
                    != expected_svc_clone
                {
                    continue;
                }
                if let Some(chars) = unsafe { svc.characteristics() } {
                    for j in 0..chars.count() {
                        let ch = chars.objectAtIndex(j);
                        let u = canonical_uuid(&unsafe { ch.UUID().UUIDString().to_string() });
                        if u == expected_write_clone {
                            write_c = Some(ch.clone());
                        }
                        if u == expected_notify_clone {
                            notify_c = Some(ch);
                        }
                    }
                }
            }
        }
        let (Some(write_ch), Some(notify_ch)) = (write_c, notify_c) else {
            let _ = bind_tx.send(Err(
                "control service is missing write or notify characteristic".into(),
            ));
            return;
        };
        let props = unsafe { write_ch.properties() };
        let write_type = if props.contains(CBCharacteristicProperties::Write) {
            CBCharacteristicWriteType::WithResponse
        } else {
            CBCharacteristicWriteType::WithoutResponse
        };
        // SAFETY: enabling notifications on the serial queue.
        unsafe { p.setNotifyValue_forCharacteristic(true, &notify_ch) };
        o.write_chars.insert(id_clone.clone(), (write_ch, write_type));
        o.notify_chars.insert(id_clone, notify_ch);
        let _ = bind_tx.send(Ok(()));
    });

    if let Ok(Err(e)) = bind_rx.await {
        cleanup_peripheral(c, &id).await;
        return Err(Error::Bluetooth(e));
    }
    match timeout(DISCOVERY_TIMEOUT, notify_rx).await {
        Ok(Ok(Ok(()))) => {}
        Ok(Ok(Err(e))) => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Bluetooth(format!("setNotifyValue: {e}")));
        }
        _ => {
            cleanup_peripheral(c, &id).await;
            return Err(Error::Timeout("subscribing to GATT notifications"));
        }
    }

    let link = Link { notifications: rx, writer: Box::new(GattWriter { id: id.clone() }) };
    Ok((link, GattHandle { id }))
}

async fn cleanup_peripheral(c: &'static Central, id: &str) {
    {
        let mut s = c.state.lock().unwrap();
        s.connect_waiters.remove(id);
        s.sessions.remove(id);
    }
    let (tx, rx) = oneshot::channel();
    let owned = c.owned.clone();
    let id_owned = id.to_owned();
    c.queue.exec_async(move || {
        let mut o = owned.0.lock().unwrap();
        let notify_ch = o.notify_chars.remove(&id_owned);
        o.write_chars.remove(&id_owned);
        if let Some(p) = o.peripherals.get(&id_owned) {
            // SAFETY: unsubscribing and cancelling peripheral connection on the serial queue.
            unsafe {
                if let Some(ch) = notify_ch {
                    p.setNotifyValue_forCharacteristic(false, &ch);
                }
                o.central.cancelPeripheralConnection(p);
            }
        }
        let _ = tx.send(());
    });
    let _ = timeout(Duration::from_secs(3), rx).await;
}

// ---------------------------------------------------------------- writer / handle

struct GattWriter {
    id: String,
}

impl FrameWriter for GattWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        let id = self.id.clone();
        let bytes = frame.to_vec();
        Box::pin(async move {
            let c = central();
            let (dispatch_tx, dispatch_rx) = oneshot::channel();
            let (wait_tx, wait_rx) = oneshot::channel();
            {
                let mut s = c.state.lock().unwrap();
                let Some(slot) = s.sessions.get_mut(&id) else {
                    return Err(TransportError::Disconnected);
                };
                slot.write_waiter = Some(wait_tx);
            }

            let owned = c.owned.clone();
            let id_clone = id.clone();
            c.queue.exec_async(move || {
                let o = owned.0.lock().unwrap();
                let (Some(p), Some((ch, write_type))) =
                    (o.peripherals.get(&id_clone), o.write_chars.get(&id_clone))
                else {
                    let _ = dispatch_tx.send(Err(TransportError::Disconnected));
                    return;
                };
                let data = NSData::with_bytes(&bytes);
                // SAFETY: writing characteristic value on the central's serial queue.
                unsafe { p.writeValue_forCharacteristic_type(&data, ch, *write_type) };
                let _ = dispatch_tx.send(Ok(*write_type == CBCharacteristicWriteType::WithResponse));
            });

            let needs_ack = dispatch_rx
                .await
                .map_err(|_| TransportError::Disconnected)??;
            if !needs_ack {
                let mut s = c.state.lock().unwrap();
                if let Some(slot) = s.sessions.get_mut(&id) {
                    slot.write_waiter.take();
                }
                return Ok(());
            }

            match timeout(WRITE_TIMEOUT, wait_rx).await {
                Ok(Ok(Ok(()))) => Ok(()),
                Ok(Ok(Err(e))) => Err(TransportError::Write(format!("GATT write: {e}"))),
                Ok(Err(_)) => Err(TransportError::Disconnected),
                Err(_) => {
                    let mut s = c.state.lock().unwrap();
                    if let Some(slot) = s.sessions.get_mut(&id) {
                        slot.write_waiter.take();
                    }
                    Err(TransportError::Write("GATT write timed out".into()))
                }
            }
        })
    }
}

pub(crate) struct GattHandle {
    id: String,
}

impl GattHandle {
    pub(super) async fn disconnect(&self) {
        cleanup_peripheral(central(), &self.id).await;
    }
}
