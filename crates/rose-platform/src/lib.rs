//! Platform Bluetooth backends for OpenRose.
//!
//! A backend scans for ROSE headphones, connects, binds the model's control
//! endpoints, and hands the session engine a [`rose_session::Link`]. The API
//! here is platform-neutral; each platform implements the private `imp`
//! module (Linux: btleplug over BlueZ; Android: the Java stack through
//! `RoseBle`). Platforms without a backend report [`Error::Unsupported`].

mod matching;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod imp;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
#[path = "unsupported.rs"]
mod imp;

use std::fmt;
use std::time::Duration;

use rose_proto::ModelSpec;
use rose_session::Link;

pub use matching::{identify_device, identify_name};

/// How a device in a scan result was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Advertised during this scan.
    Advertisement,
    /// Not advertising now; known to the system's Bluetooth cache (paired)
    /// and identified from its cached name or manufacturer data.
    Cache,
}

/// One device found by [`scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advert {
    /// Platform device address (`AA:BB:CC:DD:EE:FF` on Linux).
    pub address: String,
    pub name: Option<String>,
    pub rssi: Option<i16>,
    /// Normalized manufacturer-data hex (see `rose_proto::adv`); empty when
    /// none was seen or cached.
    pub manufacturer_hex: String,
    /// The registry model this device identifies as, if any.
    pub model: Option<&'static ModelSpec>,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// This platform has no backend yet.
    Unsupported,
    NoAdapter,
    /// No device with this address is known to the adapter, even after scanning.
    DeviceNotFound(String),
    /// The control service never appeared in the GATT table.
    ServiceNotFound { service: &'static str, found: Vec<String> },
    /// The model's transport has no BLE GATT endpoints we can bind.
    Transport(String),
    Timeout(&'static str),
    /// Any other failure from the Bluetooth stack.
    Bluetooth(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("no Bluetooth backend for this platform"),
            Self::NoAdapter => f.write_str("no Bluetooth adapter"),
            Self::DeviceNotFound(a) => write!(f, "device {a} not found"),
            Self::ServiceNotFound { service, found } => {
                write!(f, "control service {service} not found; GATT services: {found:?}")
            }
            Self::Transport(e) => f.write_str(e),
            Self::Timeout(what) => write!(f, "timed out: {what}"),
            Self::Bluetooth(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Scans for `duration` and returns every device seen advertising, plus
/// cached (paired) devices that identify as a registered model. Identified
/// devices come first, then by signal strength.
pub async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    imp::scan(duration).await
}

/// A connected, subscribed control channel for one device.
pub struct Connected {
    pub address: String,
    pub model: &'static ModelSpec,
    /// Hand this to [`rose_session::start`]. Its `notifications` channel
    /// closes when the peripheral disconnects.
    pub link: Link,
    pub handle: DeviceHandle,
}

impl Connected {
    /// Disconnects the device. Move `link` out first if the session needs it.
    pub async fn disconnect(self) {
        self.handle.disconnect().await;
    }
}

/// Controls the connection after `link` has been moved into a session.
pub struct DeviceHandle(imp::Handle);

impl DeviceHandle {
    /// Disconnects (twice on BlueZ: one request can leave the other bearer
    /// of a dual-mode device up) and closes the link's notification channel.
    /// Safe to call more than once.
    pub async fn disconnect(&self) {
        self.0.disconnect().await;
    }
}

/// Connects to the device at `address` and binds `model`'s control endpoints
/// (the codec's `transport()` service / write / notify UUIDs).
///
/// The first frame the session writes is recovered once if the stack reports
/// the device as not connected (BlueZ can hold a stale GATT cache): the
/// writer reconnects, rebinds, and retries that frame. Later writes are never
/// retried.
pub async fn connect(address: &str, model: &'static ModelSpec) -> Result<Connected> {
    let (link, handle) = imp::connect(address, model).await?;
    Ok(Connected { address: address.to_owned(), model, link, handle: DeviceHandle(handle) })
}
