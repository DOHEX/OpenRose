//! The parts of a btleplug GATT backend every platform shares: scan event
//! collection, control characteristic lookup, subscribing, the notification
//! pump, and the control handle.
//!
//! A backend using this module provides two hooks in `crate::imp`:
//! `link_down(&Peripheral, address)`, which takes the LE link down, and
//! `is_link_lost(&btleplug::Error)`, which tells a write error that means the
//! link is gone.

use std::collections::HashSet;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use btleplug::api::{
    Central, CentralEvent, CharPropFlags, Characteristic, Peripheral as _, PeripheralProperties,
    ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Peripheral, PeripheralId};
use futures_util::{Stream, StreamExt};
use rose_proto::Transport;
use rose_session::TransportError;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::{Instant, timeout, timeout_at};
use uuid::Uuid;

use crate::matching::{advert_hex, identify_device};
use crate::{Advert, DeviceId, Error, Result, Source};

pub(crate) type Notifications = Pin<Box<dyn Stream<Item = ValueNotification> + Send>>;
pub(crate) type Events = Pin<Box<dyn Stream<Item = CentralEvent> + Send>>;

pub(crate) fn bt(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Bluetooth(format!("{what}: {e}"))
}

/// The first adapter. macOS makes its own, to tell a denied permission apart.
#[cfg(not(target_os = "macos"))]
pub(crate) async fn adapter() -> Result<Adapter> {
    use btleplug::api::Manager as _;

    let manager =
        btleplug::platform::Manager::new().await.map_err(|e| bt("bluetooth manager", e))?;
    manager
        .adapters()
        .await
        .map_err(|e| bt("adapters", e))?
        .into_iter()
        .next()
        .ok_or(Error::NoAdapter)
}

// ---------------------------------------------------------------- scan

/// The `DeviceId.control` string of a peripheral.
pub(crate) type ControlOf = fn(&Peripheral, &PeripheralProperties) -> String;

/// Scans for `duration`, then lists every peripheral the adapter reported
/// activity for during the window (`Source::Advertisement`) and every other
/// one it knows that is a ROSE model (`Source::Cache`). Unsorted.
pub(crate) async fn scan(
    adapter: &Adapter,
    duration: Duration,
    control: ControlOf,
) -> Result<Vec<Advert>> {
    let mut events = adapter.events().await.map_err(|e| bt("events", e))?;
    adapter.start_scan(ScanFilter::default()).await.map_err(|e| bt("start_scan", e))?;

    // Devices the adapter reported activity for during the window are "live";
    // everything else in the object list is the system cache.
    let mut live: HashSet<PeripheralId> = HashSet::new();
    let deadline = Instant::now() + duration;
    while let Ok(Some(event)) = timeout_at(deadline, events.next()).await {
        match event {
            CentralEvent::DeviceDiscovered(id)
            | CentralEvent::DeviceUpdated(id)
            | CentralEvent::RssiUpdate { id, .. }
            | CentralEvent::ManufacturerDataAdvertisement { id, .. }
            | CentralEvent::ServiceDataAdvertisement { id, .. }
            | CentralEvent::ServicesAdvertisement { id, .. } => {
                live.insert(id);
            }
            _ => {}
        }
    }
    // BlueZ drops `Device1.RSSI` of every device found when discovery stops,
    // so the object list is read while the scan still runs.
    let found = collect(adapter, &live, control).await;
    let _ = adapter.stop_scan().await;
    found
}

async fn collect(
    adapter: &Adapter,
    live: &HashSet<PeripheralId>,
    control: ControlOf,
) -> Result<Vec<Advert>> {
    let mut out = Vec::new();
    for p in adapter.peripherals().await.map_err(|e| bt("peripherals", e))? {
        let Ok(Some(props)) = p.properties().await else { continue };
        let entries: Vec<(u16, &[u8])> =
            props.manufacturer_data.iter().map(|(id, d)| (*id, d.as_slice())).collect();
        let name = props.local_name.clone().or_else(|| props.advertisement_name.clone());
        let model = identify_device(name.as_deref(), &entries);
        let is_live = live.contains(&p.id());
        if !is_live && model.is_none() {
            continue;
        }
        out.push(Advert {
            device: DeviceId::from_address(control(&p, &props)),
            name,
            // A cached device keeps no RSSI worth showing.
            rssi: if is_live { props.rssi } else { None },
            manufacturer_hex: advert_hex(&entries),
            model,
            source: if is_live { Source::Advertisement } else { Source::Cache },
        });
    }
    Ok(out)
}

/// ROSE models first, then by signal, strongest first.
pub(crate) fn sort(adverts: &mut [Advert]) {
    adverts.sort_by_key(|a| (a.model.is_none(), std::cmp::Reverse(a.rssi.unwrap_or(i16::MIN))));
}

// ------------------------------------------------------------- connect

pub(crate) struct Uuids {
    pub(crate) service: Uuid,
    pub(crate) write: Uuid,
    pub(crate) notify: Uuid,
}

impl Uuids {
    pub(crate) fn parse(t: &Transport) -> Result<Self> {
        let p = |what: &str, s: &str| {
            Uuid::parse_str(s).map_err(|e| Error::Transport(format!("{what} UUID {s:?}: {e}")))
        };
        Ok(Self {
            service: p("service", t.service)?,
            write: p("write", t.write)?,
            notify: p("notify", t.notify)?,
        })
    }
}

/// The control service's `(write, notify)` characteristics, once discovered.
pub(crate) fn control_characteristics(
    p: &Peripheral,
    u: &Uuids,
) -> Option<(Characteristic, Characteristic)> {
    let chars = p.characteristics();
    let pick = |uuid| chars.iter().find(|c| c.uuid == uuid && c.service_uuid == u.service).cloned();
    Some((pick(u.write)?, pick(u.notify)?))
}

fn write_type(c: &Characteristic) -> WriteType {
    if c.properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    }
}

/// Writes `frame` with response when the characteristic allows it.
pub(crate) async fn write(
    p: &Peripheral,
    c: &Characteristic,
    frame: &[u8],
) -> btleplug::Result<()> {
    p.write(c, frame, write_type(c)).await
}

pub(crate) fn is_not_connected(e: &btleplug::Error) -> bool {
    matches!(e, btleplug::Error::NotConnected)
        || e.to_string().to_ascii_lowercase().contains("not connected")
}

pub(crate) fn transport_error(e: &btleplug::Error) -> TransportError {
    if crate::imp::is_link_lost(e) {
        TransportError::Disconnected
    } else {
        TransportError::Write(e.to_string())
    }
}

/// Subscribes and takes the stream right after, so no early report is
/// missed. When rebinding after a first-write `NotConnected`, BlueZ answers
/// `StartNotify` with `In Progress`: the earlier `StartNotify` on the same
/// characteristic is still pending and completes with the new link. That
/// counts as subscribed; btleplug's stream carries its values either way.
pub(crate) async fn subscribe(p: &Peripheral, notify: &Characteristic) -> Result<Notifications> {
    match p.subscribe(notify).await {
        Ok(()) => {}
        Err(e) if e.to_string().contains("In Progress") => {}
        Err(e) => return Err(bt("subscribe", e)),
    }
    p.notifications().await.map_err(|e| bt("notifications", e))
}

// ------------------------------------------- plain connect (not Linux)
// Linux brings the LE link up through BlueZ's `Bearer.LE1` and rebinds on a
// first-write `NotConnected`, so it has a connect and writer of its own.

/// Timeouts of [`connect`]'s steps, and what a timed-out connect reports.
#[cfg(not(target_os = "linux"))]
pub(crate) struct Steps {
    pub(crate) connect: Duration,
    pub(crate) connect_what: &'static str,
    pub(crate) discover: Duration,
    pub(crate) subscribe: Duration,
    pub(crate) write: Duration,
}

/// Connects `p`, subscribes to the control service's notify characteristic,
/// and starts the pump. On failure it disconnects again, which also cancels
/// a connect the OS still has pending.
#[cfg(not(target_os = "linux"))]
pub(crate) async fn connect(
    p: Peripheral,
    control: &str,
    u: &Uuids,
    service_name: &'static str,
    events: Events,
    steps: &Steps,
) -> Result<(rose_session::Link, GattHandle)> {
    let handle = GattHandle::new(p.clone(), control);
    match bind(&p, u, service_name, events, steps).await {
        Ok((link, pump)) => {
            handle.set_pump(pump);
            Ok((link, handle))
        }
        Err(e) => {
            handle.disconnect().await;
            Err(e)
        }
    }
}

#[cfg(not(target_os = "linux"))]
async fn bind(
    p: &Peripheral,
    u: &Uuids,
    service_name: &'static str,
    events: Events,
    steps: &Steps,
) -> Result<(rose_session::Link, AbortHandle)> {
    timeout(steps.connect, p.connect())
        .await
        .map_err(|_| Error::Timeout(steps.connect_what))?
        .map_err(|e| bt("connect", e))?;
    timeout(steps.discover, p.discover_services())
        .await
        .map_err(|_| Error::Timeout("discovering GATT services"))?
        .map_err(|e| bt("discover_services", e))?;
    let Some((write, notify)) = control_characteristics(p, u) else {
        let services = p.services();
        return Err(if services.iter().any(|s| s.uuid == u.service) {
            Error::Bluetooth("control service is missing write or notify characteristic".into())
        } else {
            Error::ServiceNotFound {
                service: service_name,
                found: services.iter().map(|s| s.uuid.to_string()).collect(),
            }
        });
    };
    // [待验证] On Windows btleplug picks the CCCD value from the
    // characteristic's properties and prefers Indicate when it allows both;
    // the WinRT code before it always wrote Notify
    // (docs/research/btleplug-desktop.md §2).
    let stream = timeout(steps.subscribe, subscribe(p, &notify))
        .await
        .map_err(|_| Error::Timeout("subscribing to GATT notifications"))??;
    let (notifications, pump, task) = start_pump(p, notify.uuid, stream, events);
    let writer = Writer { peripheral: p.clone(), write, timeout: steps.write, _pump: pump };
    Ok((rose_session::Link { writer: Box::new(writer), notifications }, task))
}

#[cfg(not(target_os = "linux"))]
struct Writer {
    peripheral: Peripheral,
    write: Characteristic,
    timeout: Duration,
    /// Dropping it ends the pump, and with it the link.
    _pump: Pump,
}

#[cfg(not(target_os = "linux"))]
impl rose_session::FrameWriter for Writer {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> rose_session::WriteFuture<'a> {
        Box::pin(async move {
            timeout(self.timeout, write(&self.peripheral, &self.write, frame))
                .await
                .map_err(|_| TransportError::Write("GATT write timed out".into()))?
                .map_err(|e| transport_error(&e))
        })
    }
}

// ---------------------------------------------------------------- pump

// Only Linux rebinds: elsewhere the writer only holds its `Pump`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) enum PumpCtl {
    /// The writer rebound the device: read from this stream from now on.
    Swap(Notifications),
    /// Rebinding failed: end the link.
    Abandon,
}

/// The writer's side of a running pump; dropping it ends the link.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) struct Pump {
    pub(crate) ctl: mpsc::UnboundedSender<PumpCtl>,
    /// Set while the writer rebinds, so its own disconnect does not end the link.
    pub(crate) rebinding: Arc<AtomicBool>,
}

/// Starts the notification pump for `notify` on `p`: returns the link's
/// notification channel, the writer's [`Pump`], and the pump task.
pub(crate) fn start_pump(
    p: &Peripheral,
    notify: Uuid,
    stream: Notifications,
    events: Events,
) -> (mpsc::Receiver<Vec<u8>>, Pump, AbortHandle) {
    let (tx, rx) = mpsc::channel(64);
    let (ctl_tx, ctl_rx) = mpsc::unbounded_channel();
    let rebinding = Arc::new(AtomicBool::new(false));
    let task = tokio::spawn(pump(p.id(), notify, stream, events, ctl_rx, tx, rebinding.clone()));
    (rx, Pump { ctl: ctl_tx, rebinding }, task.abort_handle())
}

/// Forwards notifications into the link and ends it (dropping `tx`) when the
/// peripheral disconnects. Disconnects the writer causes itself while
/// rebinding are ignored.
async fn pump(
    id: PeripheralId,
    notify: Uuid,
    mut stream: Notifications,
    mut events: Events,
    mut ctl: mpsc::UnboundedReceiver<PumpCtl>,
    tx: mpsc::Sender<Vec<u8>>,
    rebinding: Arc<AtomicBool>,
) {
    loop {
        tokio::select! {
            // Events first: a disconnect queued before a swap is seen before it.
            biased;
            event = events.next() => match event {
                Some(CentralEvent::DeviceDisconnected(d)) if d == id => {
                    if !rebinding.load(Ordering::Acquire) {
                        break;
                    }
                }
                Some(_) => {}
                None => break,
            },
            msg = ctl.recv() => match msg {
                Some(PumpCtl::Swap(s)) => {
                    stream = s;
                    rebinding.store(false, Ordering::Release);
                }
                Some(PumpCtl::Abandon) | None => break,
            },
            n = stream.next() => match n {
                Some(n) if n.uuid == notify => {
                    if tx.send(n.value).await.is_err() {
                        break;
                    }
                }
                Some(_) => {}
                None if rebinding.load(Ordering::Acquire) => {
                    stream = Box::pin(futures_util::stream::pending());
                }
                None => break,
            },
        }
    }
}

// -------------------------------------------------------------- handle

pub(crate) struct GattHandle {
    peripheral: Peripheral,
    address: String,
    pump: std::sync::Mutex<Option<AbortHandle>>,
}

impl GattHandle {
    pub(crate) fn new(peripheral: Peripheral, address: &str) -> Self {
        Self { peripheral, address: address.to_owned(), pump: std::sync::Mutex::new(None) }
    }

    pub(crate) fn set_pump(&self, pump: AbortHandle) {
        *self.pump.lock().unwrap() = Some(pump);
    }

    pub(crate) async fn disconnect(&self) {
        // Stop notifications first: a notify session left open in bluetoothd
        // makes the next connection's `StartNotify` fail with `In Progress`.
        for c in self.peripheral.characteristics() {
            if c.properties.intersects(CharPropFlags::NOTIFY | CharPropFlags::INDICATE) {
                let _ = timeout(Duration::from_secs(3), self.peripheral.unsubscribe(&c)).await;
            }
        }
        crate::imp::link_down(&self.peripheral, &self.address).await;
        if let Some(pump) = self.pump.lock().unwrap().take() {
            pump.abort();
        }
    }
}
