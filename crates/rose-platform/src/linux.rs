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
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::task::AbortHandle;
use tokio::time::{Instant, sleep, timeout};

use crate::btle::{self, Events, GattHandle, Pump, PumpCtl, Uuids, bt};
use crate::{Advert, AudioChange, Capabilities, DeviceId, Error, Result};
use bearer::{Bearer, Outcome};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

fn address_of(_: &Peripheral, props: &PeripheralProperties) -> String {
    props.address.to_string()
}

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let adapter = btle::adapter().await?;
    let mut out = btle::scan(&adapter, duration, address_of).await?;
    btle::sort(&mut out);
    Ok(out)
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
pub(crate) async fn link_down(p: &Peripheral, address: &str) {
    disconnect_control(bearer::disconnect(Bearer::Le, address), p.disconnect()).await;
}

async fn disconnect_control(
    le: impl Future<Output = Result<Outcome, String>>,
    device: impl Future<Output = btleplug::Result<()>>,
) {
    let limit = Duration::from_secs(10);
    if let Ok(Ok(Outcome::Unsupported)) = timeout(limit, le).await {
        let _ = timeout(limit, device).await;
    }
}

const AUDIO_TIMEOUT: Duration = Duration::from_secs(35);
/// How long the audio link may take to come up after the Classic bearer
/// connected; Android waits as long for A2DP.
const AUDIO_UP_TIMEOUT: Duration = Duration::from_secs(10);
const AUDIO_UP_POLL: Duration = Duration::from_millis(100);

pub(crate) async fn audio_connected(mac: Mac) -> Result<bool> {
    let address = mac.to_string();
    let address = address.as_str();
    match bearer::audio_probe(address).await.map_err(|e| bt("audio state", e))? {
        bearer::AudioProbe::Connected => Ok(true),
        bearer::AudioProbe::Disconnected => Ok(false),
        bearer::AudioProbe::BrEdrOnly => match media::has_bluez_audio_node(address).await {
            Ok(has_audio) => Ok(has_audio),
            Err(_) => Ok(!spp::is_connected(address)),
        },
    }
}

/// Connects the Classic bearer: BlueZ brings up every auto-connectable
/// audio profile (A2DP, HFP). Without `Bearer.BREDR1` falls back to
/// `Device1.Connect`. Done once the audio link is up: `Bearer.BREDR1.Connect`
/// also succeeds when the headphone has lost this host's link key and the
/// link drops at authentication.
pub(crate) async fn connect_audio(mac: Mac) -> Result<()> {
    let address = mac.to_string();
    let address = address.as_str();
    let up = async {
        match bearer::connect(Bearer::BrEdr, address).await? {
            Outcome::Done(()) => Ok(()),
            Outcome::Unsupported => bearer::device_call(address, "Connect").await,
        }
    };
    timeout(AUDIO_TIMEOUT, up)
        .await
        .map_err(|_| Error::Timeout("audio connect (35 s)"))?
        .map_err(|e| bt("audio connect", e))?;
    let deadline = Instant::now() + AUDIO_UP_TIMEOUT;
    while !audio_connected(mac).await? {
        if Instant::now() >= deadline {
            return Err(Error::Timeout("audio link up after connect (10 s)"));
        }
        sleep(AUDIO_UP_POLL).await;
    }
    Ok(())
}

/// Disconnects the Classic bearer, leaving an LE control link up. Without
/// `Bearer.BREDR1` falls back to `Device1.Disconnect`, which drops LE too.
pub(crate) async fn disconnect_audio(mac: Mac) -> Result<()> {
    let address = mac.to_string();
    let address = address.as_str();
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

pub(crate) async fn route_output(mac: Mac) -> Result<bool> {
    media::route_output(&mac.to_string()).await.map_err(|e| Error::Bluetooth(format!("media: {e}")))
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

pub(crate) async fn open_gatt(
    device: &DeviceId,
    model: &'static ModelSpec,
) -> Result<(Link, Handle)> {
    let (link, gatt) = connect_gatt(&device.control, &codec_for(model).transport()).await?;
    Ok((link, Handle::Gatt(gatt)))
}

pub(crate) async fn open_spp(device: &DeviceId, spp_uuid: &'static str) -> Result<(Link, Handle)> {
    let (link, spp_handle) = spp::connect(&device.control, spp_uuid).await?;
    Ok((link, Handle::Spp(spp_handle)))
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

/// How long the first write waits for GATT over a new LE link before the writer rebinds.
const FIRST_WRITE_WAIT: Duration = Duration::from_secs(3);

/// The bound of one GATT write, as on the other platforms; BlueZ's own call waits 30 s.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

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
        timeout(WRITE_TIMEOUT, btle::write(&self.peripheral, &self.write, frame))
            .await
            .unwrap_or(Err(btleplug::Error::TimedOut(WRITE_TIMEOUT)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[tokio::test(start_paused = true)]
    async fn only_a_missing_le_interface_disconnects_the_whole_device() {
        for (outcome, fallback) in [
            (Some(Ok(Outcome::Done(()))), false),
            (Some(Ok(Outcome::Unsupported)), true),
            (Some(Err("BlueZ failure".to_owned())), false),
            (None, false),
        ] {
            let calls = RefCell::new(Vec::new());
            let le = async {
                calls.borrow_mut().push("LE");
                match outcome {
                    Some(result) => result,
                    None => std::future::pending().await,
                }
            };
            let device = async {
                calls.borrow_mut().push("Device");
                Ok(())
            };
            disconnect_control(le, device).await;
            let expected: &[&str] = if fallback { &["LE", "Device"] } else { &["LE"] };
            assert_eq!(calls.into_inner(), expected);
        }
    }
}
