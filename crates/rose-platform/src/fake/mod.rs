//! The fake backend (`docs/architecture.md` 4.3): simulated headphones
//! ([`rose_proto::sim`]) that answer the session in their family's real wire
//! format, and audio links that behave like the i5 with multipoint off
//! (`docs/hardware-log.md`): one host at a time, and a connect from a second
//! host fails while the first holds it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rose_proto::sim::{Behavior, SimHeadphone};
use rose_proto::{Capability, ModelSpec};
use rose_session::{FrameWriter, Link, Mac, TransportError, WriteFuture};
use tokio::sync::{broadcast, mpsc};

use crate::{
    Advert, AudioChange, Backend, BoxFuture, Capabilities, Close, DeviceHandle, DeviceId, Error,
    Result, Source,
};

/// A headphone in a [`FakeWorld`].
#[derive(Debug, Clone)]
pub struct FakeHeadphone {
    pub mac: Mac,
    pub model: &'static ModelSpec,
    pub name: String,
    /// Whether BLE GATT is reachable on this simulated headphone (default `true`).
    pub gatt_available: bool,
    /// Whether Classic SPP is reachable on this simulated headphone (default `true`).
    pub spp_available: bool,
    /// How the simulated headphone treats these Capabilities; the rest behave
    /// normally.
    pub behaviors: Vec<(Capability, Behavior)>,
}

impl FakeHeadphone {
    pub fn new(model: &'static ModelSpec, mac: Mac) -> Self {
        Self {
            mac,
            model,
            name: format!("ROSE {}", model.display_name),
            gatt_available: true,
            spp_available: true,
            behaviors: Vec::new(),
        }
    }

    /// Makes BLE GATT fail with [`Error::ServiceNotFound`], exercising SPP fallback.
    pub fn without_gatt(mut self) -> Self {
        self.gatt_available = false;
        self
    }

    /// Makes Classic SPP fail as a refused RFCOMM connection.
    pub fn without_spp(mut self) -> Self {
        self.spp_available = false;
        self
    }

    /// Makes the simulated headphone treat `capability` as `behavior` says.
    pub fn behaving(mut self, capability: Capability, behavior: Behavior) -> Self {
        self.behaviors.push((capability, behavior));
        self
    }
}

/// Headphones and the hosts around them. Cheap to clone; clones are the same
/// world.
#[derive(Clone, Default)]
pub struct FakeWorld(Arc<Mutex<World>>);

#[derive(Default)]
struct World {
    headphones: HashMap<Mac, Placed>,
    hosts: Vec<broadcast::Sender<AudioChange>>,
}

struct Placed {
    spec: FakeHeadphone,
    /// Shared by every control link to it, so state survives reconnects.
    sim: Arc<Mutex<SimHeadphone>>,
    /// The host holding the audio link.
    audio: Option<usize>,
}

impl FakeWorld {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a headphone in the world, its audio link held by nobody.
    pub fn add(&self, headphone: FakeHeadphone) {
        let mut sim = SimHeadphone::new(headphone.model);
        for &(capability, behavior) in &headphone.behaviors {
            sim.set(capability, behavior);
        }
        let sim = Arc::new(Mutex::new(sim));
        let placed = Placed { spec: headphone, sim, audio: None };
        self.lock().headphones.insert(placed.spec.mac, placed);
    }

    fn lock(&self) -> MutexGuard<'_, World> {
        self.0.lock().expect("the fake world is never held across a panic")
    }

    pub(crate) fn host(&self) -> FakeHost {
        let mut world = self.lock();
        world.hosts.push(broadcast::channel(16).0);
        FakeHost { world: self.clone(), id: world.hosts.len() - 1 }
    }
}

/// One host's view of a [`FakeWorld`].
pub(crate) struct FakeHost {
    world: FakeWorld,
    id: usize,
}

impl FakeHost {
    /// Moves `mac`'s audio link to `holder` (or nobody) if `allowed` says so,
    /// telling the hosts it left and reached.
    fn move_audio(
        &self,
        mac: Mac,
        allowed: impl FnOnce(Option<usize>) -> Result<Option<usize>>,
    ) -> Result<()> {
        let mut world = self.world.lock();
        let placed =
            world.headphones.get_mut(&mac).ok_or_else(|| Error::DeviceNotFound(mac.to_string()))?;
        let before = placed.audio;
        let after = allowed(before)?;
        placed.audio = after;
        if before != after {
            for host in [before, after].into_iter().flatten() {
                let _ = world.hosts[host].send(AudioChange { mac });
            }
        }
        Ok(())
    }

    /// A control link to the simulated headphone `device` names, once
    /// `reachable` accepts it.
    fn link(
        &self,
        device: &DeviceId,
        reachable: impl FnOnce(&FakeHeadphone) -> Result<()>,
    ) -> Result<(Link, DeviceHandle)> {
        let mac: Option<Mac> = device.control.parse().ok();
        let world = self.world.lock();
        let placed = mac
            .and_then(|m| world.headphones.get(&m))
            .ok_or_else(|| Error::DeviceNotFound(device.control.clone()))?;
        reachable(&placed.spec)?;
        let sim = placed.sim.clone();
        let (tx, notifications) = mpsc::channel(64);
        let tx = Arc::new(Mutex::new(Some(tx)));
        let writer = SimWriter { sim, tx: tx.clone() };
        let link = Link { writer: Box::new(writer), notifications };
        Ok((link, DeviceHandle(Box::new(SimClose(tx)))))
    }
}

const CAPABILITIES: Capabilities =
    Capabilities { control: true, spp: true, audio_link: true, audio_changes: true };

impl Backend for FakeHost {
    fn capabilities(&self) -> Capabilities {
        CAPABILITIES
    }

    fn scan(&self, duration: Duration) -> BoxFuture<'_, Result<Vec<Advert>>> {
        Box::pin(async move {
            tokio::time::sleep(duration).await;
            let world = self.world.lock();
            let mut out: Vec<Advert> = world
                .headphones
                .values()
                .map(|p| Advert {
                    device: DeviceId::from_address(p.spec.mac.to_string()),
                    name: Some(p.spec.name.clone()),
                    rssi: Some(-50),
                    manufacturer_hex: p
                        .spec
                        .model
                        .prefixes
                        .first()
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                    model: Some(p.spec.model),
                    source: Source::Advertisement,
                })
                .collect();
            out.sort_by(|a, b| a.device.control.cmp(&b.device.control));
            Ok(out)
        })
    }

    fn open_gatt<'a>(
        &'a self,
        device: &'a DeviceId,
        model: &'static ModelSpec,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>> {
        Box::pin(async move {
            self.link(device, |spec| {
                if !std::ptr::eq(spec.model, model) {
                    return Err(Error::Transport(format!(
                        "{} is a {}, not a {}",
                        device.control, spec.model.display_name, model.display_name
                    )));
                }
                if !spec.gatt_available {
                    return Err(Error::ServiceNotFound {
                        service: rose_proto::codec_for(model).transport().service,
                        found: Vec::new(),
                    });
                }
                Ok(())
            })
        })
    }

    fn open_spp<'a>(
        &'a self,
        device: &'a DeviceId,
        _spp_uuid: &'static str,
    ) -> BoxFuture<'a, Result<(Link, DeviceHandle)>> {
        Box::pin(async move {
            self.link(device, |spec| {
                if spec.spp_available {
                    Ok(())
                } else {
                    Err(Error::Bluetooth("RFCOMM connection refused".into()))
                }
            })
        })
    }

    fn audio_connected(&self, mac: Mac) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move {
            let world = self.world.lock();
            let placed =
                world.headphones.get(&mac).ok_or_else(|| Error::DeviceNotFound(mac.to_string()))?;
            Ok(placed.audio == Some(self.id))
        })
    }

    fn connect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.move_audio(mac, |holder| match holder {
                Some(other) if other != self.id => {
                    Err(Error::Bluetooth("br-connection-busy".into()))
                }
                _ => Ok(Some(self.id)),
            })
        })
    }

    fn disconnect_audio(&self, mac: Mac) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.move_audio(mac, |holder| Ok(holder.filter(|h| *h != self.id))) })
    }

    fn pause_playback(&self) -> BoxFuture<'_, Result<usize>> {
        Box::pin(async { Ok(0) })
    }

    fn route_audio_output(&self, mac: Mac) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move {
            let world = self.world.lock();
            let placed =
                world.headphones.get(&mac).ok_or_else(|| Error::DeviceNotFound(mac.to_string()))?;
            Ok(placed.audio == Some(self.id))
        })
    }

    fn audio_changes(&self) -> Result<broadcast::Receiver<AudioChange>> {
        Ok(self.world.lock().hosts[self.id].subscribe())
    }
}

type Notify = Arc<Mutex<Option<mpsc::Sender<Vec<u8>>>>>;

/// Hands each frame to the simulated headphone and queues its answers as
/// notifications.
struct SimWriter {
    sim: Arc<Mutex<SimHeadphone>>,
    tx: Notify,
}

impl FrameWriter for SimWriter {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a> {
        Box::pin(async move {
            let Some(tx) = self.tx.lock().unwrap().clone() else {
                return Err(TransportError::Disconnected);
            };
            let replies = self.sim.lock().unwrap().write(frame);
            for reply in replies {
                tx.send(reply).await.map_err(|_| TransportError::Disconnected)?;
            }
            Ok(())
        })
    }
}

/// Closing drops the notification sender: the session sees the link end.
struct SimClose(Notify);

impl Close for SimClose {
    fn close(&self) -> BoxFuture<'_, ()> {
        self.0.lock().unwrap().take();
        Box::pin(async {})
    }
}
