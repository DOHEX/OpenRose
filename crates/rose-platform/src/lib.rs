//! Platform Bluetooth backends for OpenRose (`docs/architecture.md` 4.3).
//!
//! A [`Platform`] scans for ROSE headphones, opens a model's control channel
//! and hands the session engine a [`rose_session::Link`], and moves the
//! Classic audio link for handoff. It is a value, so callers can be handed
//! the fake backend instead of the native one. Each platform implements the
//! private `imp` module (Linux, macOS and Windows: btleplug over BlueZ,
//! CoreBluetooth and WinRT, through the shared `btle` module; Android: the
//! Java stack through `RoseBle`); platforms without one report nothing in
//! [`Capabilities`] and fail every call with [`Error::Unsupported`].
//!
//! Invariants (`docs/adr/0008-control-link-without-audio.md`): opening the
//! control channel never brings up the Classic audio link; the audio link
//! calls never touch the control channel.

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod btle;
#[cfg(feature = "fake")]
mod fake;
mod matching;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod imp;
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "windows"
)))]
#[path = "unsupported.rs"]
mod imp;

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use rose_proto::{ModelSpec, codec_for};
use rose_session::{Link, Mac};
use tokio::sync::broadcast;

#[cfg(feature = "fake")]
pub use fake::{FakeHeadphone, FakeWorld};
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

/// A headphone as this host knows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceId {
    /// What this host opens the control channel with: the BLE address on
    /// Linux and Android (`AA:BB:CC:DD:EE:FF`).
    pub control: String,
    /// The Classic address: the audio link's, and the headphone's name in a
    /// handoff group. `None` when this host cannot tell it; the audio link
    /// and handoff are then out of reach.
    pub audio: Option<Mac>,
}

impl DeviceId {
    /// A device whose control address is also its Classic address, as on
    /// Linux and Android for every model seen so far (`docs/architecture.md`
    /// 4.3). An address that is not a Bluetooth address has no audio link.
    pub fn from_address(address: impl Into<String>) -> Self {
        let control = address.into();
        let audio = control.parse().ok();
        Self { control, audio }
    }
}

/// One device found by [`Platform::scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advert {
    pub device: DeviceId,
    pub name: Option<String>,
    pub rssi: Option<i16>,
    /// Normalized manufacturer-data hex (see `rose_proto::adv`); empty when
    /// none was seen or cached.
    pub manufacturer_hex: String,
    /// The model this device identifies as, if any.
    pub model: Option<&'static ModelSpec>,
    pub source: Source,
}

/// Which control transport [`Platform::open_with`] should use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ControlTransport {
    /// Both, where the model allows SPP and this backend supports it, in
    /// RoseLink's order: Classic SPP first while this host holds the
    /// headphone's audio link, which SPP shares; BLE GATT first otherwise.
    /// The other one is the fallback (`docs/architecture.md` 4.3).
    #[default]
    Auto,
    /// BLE GATT only.
    Gatt,
    /// Classic RFCOMM / SPP only.
    Spp,
}

/// The control transport a [`Connected`] session actually runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTransport {
    Gatt,
    Spp,
}

/// One transport [`Platform::open_traced`] tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub transport: ActiveTransport,
    pub took: Duration,
    /// Why it failed; `None` for the one that connected.
    pub failure: Option<Error>,
}

/// How [`Platform::open_traced`] went about opening a control channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trace {
    /// Whether this host held the headphone's audio link when
    /// [`ControlTransport::Auto`] chose the order; `None` when it did not
    /// ask, or could not tell.
    pub audio_connected: Option<bool>,
    /// In the order tried.
    pub attempts: Vec<Attempt>,
}

/// What a backend can do; fixed for its lifetime. A method whose capability
/// is missing fails with [`Error::Unsupported`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// Scan and open BLE GATT control channels.
    pub control: bool,
    /// Open Classic RFCOMM / SPP control channels.
    pub spp: bool,
    /// Tell, connect and disconnect the Classic audio link (handoff).
    pub audio_link: bool,
    /// Report audio link changes ([`Platform::audio_changes`]).
    pub audio_changes: bool,
}
/// The Classic audio link of the headphone at `mac` may have changed on this
/// host: ask [`Platform::audio_connected`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioChange {
    pub mac: Mac,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// This backend cannot do this (see [`Capabilities`]).
    Unsupported,
    NoAdapter,
    /// No device with this address is known to the adapter, even after scanning.
    DeviceNotFound(String),
    /// The control service never appeared in the GATT table.
    ServiceNotFound {
        service: &'static str,
        found: Vec<String>,
    },
    /// The model's transport has no endpoints this backend can bind.
    Transport(String),
    Timeout(&'static str),
    /// Any other failure from the Bluetooth stack.
    Bluetooth(String),
    /// [`ControlTransport::Auto`] tried BLE GATT and Classic SPP, and both failed.
    Fallback {
        gatt: Box<Error>,
        spp: Box<Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => f.write_str("not supported by this platform's Bluetooth backend"),
            Self::NoAdapter => f.write_str("no Bluetooth adapter"),
            Self::DeviceNotFound(a) => write!(f, "device {a} not found"),
            Self::ServiceNotFound { service, found } => {
                write!(f, "control service {service} not found; GATT services: {found:?}")
            }
            Self::Transport(e) => f.write_str(e),
            Self::Timeout(what) => write!(f, "timed out: {what}"),
            Self::Bluetooth(e) => f.write_str(e),
            Self::Fallback { gatt, spp } => {
                write!(f, "GATT failed ({gatt}); SPP failed ({spp})")
            }
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A connected, subscribed control channel for one device.
pub struct Connected {
    pub device: DeviceId,
    pub model: &'static ModelSpec,
    /// Which control transport this session actually connected over.
    pub transport: ActiveTransport,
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

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Ends one control connection.
trait Close: Send + Sync {
    fn close(&self) -> BoxFuture<'_, ()>;
}

/// Controls the connection after `link` has been moved into a session.
pub struct DeviceHandle(Box<dyn Close>);

impl DeviceHandle {
    /// Disconnects the control channel and closes the link's notification
    /// channel. Safe to call more than once.
    pub async fn disconnect(&self) {
        self.0.close().await;
    }
}

/// One platform's Bluetooth stack: the native one or the fake.
trait Backend: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn scan(&self, duration: Duration) -> BoxFuture<'_, Result<Vec<Advert>>>;
    fn open_gatt<'a>(
        &'a self,
        device: &'a DeviceId,
        model: &'static ModelSpec,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>>;
    fn open_spp<'a>(
        &'a self,
        device: &'a DeviceId,
        spp_uuid: &'static str,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>>;
    fn audio_connected(&self, mac: Mac) -> BoxFuture<'_, Result<bool>>;
    fn connect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>>;
    fn disconnect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>>;
    fn pause_playback(&self) -> BoxFuture<'_, Result<usize>>;
    fn route_audio_output(&self, mac: Mac) -> BoxFuture<'_, Result<bool>>;
    fn audio_changes(&self) -> Result<broadcast::Receiver<AudioChange>>;
}

/// This host's Bluetooth. Cheap to clone; clones share the backend.
#[derive(Clone)]
pub struct Platform(Arc<dyn Backend>);

impl Platform {
    /// The backend of the platform this build runs on.
    pub fn native() -> Self {
        Self(Arc::new(Native))
    }

    /// A host in `world`: simulated headphones and audio links. Each call is
    /// another host, contending for the same headphones.
    #[cfg(feature = "fake")]
    pub fn fake(world: &FakeWorld) -> Self {
        Self(Arc::new(world.host()))
    }

    pub fn capabilities(&self) -> Capabilities {
        self.0.capabilities()
    }

    /// Scans for `duration` and returns every device seen advertising, plus
    /// cached (paired) devices that identify as a registered model.
    /// Identified devices come first, then by signal strength.
    pub async fn scan(&self, duration: Duration) -> Result<Vec<Advert>> {
        self.0.scan(duration).await
    }

    /// Opens `device`'s control channel using [`ControlTransport::Auto`].
    pub async fn open(&self, device: &DeviceId, model: &'static ModelSpec) -> Result<Connected> {
        self.open_with(device, model, ControlTransport::Auto).await
    }

    /// Opens `device`'s control channel with an explicit transport policy.
    ///
    /// On GATT, the first frame the session writes is recovered once if BlueZ
    /// reports the device as not connected (stale GATT cache). Later writes
    /// are never retried.
    pub async fn open_with(
        &self,
        device: &DeviceId,
        model: &'static ModelSpec,
        transport: ControlTransport,
    ) -> Result<Connected> {
        self.open_traced(device, model, transport, &mut Trace::default()).await
    }

    /// [`Self::open_with`], noting in `trace` what it asked and tried, for
    /// the raw log.
    pub async fn open_traced(
        &self,
        device: &DeviceId,
        model: &'static ModelSpec,
        transport: ControlTransport,
        trace: &mut Trace,
    ) -> Result<Connected> {
        let order = match transport {
            ControlTransport::Gatt => vec![ActiveTransport::Gatt],
            ControlTransport::Spp => {
                self.spp_uuid(model)?;
                vec![ActiveTransport::Spp]
            }
            ControlTransport::Auto if self.spp_uuid(model).is_err() => vec![ActiveTransport::Gatt],
            ControlTransport::Auto => {
                trace.audio_connected = self.holds_audio(device).await;
                if trace.audio_connected == Some(true) {
                    vec![ActiveTransport::Spp, ActiveTransport::Gatt]
                } else {
                    vec![ActiveTransport::Gatt, ActiveTransport::Spp]
                }
            }
        };
        let (mut gatt, mut spp) = (None, None);
        for active in order {
            let started = tokio::time::Instant::now();
            let opened = match active {
                ActiveTransport::Gatt => self.0.open_gatt(device, model).await,
                ActiveTransport::Spp => self.0.open_spp(device, self.spp_uuid(model)?).await,
            };
            let took = started.elapsed();
            match opened {
                Ok((link, handle)) => {
                    trace.attempts.push(Attempt { transport: active, took, failure: None });
                    return Ok(Connected {
                        device: device.clone(),
                        model,
                        transport: active,
                        link,
                        handle,
                    });
                }
                Err(e) => {
                    trace.attempts.push(Attempt {
                        transport: active,
                        took,
                        failure: Some(e.clone()),
                    });
                    match active {
                        ActiveTransport::Gatt => gatt = Some(e),
                        ActiveTransport::Spp => spp = Some(e),
                    }
                }
            }
        }
        Err(match (gatt, spp) {
            (Some(gatt), Some(spp)) => Error::Fallback { gatt: Box::new(gatt), spp: Box::new(spp) },
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => unreachable!("every order tries a transport"),
        })
    }

    /// Whether this host holds `device`'s audio link; `None` when it cannot tell.
    async fn holds_audio(&self, device: &DeviceId) -> Option<bool> {
        let mac = device.audio?;
        if !self.capabilities().audio_link {
            return None;
        }
        self.audio_connected(mac).await.ok()
    }

    /// The SPP service `model` is controlled through, where this backend and
    /// the model both allow SPP.
    fn spp_uuid(&self, model: &'static ModelSpec) -> Result<&'static str> {
        if !self.capabilities().spp {
            return Err(Error::Unsupported);
        }
        codec_for(model)
            .transport()
            .spp_uuid
            .ok_or_else(|| Error::Transport(format!("{} does not allow SPP", model.display_name)))
    }

    /// Whether this host holds the headphone's Classic audio link (A2DP / HFP).
    pub async fn audio_connected(&self, mac: Mac) -> Result<bool> {
        self.0.audio_connected(mac).await
    }

    /// Brings up the headphone's Classic audio link to this host, leaving any
    /// LE control link alone. Fails while another host holds the audio link:
    /// with multipoint off the i5 does not answer a second host
    /// (`docs/hardware-log.md`, 流转).
    pub async fn connect_audio(&self, mac: Mac) -> Result<()> {
        self.0.connect_audio(mac).await
    }

    /// Takes the headphone's Classic audio link to this host down, leaving any
    /// LE control link alone where the stack allows it.
    pub async fn disconnect_audio(&self, mac: Mac) -> Result<()> {
        self.0.disconnect_audio(mac).await
    }

    /// Pauses this host's media playback before the audio link is released,
    /// so a playing stream is not moved to the speakers. Returns how many
    /// players were paused.
    pub async fn pause_playback(&self) -> Result<usize> {
        self.0.pause_playback().await
    }

    /// Makes the headphone this host's default audio output once its audio
    /// link is up: a default output the user picked earlier otherwise keeps
    /// playing (PipeWire on Linux). Waits up to 5 s for the output to appear;
    /// returns false if it did not.
    pub async fn route_audio_output(&self, mac: Mac) -> Result<bool> {
        self.0.route_audio_output(mac).await
    }

    /// Audio link changes on this host, whoever caused them (OpenRose, the
    /// system's Bluetooth settings, the headphone). A lagging receiver misses
    /// changes, not the current state: ask [`Self::audio_connected`].
    pub fn audio_changes(&self) -> Result<broadcast::Receiver<AudioChange>> {
        self.0.audio_changes()
    }
}

/// The native backend: the `imp` module of this platform.
struct Native;

impl Close for imp::Handle {
    fn close(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.disconnect())
    }
}

impl Backend for Native {
    fn capabilities(&self) -> Capabilities {
        imp::CAPABILITIES
    }

    fn scan(&self, duration: Duration) -> BoxFuture<'_, Result<Vec<Advert>>> {
        Box::pin(imp::scan(duration))
    }

    fn open_gatt<'a>(
        &'a self,
        device: &'a DeviceId,
        model: &'static ModelSpec,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>> {
        Box::pin(async move {
            let (link, handle) = imp::open_gatt(device, model).await?;
            Ok((link, DeviceHandle(Box::new(handle))))
        })
    }

    fn open_spp<'a>(
        &'a self,
        device: &'a DeviceId,
        spp_uuid: &'static str,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>> {
        Box::pin(async move {
            let (link, handle) = imp::open_spp(device, spp_uuid).await?;
            Ok((link, DeviceHandle(Box::new(handle))))
        })
    }

    fn audio_connected(&self, mac: Mac) -> BoxFuture<'_, Result<bool>> {
        Box::pin(imp::audio_connected(mac))
    }

    fn connect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>> {
        Box::pin(imp::connect_audio(mac))
    }

    fn disconnect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>> {
        Box::pin(imp::disconnect_audio(mac))
    }

    fn pause_playback(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(imp::pause_playback())
    }

    fn route_audio_output(&self, mac: Mac) -> BoxFuture<'_, Result<bool>> {
        Box::pin(imp::route_output(mac))
    }

    fn audio_changes(&self) -> Result<broadcast::Receiver<AudioChange>> {
        imp::audio_changes()
    }
}
