//! macOS backend: btleplug (CoreBluetooth) for BLE GATT through the shared
//! `btle` module, IOBluetooth for Classic SPP / audio links / paired-device
//! mapping, and CoreAudio HAL for output routing.
//!
//! CoreBluetooth does not expose Bluetooth MAC addresses, only per-host
//! peripheral UUIDs (`DeviceId.control`). Scanning maps each peripheral to its
//! paired IOBluetooth Classic address (`DeviceId.audio`) when there is a single
//! unambiguous match by name or model (`docs/architecture.md` 4.3).
//!
//! btleplug runs CoreBluetooth on a serial queue and a thread of its own, and
//! all IOBluetooth operations run on a dedicated `CFRunLoop` thread
//! (`classic`), so both CLI and GUI (`AppKit`) hosts work identically.

#[path = "macos/audio.rs"]
mod audio;
#[path = "macos/ble.rs"]
mod ble;
#[path = "macos/classic.rs"]
mod classic;

use std::sync::Mutex;
use std::time::Duration;

use rose_proto::{ModelSpec, codec_for};
use rose_session::{Link, Mac};
use tokio::sync::broadcast;

use crate::{
    ActiveTransport, Advert, AudioChange, Capabilities, ControlTransport, DeviceId, Error, Result,
};
pub(crate) use ble::{is_link_lost, link_down};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    ble::scan(duration).await
}

pub(crate) async fn connect(
    device: &DeviceId,
    model: &'static ModelSpec,
    preference: ControlTransport,
) -> Result<(Link, Handle, ActiveTransport)> {
    let transport = codec_for(model).transport();
    match preference {
        ControlTransport::Gatt => {
            let (link, handle) = ble::connect(device, &transport).await?;
            Ok((link, Handle::Gatt(handle), ActiveTransport::Gatt))
        }
        ControlTransport::Spp => {
            let uuid = transport.spp_uuid.ok_or_else(|| {
                Error::Transport(format!("{} does not allow SPP", model.display_name))
            })?;
            let mac = classic_mac_for_spp(device)?;
            let (link, handle) = classic::connect_spp(mac, uuid).await?;
            Ok((link, Handle::Spp(handle), ActiveTransport::Spp))
        }
        ControlTransport::Auto => match ble::connect(device, &transport).await {
            Ok((link, handle)) => Ok((link, Handle::Gatt(handle), ActiveTransport::Gatt)),
            Err(gatt_err) => {
                let Some(uuid) = transport.spp_uuid else {
                    return Err(gatt_err);
                };
                let Ok(mac) = classic_mac_for_spp(device) else {
                    return Err(gatt_err);
                };
                match classic::connect_spp(mac, uuid).await {
                    Ok((link, handle)) => Ok((link, Handle::Spp(handle), ActiveTransport::Spp)),
                    Err(spp_err) => Err(Error::Bluetooth(format!(
                        "GATT failed ({gatt_err}); SPP fallback failed ({spp_err})"
                    ))),
                }
            }
        },
    }
}

fn classic_mac_for_spp(device: &DeviceId) -> Result<Mac> {
    if let Some(mac) = device.audio {
        return Ok(mac);
    }
    device.control.parse::<Mac>().map_err(|_| {
        Error::Bluetooth(
            "no paired Classic Bluetooth address matched this device; SPP requires Classic pairing"
                .into(),
        )
    })
}

pub(crate) async fn audio_connected(address: &str) -> Result<bool> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    // CoreAudio lists a Bluetooth audio device only when A2DP or HFP is active,
    // so a pure SPP RFCOMM channel is never mistaken for holding the audio link.
    tokio::task::spawn_blocking(move || audio::has_bluetooth_audio_device(mac))
        .await
        .map_err(|e| Error::Bluetooth(format!("audio check task: {e}")))
}

pub(crate) async fn connect_audio(address: &str) -> Result<()> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    classic::connect_audio(mac).await
}

pub(crate) async fn disconnect_audio(address: &str) -> Result<()> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    classic::disconnect_audio(mac).await
}

pub(crate) async fn pause_playback() -> Result<usize> {
    audio::pause_playback().await
}

pub(crate) async fn route_output(address: &str) -> Result<bool> {
    let mac: Mac = address
        .parse()
        .map_err(|e| Error::Bluetooth(format!("invalid Bluetooth address {address}: {e}")))?;
    audio::route_output(mac).await
}

static AUDIO_CHANGES: Mutex<Option<broadcast::Sender<AudioChange>>> = Mutex::new(None);

pub(crate) fn audio_changes() -> Result<broadcast::Receiver<AudioChange>> {
    let mut guard = AUDIO_CHANGES.lock().unwrap();
    if let Some(tx) = guard.as_ref() {
        return Ok(tx.subscribe());
    }
    let (tx, rx) = broadcast::channel(32);
    audio::watch_audio_devices(tx.clone());
    classic::watch_audio_changes(tx.clone());
    *guard = Some(tx);
    Ok(rx)
}

pub(crate) enum Handle {
    Gatt(crate::btle::GattHandle),
    Spp(classic::SppHandle),
}

impl Handle {
    pub(crate) async fn disconnect(&self) {
        match self {
            Self::Gatt(g) => g.disconnect().await,
            Self::Spp(s) => s.disconnect().await,
        }
    }
}
