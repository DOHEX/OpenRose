//! Windows backend: WinRT Bluetooth LE GATT, WinRT Classic RFCOMM / SPP,
//! WASAPI + `DeviceTopology` / `IKsControl` (`KSPROPSETID_BtAudio`) for
//! Classic audio links, WinRT GSMTC for pausing playback, and `IPolicyConfig`
//! for default output routing.
//!
//! All real-hardware behaviors (especially `KSPROPERTY_ONESHOT_RECONNECT` and
//! `KSPROPERTY_ONESHOT_DISCONNECT` across Windows Bluetooth audio drivers) are
//! tracked as `[待验证]` in `docs/architecture.md` until tested on a Windows
//! host.

#[path = "windows/audio.rs"]
mod audio;
#[path = "windows/gatt.rs"]
mod gatt;
#[path = "windows/media.rs"]
mod media;
#[path = "windows/spp.rs"]
mod spp;

use std::sync::Mutex;
use std::time::Duration;

use rose_proto::{ModelSpec, codec_for};
use rose_session::{Link, Mac};
use tokio::sync::broadcast;
use uuid::Uuid;
use windows_core::GUID;

use crate::{
    ActiveTransport, Advert, AudioChange, Capabilities, ControlTransport, DeviceId, Error, Result,
};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

/// Converts a standard UUID string into a Windows `GUID`.
pub(crate) fn parse_guid(uuid_str: &str) -> Result<GUID> {
    let uuid = Uuid::parse_str(uuid_str)
        .map_err(|e| Error::Transport(format!("invalid UUID {uuid_str}: {e}")))?;
    Ok(GUID::from_u128(uuid.as_u128()))
}

pub(crate) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    gatt::scan(duration).await
}

pub(crate) async fn connect(
    device: &DeviceId,
    model: &'static ModelSpec,
    preference: ControlTransport,
) -> Result<(Link, Handle, ActiveTransport)> {
    let mac = device
        .audio
        .or_else(|| device.control.parse::<Mac>().ok())
        .ok_or_else(|| {
            Error::Bluetooth(format!("invalid Bluetooth address {}", device.control))
        })?;
    let transport = codec_for(model).transport();
    match preference {
        ControlTransport::Gatt => {
            let (link, handle) = gatt::connect(mac, &transport).await?;
            Ok((link, Handle::Gatt(handle), ActiveTransport::Gatt))
        }
        ControlTransport::Spp => {
            let uuid = transport
                .spp_uuid
                .ok_or_else(|| Error::Transport(format!("{} does not allow SPP", model.display_name)))?;
            let (link, handle) = spp::connect(mac, uuid).await?;
            Ok((link, Handle::Spp(handle), ActiveTransport::Spp))
        }
        ControlTransport::Auto => match gatt::connect(mac, &transport).await {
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
    Gatt(gatt::GattHandle),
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
