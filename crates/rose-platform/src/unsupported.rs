//! Backend for platforms without Bluetooth support yet: it can do nothing.

use std::time::Duration;

use rose_proto::ModelSpec;
use rose_session::Link;
use tokio::sync::broadcast;

use crate::{Advert, AudioChange, Capabilities, Error, Result};

pub(crate) const CAPABILITIES: Capabilities =
    Capabilities { control: false, audio_link: false, audio_changes: false };

pub(crate) struct Handle;

impl Handle {
    pub(crate) async fn disconnect(&self) {}
}

pub(crate) async fn scan(_duration: Duration) -> Result<Vec<Advert>> {
    Err(Error::Unsupported)
}

pub(crate) async fn connect(_address: &str, _model: &'static ModelSpec) -> Result<(Link, Handle)> {
    Err(Error::Unsupported)
}

pub(crate) async fn audio_connected(_address: &str) -> Result<bool> {
    Err(Error::Unsupported)
}

pub(crate) async fn connect_audio(_address: &str) -> Result<()> {
    Err(Error::Unsupported)
}

pub(crate) async fn disconnect_audio(_address: &str) -> Result<()> {
    Err(Error::Unsupported)
}

pub(crate) async fn pause_playback() -> Result<usize> {
    Err(Error::Unsupported)
}

pub(crate) async fn route_output(_address: &str) -> Result<bool> {
    Err(Error::Unsupported)
}

pub(crate) fn audio_changes() -> Result<broadcast::Receiver<AudioChange>> {
    Err(Error::Unsupported)
}
