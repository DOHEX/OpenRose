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

use crate::{Advert, AudioChange, Capabilities, DeviceId, Error, Result};
pub(crate) use ble::{is_link_lost, link_down};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    ble::scan(duration).await
}

pub(crate) async fn open_gatt(
    device: &DeviceId,
    model: &'static ModelSpec,
) -> Result<(Link, Handle)> {
    let (link, handle) = ble::connect(device, &codec_for(model).transport()).await?;
    Ok((link, Handle::Gatt(handle)))
}

pub(crate) async fn open_spp(device: &DeviceId, spp_uuid: &'static str) -> Result<(Link, Handle)> {
    let (link, handle) = classic::connect_spp(classic_mac_for_spp(device)?, spp_uuid).await?;
    Ok((link, Handle::Spp(handle)))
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

pub(crate) async fn audio_connected(mac: Mac) -> Result<bool> {
    tokio::task::spawn_blocking(move || audio::has_bluetooth_audio_device(mac))
        .await
        .map_err(|e| Error::Bluetooth(format!("audio check task: {e}")))
}

pub(crate) async fn connect_audio(mac: Mac) -> Result<()> {
    classic::connect_audio(mac).await
}

pub(crate) async fn disconnect_audio(mac: Mac) -> Result<()> {
    classic::disconnect_audio(mac).await
}

pub(crate) async fn pause_playback() -> Result<usize> {
    audio::pause_playback().await
}

pub(crate) async fn route_output(mac: Mac) -> Result<bool> {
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
