//! Windows backend: btleplug over WinRT for Bluetooth LE GATT (through the
//! shared `btle` module), WinRT device enumeration for paired devices, WinRT
//! Classic RFCOMM / SPP, WASAPI + `DeviceTopology` / `IKsControl`
//! (`KSPROPSETID_BtAudio`) for Classic audio links, WinRT GSMTC for pausing
//! playback, and `IPolicyConfig` for default output routing.
//!
//! All real-hardware behaviors (especially `KSPROPERTY_ONESHOT_RECONNECT` and
//! `KSPROPERTY_ONESHOT_DISCONNECT` across Windows Bluetooth audio drivers) are
//! tracked as `[待验证]` in `docs/architecture.md` until tested on a Windows
//! host.

#[path = "windows/audio.rs"]
mod audio;
#[path = "windows/media.rs"]
mod media;
#[path = "windows/paired.rs"]
mod paired;
#[path = "windows/spp.rs"]
mod spp;

use std::sync::Mutex;
use std::time::Duration;

use btleplug::api::{BDAddr, Central, Characteristic, Peripheral as _, PeripheralProperties};
use btleplug::platform::{Adapter, Peripheral};
use rose_proto::{ModelSpec, Transport, codec_for};
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::{OnceCell, broadcast};
use tokio::task::AbortHandle;
use tokio::time::timeout;
use uuid::Uuid;
use windows_core::GUID;

use crate::btle::{self, Events, GattHandle, Pump, Uuids, bt};
use crate::matching::{advert_hex, identify_device, identify_name};
use crate::{
    ActiveTransport, Advert, AudioChange, Capabilities, ControlTransport, DeviceId, Error, Result,
    Source,
};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Converts a standard UUID string into a Windows `GUID`.
pub(crate) fn parse_guid(uuid_str: &str) -> Result<GUID> {
    let uuid = Uuid::parse_str(uuid_str)
        .map_err(|e| Error::Transport(format!("invalid UUID {uuid_str}: {e}")))?;
    Ok(GUID::from_u128(uuid.as_u128()))
}

/// The process's adapter, made on first use.
async fn adapter() -> Result<Adapter> {
    static ADAPTER: OnceCell<Adapter> = OnceCell::const_new();
    ADAPTER.get_or_try_init(btle::adapter).await.cloned()
}

/// `PeripheralId` is the MAC, formatted like [`Mac`] (uppercase, colons).
fn control_of(p: &Peripheral, _: &PeripheralProperties) -> String {
    p.id().to_string()
}

// ---------------------------------------------------------------- scan

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    let adapter = adapter().await?;
    let mut adverts = btle::scan(&adapter, duration, control_of).await?;
    // Only this scan's advertisements: the adapter also keeps devices from
    // earlier scans and connects, which the paired list covers.
    adverts.retain(|a| a.source == Source::Advertisement);
    for (mac, name) in paired::devices().await {
        let address = mac.to_string();
        match adverts.iter_mut().find(|a| a.device.control == address) {
            Some(a) => {
                if a.name.is_none() && name.is_some() {
                    a.model = a.model.or_else(|| name.as_deref().and_then(identify_name));
                    a.name = name;
                }
            }
            None => adverts.push(Advert {
                device: DeviceId::from_address(address),
                model: identify_device(name.as_deref(), &[]),
                name,
                rssi: None,
                manufacturer_hex: advert_hex(&[]),
                source: Source::Cache,
            }),
        }
    }
    btle::sort(&mut adverts);
    Ok(adverts)
}

// ---------------------------------------------------------------- connect

pub(crate) async fn connect(
    device: &DeviceId,
    model: &'static ModelSpec,
    preference: ControlTransport,
) -> Result<(Link, Handle, ActiveTransport)> {
    let mac = device
        .audio
        .or_else(|| device.control.parse::<Mac>().ok())
        .ok_or_else(|| Error::Bluetooth(format!("invalid Bluetooth address {}", device.control)))?;
    let transport = codec_for(model).transport();
    match preference {
        ControlTransport::Gatt => {
            let (link, handle) = connect_gatt(mac, &transport).await?;
            Ok((link, Handle::Gatt(handle), ActiveTransport::Gatt))
        }
        ControlTransport::Spp => {
            let uuid = transport.spp_uuid.ok_or_else(|| {
                Error::Transport(format!("{} does not allow SPP", model.display_name))
            })?;
            let (link, handle) = spp::connect(mac, uuid).await?;
            Ok((link, Handle::Spp(handle), ActiveTransport::Spp))
        }
        ControlTransport::Auto => match connect_gatt(mac, &transport).await {
            Ok((link, handle)) => Ok((link, Handle::Gatt(handle), ActiveTransport::Gatt)),
            Err(gatt_err) => {
                let Some(uuid) = transport.spp_uuid else {
                    return Err(gatt_err);
                };
                match spp::connect(mac, uuid).await {
                    Ok((link, handle)) => Ok((link, Handle::Spp(handle), ActiveTransport::Spp)),
                    Err(spp_err) => Err(Error::Bluetooth(format!(
                        "GATT failed ({gatt_err}); SPP fallback failed ({spp_err})"
                    ))),
                }
            }
        },
    }
}

pub(crate) async fn audio_connected(address: &str) -> Result<bool> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    audio::audio_connected(mac).await
}

pub(crate) async fn connect_audio(address: &str) -> Result<()> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    audio::connect_audio(mac).await
}

pub(crate) async fn disconnect_audio(address: &str) -> Result<()> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    audio::disconnect_audio(mac).await
}

pub(crate) async fn pause_playback() -> Result<usize> {
    media::pause_playback().await
}

pub(crate) async fn route_output(address: &str) -> Result<bool> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    media::route_output(mac).await
}

static AUDIO_CHANGES: Mutex<Option<broadcast::Sender<AudioChange>>> = Mutex::new(None);

pub(crate) fn audio_changes() -> Result<broadcast::Receiver<AudioChange>> {
    let mut guard = AUDIO_CHANGES.lock().unwrap();
    if let Some(tx) = guard.as_ref() {
        return Ok(tx.subscribe());
    }
    let (tx, rx) = broadcast::channel(32);
    audio::watch_audio_changes(tx.clone())?;
    *guard = Some(tx);
    Ok(rx)
}

pub(crate) enum Handle {
    Gatt(GattHandle),
    Spp(spp::SppHandle),
}

impl Handle {
    pub(crate) async fn disconnect(&self) {
        match self {
            Self::Gatt(g) => g.disconnect().await,
            Self::Spp(s) => s.disconnect().await,
        }
    }
}

async fn connect_gatt(mac: Mac, transport: &Transport) -> Result<(Link, GattHandle)> {
    let uuids = Uuids::parse(transport)?;
    let adapter = adapter().await?;
    let events = adapter.events().await.map_err(|e| bt("events", e))?;
    // Reaches a paired device that is not advertising, too.
    let peripheral = adapter
        .add_peripheral(&BDAddr::from(mac.0).into())
        .await
        .map_err(|e| bt("add_peripheral", e))?;

    let handle = GattHandle::new(peripheral.clone(), &mac.to_string());
    match bind(&peripheral, &uuids, transport, events).await {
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
    p: &Peripheral,
    u: &Uuids,
    transport: &Transport,
    events: Events,
) -> Result<(Link, AbortHandle)> {
    timeout(CONNECT_TIMEOUT, p.connect())
        .await
        .map_err(|_| Error::Timeout("opening BLE device"))?
        .map_err(|e| bt("connect", e))?;
    timeout(CONNECT_TIMEOUT, p.discover_services())
        .await
        .map_err(|_| Error::Timeout("discovering GATT services"))?
        .map_err(|e| bt("discover_services", e))?;
    let Some((write, notify)) = btle::control_characteristics(p, u) else {
        let services = p.services();
        return Err(if services.iter().any(|s| s.uuid == u.service) {
            Error::Bluetooth("control service is missing write or notify characteristic".into())
        } else {
            Error::ServiceNotFound {
                service: transport.service,
                found: services.iter().map(|s| s.uuid.to_string()).collect(),
            }
        });
    };
    // [待验证] btleplug picks the CCCD value from the characteristic's
    // properties and prefers Indicate when it allows both; the WinRT code
    // before it always wrote Notify (docs/research/btleplug-desktop.md §2).
    let stream = timeout(CONNECT_TIMEOUT, btle::subscribe(p, &notify))
        .await
        .map_err(|_| Error::Timeout("subscribing to GATT notifications"))??;
    let (notifications, pump, task) = btle::start_pump(p, notify.uuid, stream, events);
    let writer = Writer { peripheral: p.clone(), write, _pump: pump };
    Ok((Link { writer: Box::new(writer), notifications }, task))
}

/// Takes the LE link down.
pub(crate) async fn link_down(p: &Peripheral, _address: &str) {
    let _ = timeout(Duration::from_secs(10), p.disconnect()).await;
}

/// What btleplug reports for a write that ends in WinRT's
/// `GattCommunicationStatus::Unreachable` (windows 0.62 formats the status
/// as its raw value).
const WRITE_UNREACHABLE: &str = "Windows UWP threw error on write: GattCommunicationStatus(1)";

/// A write error that means the link is gone.
pub(crate) fn is_link_lost(e: &btleplug::Error) -> bool {
    btle::is_not_connected(e)
        || matches!(e, btleplug::Error::Other(_)) && e.to_string() == WRITE_UNREACHABLE
}

struct Writer {
    peripheral: Peripheral,
    write: Characteristic,
    /// Dropping it ends the pump, and with it the link.
    _pump: Pump,
}

impl FrameWriter for Writer {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(async move {
            timeout(WRITE_TIMEOUT, btle::write(&self.peripheral, &self.write, frame))
                .await
                .map_err(|_| TransportError::Write("GATT write timed out".into()))?
                .map_err(|e| btle::transport_error(&e))
        })
    }
}
