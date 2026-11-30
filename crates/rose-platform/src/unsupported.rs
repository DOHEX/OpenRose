//! Placeholder backend for platforms without Bluetooth support yet.

use std::time::Duration;

use rose_proto::ModelSpec;
use rose_session::Link;

use crate::{Advert, Error, Result};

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
