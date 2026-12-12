//! Backend for platforms without Bluetooth support yet: it can do nothing.

use std::time::Duration;

use rose_proto::ModelSpec;
use rose_session::{Link, Mac};
use tokio::sync::broadcast;

use crate::{Advert, AudioChange, Capabilities, DeviceId, Error, Result};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: false, spp: false, audio_link: false, audio_changes: false };

pub(crate) struct Handle;

impl Handle {
    pub(crate) async fn disconnect(&self) {}
}

pub(crate) async fn scan(_duration: Duration) -> Result<Vec<Advert>> {
    Err(Error::Unsupported)
}

pub(crate) async fn open_gatt(
    _device: &DeviceId,
    _model: &'static ModelSpec,
) -> Result<(Link, Handle)> {
    Err(Error::Unsupported)
}

pub(crate) async fn open_spp(
    _device: &DeviceId,
    _spp_uuid: &'static str,
) -> Result<(Link, Handle)> {
    Err(Error::Unsupported)
}

pub(crate) async fn audio_connected(_mac: Mac) -> Result<bool> {
    Err(Error::Unsupported)
}

pub(crate) async fn connect_audio(_mac: Mac) -> Result<()> {
    Err(Error::Unsupported)
}

pub(crate) async fn disconnect_audio(_mac: Mac) -> Result<()> {
    Err(Error::Unsupported)
}

pub(crate) async fn pause_playback() -> Result<usize> {
    Err(Error::Unsupported)
}

pub(crate) async fn route_output(_mac: Mac) -> Result<bool> {
    Err(Error::Unsupported)
}

pub(crate) fn audio_changes() -> Result<broadcast::Receiver<AudioChange>> {
    Err(Error::Unsupported)
}
