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
#[path = "linux/bus.rs"]
mod bus;
#[path = "linux/media.rs"]
mod media;
#[path = "linux/spp.rs"]
mod spp;
use std::sync::atomic::Ordering;
use std::time::Duration;

use btleplug::api::{Central, Characteristic, Peripheral as _, PeripheralProperties, ScanFilter};
use btleplug::platform::{Adapter, Peripheral};
use rose_proto::{ModelSpec, Transport, codec_for};
use rose_session::{FrameWriter, Link, TransportError, WriteFuture};
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep, timeout};

use crate::btle::{self, Events, GattHandle, Pump, PumpCtl, Uuids, bt};
use crate::{
    ActiveTransport, Advert, AudioChange, Capabilities, ControlTransport, DeviceId, Error, Result,
};
use bearer::{Bearer, Outcome};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

fn address_of(_: &Peripheral, props: &PeripheralProperties) -> String {
    props.address.to_string()
}

// ---------------------------------------------------------------- scan

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let adapter = btle::adapter().await?;
    let mut out = btle::scan(&adapter, duration, address_of).await?;
    btle::sort(&mut out);
    Ok(out)
}

// ------------------------------------------------------------- connect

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
pub(crate) async fn link_down(p: &Peripheral, address: &str) {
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
            if let Some(pair) = btle::control_characteristics(p, u) {
                return Ok(pair);
            }
            sleep(Duration::from_millis(100)).await;
        }
    }
    let found = p.services().iter().map(|s| s.uuid.to_string()).collect();
    Err(Error::ServiceNotFound { service: service_name, found })
}

/// Finds the peripheral by address; scans up to 10 s when the adapter does
/// not know it yet.
async fn find_peripheral(adapter: &Adapter, address: &str) -> Result<Peripheral> {
    let lookup = || async {
        for p in adapter.peripherals().await.map_err(|e| bt("peripherals", e))? {
            if let Ok(Some(props)) = p.properties().await
                && address_of(&p, &props).eq_ignore_ascii_case(address)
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
            let uuid = transport.spp_uuid.ok_or_else(|| {
                Error::Transport(format!("{} does not allow SPP", model.display_name))
            })?;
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
    let adapter = btle::adapter().await?;
    let events = adapter.events().await.map_err(|e| bt("events", e))?;
    let peripheral = find_peripheral(&adapter, address).await?;

    let handle = GattHandle::new(peripheral.clone(), address);
    match bind(&peripheral, address, &uuids, transport, events).await {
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

/// Connects, subscribes, and starts the notification pump.
async fn bind(
    peripheral: &Peripheral,
    address: &str,
    uuids: &Uuids,
    transport: &Transport,
    events: Events,
) -> Result<(Link, AbortHandle)> {
    let (write, notify) = connect_and_bind(peripheral, address, uuids, transport.service).await?;
    let stream = btle::subscribe(peripheral, &notify).await?;
    let (notifications, pump, task) = btle::start_pump(peripheral, notify.uuid, stream, events);
    let writer = Writer {
        peripheral: peripheral.clone(),
        address: address.to_owned(),
        service_name: transport.service,
        uuids: Uuids { service: uuids.service, write: uuids.write, notify: uuids.notify },
        write,
        first_write: true,
        pump,
    };
    Ok((Link { writer: Box::new(writer), notifications }, task))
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
    pump: Pump,
}

/// A write error that means the LE link is gone.
pub(crate) fn is_link_lost(e: &btleplug::Error) -> bool {
    btle::is_not_connected(e)
}

impl Writer {
    async fn raw_write(&self, frame: &[u8]) -> btleplug::Result<()> {
        btle::write(&self.peripheral, &self.write, frame).await
    }

    /// Reconnect, rebind and resubscribe after a first-write `NotConnected`.
    async fn rebind(&mut self) -> std::result::Result<(), TransportError> {
        self.pump.rebinding.store(true, Ordering::Release);
        let rebound = async {
            link_down(&self.peripheral, &self.address).await;
            sleep(Duration::from_millis(500)).await;
            let (write, notify) =
                connect_and_bind(&self.peripheral, &self.address, &self.uuids, self.service_name)
                    .await?;
            let stream = btle::subscribe(&self.peripheral, &notify).await?;
            Ok::<_, Error>((write, stream))
        }
        .await;
        match rebound {
            Ok((write, stream)) => {
                self.write = write;
                // The pump clears `rebinding` when it takes the stream.
                if self.pump.ctl.send(PumpCtl::Swap(stream)).is_err() {
                    return Err(TransportError::Disconnected);
                }
                Ok(())
            }
            Err(e) => {
                let _ = self.pump.ctl.send(PumpCtl::Abandon);
                self.pump.rebinding.store(false, Ordering::Release);
                Err(TransportError::Write(format!("rebind failed: {e}")))
            }
        }
    }

    async fn write_frame(&mut self, frame: &[u8]) -> std::result::Result<(), TransportError> {
        let first = std::mem::replace(&mut self.first_write, false);
        match self.raw_write(frame).await {
            Ok(()) => Ok(()),
            Err(e) if first && btle::is_not_connected(&e) => {
                // `Device1.ServicesResolved` covers every bearer: while this host holds the
                // Classic audio link it is already true when the LE link comes up, before BlueZ
                // has attached GATT over LE (2026-12-03, i5). Taking the link down to rebind
                // costs some 16 s; waiting briefly avoids it.
                let deadline = Instant::now() + FIRST_WRITE_WAIT;
                while Instant::now() < deadline {
                    sleep(Duration::from_millis(200)).await;
                    match self.raw_write(frame).await {
                        Ok(()) => return Ok(()),
                        Err(e) if btle::is_not_connected(&e) => {}
                        Err(e) => return Err(btle::transport_error(&e)),
                    }
                }
                self.rebind().await?;
                self.raw_write(frame).await.map_err(|e| btle::transport_error(&e))
            }
            Err(e) => Err(btle::transport_error(&e)),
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
