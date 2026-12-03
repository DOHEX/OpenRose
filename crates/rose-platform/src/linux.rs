//! Linux backend: btleplug over BlueZ.
//!
//! Only the LE bearer is connected (BlueZ `Bearer.LE1`, see [`bearer`]):
//! `Device1.Connect` would also bring up the headphone's Classic audio
//! profiles. BlueZ quirks handled (rose_reverse analysis/i5_hardware_validation.md):
//! * GATT objects can appear after Connect returns, so discovery is retried,
//!   and Connect is issued again while the control service is missing;
//! * the first write can fail with `NotConnected` while BlueZ is still
//!   attaching GATT over the new LE link: the writer retries it for up to
//!   3 s, and only then reconnects, rebinds, and retries it once;
//! * notifications are stopped before disconnecting, so the next
//!   `StartNotify` does not hit a stale session (`In Progress`).

#[path = "linux/bearer.rs"]
mod bearer;
#[path = "linux/media.rs"]
mod media;
#[path = "linux/spp.rs"]
mod spp;
use std::collections::HashSet;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use btleplug::api::{
    Central, CentralEvent, CharPropFlags, Characteristic, Manager as _, Peripheral as _,
    PeripheralProperties, ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures_util::{Stream, StreamExt};
use rose_proto::{ModelSpec, Transport, codec_for};
use rose_session::{FrameWriter, Link, TransportError, WriteFuture};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep, timeout, timeout_at};
use uuid::Uuid;

use bearer::{Bearer, Outcome};
use crate::matching::{advert_hex, identify_device};
use crate::{
    ActiveTransport, Advert, AudioChange, Capabilities, ControlTransport, DeviceId, Error, Result,
    Source,
};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };
type Notifications = Pin<Box<dyn Stream<Item = ValueNotification> + Send>>;
type Events = Pin<Box<dyn Stream<Item = CentralEvent> + Send>>;

fn bt(what: &str, e: impl std::fmt::Display) -> Error {
    Error::Bluetooth(format!("{what}: {e}"))
}

async fn adapter() -> Result<Adapter> {
    let manager = Manager::new().await.map_err(|e| bt("bluetooth manager", e))?;
    manager
        .adapters()
        .await
        .map_err(|e| bt("adapters", e))?
        .into_iter()
        .next()
        .ok_or(Error::NoAdapter)
}

fn address_of(props: &PeripheralProperties) -> String {
    props.address.to_string()
}

// ---------------------------------------------------------------- scan

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let adapter = adapter().await?;
    let mut events = adapter.events().await.map_err(|e| bt("events", e))?;
    adapter.start_scan(ScanFilter::default()).await.map_err(|e| bt("start_scan", e))?;

    // Devices BlueZ reported activity for during the window are "live";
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
    let found = collect(&adapter, &live).await;
    let _ = adapter.stop_scan().await;
    let mut out = found?;
    out.sort_by_key(|a| (a.model.is_none(), std::cmp::Reverse(a.rssi.unwrap_or(i16::MIN))));
    Ok(out)
}

async fn collect(adapter: &Adapter, live: &HashSet<PeripheralId>) -> Result<Vec<Advert>> {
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
            device: DeviceId::from_address(address_of(&props)),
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

// ------------------------------------------------------------- connect

struct Uuids {
    service: Uuid,
    write: Uuid,
    notify: Uuid,
}

impl Uuids {
    fn parse(t: &Transport) -> Result<Self> {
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

fn control_characteristics(
    p: &Peripheral,
    u: &Uuids,
) -> Option<(Characteristic, Characteristic)> {
    let chars = p.characteristics();
    let pick = |uuid| chars.iter().find(|c| c.uuid == uuid && c.service_uuid == u.service).cloned();
    Some((pick(u.write)?, pick(u.notify)?))
}

/// Brings up the LE link only (see [`bearer`]); BlueZ without `Bearer.LE1`
/// falls back to `Device1.Connect`, which also connects Classic profiles.
async fn link_up(p: &Peripheral, address: &str) -> Result<()> {
    match timeout(Duration::from_secs(35), bearer::connect(Bearer::Le, address)).await {
        Err(_) => Err(Error::Timeout("LE connect (35 s)")),
        Ok(Ok(Outcome::Done(()))) => Ok(()),
        Ok(Ok(Outcome::Unsupported)) => timeout(Duration::from_secs(30), p.connect())
            .await
            .map_err(|_| Error::Timeout("connect (30 s)"))?
            .map_err(|e| bt("connect", e)),
        Ok(Err(e)) => Err(bt("connect", e)),
    }
}

/// Takes the LE link down, leaving a Classic audio link of this host alone.
async fn link_down(p: &Peripheral, address: &str) {
    match timeout(Duration::from_secs(10), bearer::disconnect(Bearer::Le, address)).await {
        Ok(Ok(Outcome::Done(()))) => {}
        // No LE bearer API (or it failed): the whole device goes down.
        _ => {
            let _ = timeout(Duration::from_secs(10), p.disconnect()).await;
        }
    }
}

// ---------------------------------------------------------------- audio link

const AUDIO_TIMEOUT: Duration = Duration::from_secs(35);

pub(crate) async fn audio_connected(address: &str) -> Result<bool> {
    match bearer::audio_probe(address).await.map_err(|e| bt("audio state", e))? {
        bearer::AudioProbe::Connected => Ok(true),
        bearer::AudioProbe::Disconnected => Ok(false),
        bearer::AudioProbe::BrEdrOnly => match media::has_bluez_audio_node(address).await {
            Ok(has_audio) => Ok(has_audio),
            // Non-PipeWire hosts fall back to checking whether this BR/EDR link is only our SPP.
            Err(_) => Ok(!spp::is_connected(address)),
        },
    }
}

/// Connects the Classic bearer: BlueZ brings up every auto-connectable
/// audio profile (A2DP, HFP). Without `Bearer.BREDR1` falls back to
/// `Device1.Connect`.
pub(crate) async fn connect_audio(address: &str) -> Result<()> {
    let up = async {
        match bearer::connect(Bearer::BrEdr, address).await? {
            Outcome::Done(()) => Ok(()),
            Outcome::Unsupported => bearer::device_call(address, "Connect").await,
        }
    };
    timeout(AUDIO_TIMEOUT, up)
        .await
        .map_err(|_| Error::Timeout("audio connect (35 s)"))?
        .map_err(|e| bt("audio connect", e))
}

/// Disconnects the Classic bearer, leaving an LE control link up. Without
/// `Bearer.BREDR1` falls back to `Device1.Disconnect`, which drops LE too.
pub(crate) async fn disconnect_audio(address: &str) -> Result<()> {
    let down = async {
        match bearer::disconnect(Bearer::BrEdr, address).await? {
            Outcome::Done(()) => Ok(()),
            Outcome::Unsupported => bearer::device_call(address, "Disconnect").await,
        }
    };
    timeout(AUDIO_TIMEOUT, down)
        .await
        .map_err(|_| Error::Timeout("audio disconnect (35 s)"))?
        .map_err(|e| bt("audio disconnect", e))
}

pub(crate) async fn pause_playback() -> Result<usize> {
    media::pause_playback().await.map_err(|e| Error::Bluetooth(format!("media: {e}")))
}

pub(crate) async fn route_output(address: &str) -> Result<bool> {
    media::route_output(address).await.map_err(|e| Error::Bluetooth(format!("media: {e}")))
}

/// One BlueZ watch for the process, started on first use; it stops once
/// every receiver is gone and starts again on the next call.
static AUDIO_CHANGES: std::sync::Mutex<Option<tokio::sync::broadcast::Sender<AudioChange>>> =
    std::sync::Mutex::new(None);

pub(crate) fn audio_changes() -> Result<tokio::sync::broadcast::Receiver<AudioChange>> {
    let mut slot = AUDIO_CHANGES.lock().unwrap();
    if let Some(tx) = slot.as_ref().filter(|tx| tx.receiver_count() > 0) {
        return Ok(tx.subscribe());
    }
    let (tx, rx) = tokio::sync::broadcast::channel(16);
    let sender = tx.clone();
    bearer::watch_classic(move |address| match address.parse() {
        Ok(mac) => sender.send(AudioChange { mac }).is_ok(),
        Err(_) => true,
    })
    .map_err(|e| bt("audio changes", e))?;
    *slot = Some(tx);
    Ok(rx)
}

/// Connects (again, while the control service is missing) and returns `(write, notify)`.
async fn connect_and_bind(
    p: &Peripheral,
    address: &str,
    u: &Uuids,
    service_name: &'static str,
) -> Result<(Characteristic, Characteristic)> {
    for _ in 0..4 {
        link_up(p, address).await?;
        // GATT objects can be published after Connect returns.
        for _ in 0..20 {
            p.discover_services().await.map_err(|e| bt("discover_services", e))?;
            if let Some(pair) = control_characteristics(p, u) {
                return Ok(pair);
            }
            sleep(Duration::from_millis(100)).await;
        }
    }
    let found = p.services().iter().map(|s| s.uuid.to_string()).collect();
    Err(Error::ServiceNotFound { service: service_name, found })
}

fn write_type(c: &Characteristic) -> WriteType {
    if c.properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    }
}

/// Finds the peripheral by address; scans up to 10 s when the adapter does
/// not know it yet.
async fn find_peripheral(adapter: &Adapter, address: &str) -> Result<Peripheral> {
    let lookup = || async {
        for p in adapter.peripherals().await.map_err(|e| bt("peripherals", e))? {
            if let Ok(Some(props)) = p.properties().await
                && address_of(&props).eq_ignore_ascii_case(address)
            {
                return Ok::<_, Error>(Some(p));
            }
        }
        Ok(None)
    };
    if let Some(p) = lookup().await? {
        return Ok(p);
    }
    adapter.start_scan(ScanFilter::default()).await.map_err(|e| bt("start_scan", e))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let found = loop {
        if let Some(p) = lookup().await? {
            break Some(p);
        }
        if Instant::now() >= deadline {
            break None;
        }
        sleep(Duration::from_millis(300)).await;
    };
    let _ = adapter.stop_scan().await;
    found.ok_or_else(|| Error::DeviceNotFound(address.to_owned()))
}

pub(crate) async fn connect(
    device: &DeviceId,
    model: &'static ModelSpec,
    preference: ControlTransport,
) -> Result<(Link, Handle, ActiveTransport)> {
    let address = device.control.as_str();
    let transport = codec_for(model).transport();
    match preference {
        ControlTransport::Gatt => {
            let (link, gatt) = connect_gatt(address, &transport).await?;
            Ok((link, Handle::Gatt(gatt), ActiveTransport::Gatt))
        }
        ControlTransport::Spp => {
            let uuid = transport
                .spp_uuid
                .ok_or_else(|| Error::Transport(format!("{} does not allow SPP", model.display_name)))?;
            let (link, spp_handle) = spp::connect(address, uuid).await?;
            Ok((link, Handle::Spp(spp_handle), ActiveTransport::Spp))
        }
        ControlTransport::Auto => match connect_gatt(address, &transport).await {
            Ok((link, gatt)) => Ok((link, Handle::Gatt(gatt), ActiveTransport::Gatt)),
            Err(gatt_err) => {
                let Some(uuid) = transport.spp_uuid else {
                    return Err(gatt_err);
                };
                match spp::connect(address, uuid).await {
                    Ok((link, spp_handle)) => {
                        Ok((link, Handle::Spp(spp_handle), ActiveTransport::Spp))
                    }
                    Err(spp_err) => Err(Error::Bluetooth(format!(
                        "GATT failed ({gatt_err}); SPP fallback failed ({spp_err})"
                    ))),
                }
            }
        },
    }
}

async fn connect_gatt(address: &str, transport: &Transport) -> Result<(Link, GattHandle)> {
    let uuids = Uuids::parse(transport)?;
    let adapter = adapter().await?;
    let events = adapter.events().await.map_err(|e| bt("events", e))?;
    let peripheral = find_peripheral(&adapter, address).await?;

    let handle = GattHandle {
        peripheral: peripheral.clone(),
        address: address.to_owned(),
        pump: std::sync::Mutex::new(None),
    };
    match bind(&peripheral, address, &uuids, transport, events).await {
        Ok((link, pump)) => {
            *handle.pump.lock().unwrap() = Some(pump);
            Ok((link, handle))
        }
        Err(e) => {
            handle.disconnect().await;
            Err(e)
        }
    }
}

/// Connects, subscribes, and starts the notification pump.
async fn bind(
    peripheral: &Peripheral,
    address: &str,
    uuids: &Uuids,
    transport: &Transport,
    events: Events,
) -> Result<(Link, AbortHandle)> {
    let (write, notify) = connect_and_bind(peripheral, address, uuids, transport.service).await?;
    let stream = subscribe(peripheral, &notify).await?;

    let (tx, rx) = mpsc::channel(64);
    let (ctl_tx, ctl_rx) = mpsc::unbounded_channel();
    let rebinding = Arc::new(AtomicBool::new(false));
    let pump = tokio::spawn(pump(
        peripheral.id(),
        notify.uuid,
        stream,
        events,
        ctl_rx,
        tx,
        rebinding.clone(),
    ));
    let writer = Writer {
        peripheral: peripheral.clone(),
        address: address.to_owned(),
        service_name: transport.service,
        uuids: Uuids { service: uuids.service, write: uuids.write, notify: uuids.notify },
        write,
        first_write: true,
        rebinding,
        pump: ctl_tx,
    };
    Ok((Link { writer: Box::new(writer), notifications: rx }, pump.abort_handle()))
}

/// Subscribes and takes the stream right after, so no early report is
/// missed. When rebinding after a first-write `NotConnected`, BlueZ answers
/// `StartNotify` with `In Progress`: the earlier `StartNotify` on the same
/// characteristic is still pending and completes with the new link. That
/// counts as subscribed; btleplug's stream carries its values either way.
async fn subscribe(p: &Peripheral, notify: &Characteristic) -> Result<Notifications> {
    match p.subscribe(notify).await {
        Ok(()) => {}
        Err(e) if e.to_string().contains("In Progress") => {}
        Err(e) => return Err(bt("subscribe", e)),
    }
    p.notifications().await.map_err(|e| bt("notifications", e))
}

// ---------------------------------------------------------------- pump

enum PumpCtl {
    /// The writer rebound the device: read from this stream from now on.
    Swap(Notifications),
    /// Rebinding failed: end the link.
    Abandon,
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

// -------------------------------------------------------------- writer

/// How long the first write waits for GATT over a new LE link before the writer rebinds.
const FIRST_WRITE_WAIT: Duration = Duration::from_secs(3);

struct Writer {
    peripheral: Peripheral,
    address: String,
    service_name: &'static str,
    uuids: Uuids,
    write: Characteristic,
    first_write: bool,
    rebinding: Arc<AtomicBool>,
    pump: mpsc::UnboundedSender<PumpCtl>,
}

fn is_not_connected(e: &btleplug::Error) -> bool {
    matches!(e, btleplug::Error::NotConnected)
        || e.to_string().to_ascii_lowercase().contains("not connected")
}

fn transport_error(e: &btleplug::Error) -> TransportError {
    if is_not_connected(e) {
        TransportError::Disconnected
    } else {
        TransportError::Write(e.to_string())
    }
}

impl Writer {
    async fn raw_write(&self, frame: &[u8]) -> btleplug::Result<()> {
        self.peripheral.write(&self.write, frame, write_type(&self.write)).await
    }

    /// Reconnect, rebind and resubscribe after a first-write `NotConnected`.
    async fn rebind(&mut self) -> std::result::Result<(), TransportError> {
        self.rebinding.store(true, Ordering::Release);
        let rebound = async {
            link_down(&self.peripheral, &self.address).await;
            sleep(Duration::from_millis(500)).await;
            let (write, notify) = connect_and_bind(
                &self.peripheral,
                &self.address,
                &self.uuids,
                self.service_name,
            )
            .await?;
            let stream = subscribe(&self.peripheral, &notify).await?;
            Ok::<_, Error>((write, stream))
        }
        .await;
        match rebound {
            Ok((write, stream)) => {
                self.write = write;
                // The pump clears `rebinding` when it takes the stream.
                if self.pump.send(PumpCtl::Swap(stream)).is_err() {
                    return Err(TransportError::Disconnected);
                }
                Ok(())
            }
            Err(e) => {
                let _ = self.pump.send(PumpCtl::Abandon);
                self.rebinding.store(false, Ordering::Release);
                Err(TransportError::Write(format!("rebind failed: {e}")))
            }
        }
    }

    async fn write_frame(&mut self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        let first = std::mem::replace(&mut self.first_write, false);
        match self.raw_write(frame).await {
            Ok(()) => Ok(()),
            Err(e) if first && is_not_connected(&e) => {
                // `Device1.ServicesResolved` covers every bearer: while this host holds the
                // Classic audio link it is already true when the LE link comes up, before BlueZ
                // has attached GATT over LE (2026-12-03, i5). Taking the link down to rebind
                // costs some 16 s; waiting briefly avoids it.
                let deadline = Instant::now() + FIRST_WRITE_WAIT;
                while Instant::now() < deadline {
                    sleep(Duration::from_millis(200)).await;
                    match self.raw_write(frame).await {
                        Ok(()) => return Ok(()),
                        Err(e) if is_not_connected(&e) => {}
                        Err(e) => return Err(transport_error(&e)),
                    }
                }
                self.rebind().await?;
                self.raw_write(frame).await.map_err(|e| transport_error(&e))
            }
            Err(e) => Err(transport_error(&e)),
        }
    }
}

impl FrameWriter for Writer {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(self.write_frame(frame))
    }
}

// -------------------------------------------------------------- handle

pub(crate) enum Handle {
    Gatt(GattHandle),
    Spp(spp::SppHandle),
}

impl Handle {
    pub(crate) async fn disconnect(&self) {
        match self {
            Self::Gatt(h) => h.disconnect().await,
            Self::Spp(h) => h.disconnect().await,
        }
    }
}

pub(crate) struct GattHandle {
    peripheral: Peripheral,
    address: String,
    pump: std::sync::Mutex<Option<AbortHandle>>,
}

impl GattHandle {
    async fn disconnect(&self) {
        // Stop notifications first: a notify session left open in bluetoothd
        // makes the next connection's `StartNotify` fail with `In Progress`.
        for c in self.peripheral.characteristics() {
            if c.properties.intersects(CharPropFlags::NOTIFY | CharPropFlags::INDICATE) {
                let _ = timeout(Duration::from_secs(3), self.peripheral.unsubscribe(&c)).await;
            }
        }
        link_down(&self.peripheral, &self.address).await;
        if let Some(pump) = self.pump.lock().unwrap().take() {
            pump.abort();
        }
    }
}
