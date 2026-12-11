//! BLE GATT through btleplug (CoreBluetooth) and the shared `btle` module,
//! with the Apple hooks (docs/research/btleplug-desktop.md §3, §5):
//! * one adapter for the process: btleplug starts a `CBCentralManager` and a
//!   thread on every `adapters()` call (deviceplug/btleplug#500);
//! * a power-on wait before each use;
//! * scans add headphones already connected to this Mac, which do not
//!   advertise, and map each peripheral to its paired IOBluetooth Classic
//!   address (`DeviceId.audio`) when one matches unambiguously by name or
//!   model, since CoreBluetooth exposes no MAC addresses;
//! * every connect looks the peripheral up again: a handle from before a
//!   disconnect gets no more notifications (deviceplug/btleplug#413);
//! * `DeviceId.control` is the `CBPeripheral` UUID, uppercase.

use std::collections::HashSet;
use std::time::Duration;

use btleplug::api::{
    Central, CentralEvent, CentralState, Manager as _, Peripheral as _, PeripheralProperties,
    RetrievePeripheralsOptions,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_util::StreamExt;
use rose_proto::{Transport, codec_for};
use rose_registry::MODELS;
use rose_session::Link;
use tokio::sync::OnceCell;
use tokio::time::{Instant, timeout, timeout_at};
use uuid::Uuid;

use super::classic;
use crate::btle::{self, GattHandle, Steps, Uuids, bt};
use crate::matching::{advert_hex, identify_device, match_classic_mac};
use crate::{Advert, DeviceId, Error, Result, Source};

const POWER_ON_TIMEOUT: Duration = Duration::from_secs(5);
const FIND_SCAN_TIMEOUT: Duration = Duration::from_secs(6);
const STEPS: Steps = Steps {
    connect: Duration::from_secs(20),
    connect_what: "connecting to peripheral",
    discover: Duration::from_secs(15),
    subscribe: Duration::from_secs(15),
    write: Duration::from_secs(5),
};

/// The process's adapter, once Bluetooth is on.
async fn adapter() -> Result<Adapter> {
    static ADAPTER: OnceCell<Adapter> = OnceCell::const_new();
    let adapter = ADAPTER
        .get_or_try_init(|| async {
            let manager = Manager::new().await.map_err(|e| bt("bluetooth manager", e))?;
            match manager.adapters().await {
                Ok(adapters) => adapters.into_iter().next().ok_or(Error::NoAdapter),
                Err(btleplug::Error::PermissionDenied) => Err(Error::Bluetooth(
                    "Bluetooth permission denied in macOS Privacy & Security settings".into(),
                )),
                Err(e) => Err(bt("adapters", e)),
            }
        })
        .await?;
    powered_on(adapter).await?;
    Ok(adapter.clone())
}

/// Waits up to 5 s for Bluetooth to be on. btleplug folds every state but on
/// and off into `Unknown` (no adapter, permission denied after the first
/// prompt, resetting), which ends as `NoAdapter` when it does not change.
async fn powered_on(adapter: &Adapter) -> Result<()> {
    let mut events = adapter.events().await.map_err(|e| bt("events", e))?;
    let deadline = Instant::now() + POWER_ON_TIMEOUT;
    let mut state = adapter.adapter_state().await.map_err(|e| bt("adapter state", e))?;
    loop {
        match state {
            CentralState::PoweredOn => return Ok(()),
            CentralState::PoweredOff => {
                return Err(Error::Bluetooth("Bluetooth is powered off".into()));
            }
            CentralState::Unknown => {}
        }
        state = loop {
            match timeout_at(deadline, events.next()).await {
                Ok(Some(CentralEvent::StateUpdate(s))) => break s,
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return Err(Error::NoAdapter),
            }
        };
    }
}

/// The `CBPeripheral` UUID as `NSUUID.UUIDString` writes it: uppercase, as
/// the native backend stored it (btleplug writes it lowercase), so saved
/// `control` ids keep matching.
fn control_id(p: &Peripheral) -> String {
    p.id().to_string().to_ascii_uppercase()
}

fn control_of(p: &Peripheral, _: &PeripheralProperties) -> String {
    control_id(p)
}

/// Every model's control service.
fn control_services() -> Vec<Uuid> {
    let mut out = Vec::new();
    for m in MODELS {
        if let Ok(u) = Uuid::parse_str(codec_for(m).transport().service)
            && !out.contains(&u)
        {
            out.push(u);
        }
    }
    out
}

// ---------------------------------------------------------------- scan

pub(super) async fn scan(duration: Duration) -> Result<Vec<Advert>> {
    scan_with(&adapter().await?, duration).await
}

async fn scan_with(adapter: &Adapter, duration: Duration) -> Result<Vec<Advert>> {
    let mut found = btle::scan(adapter, duration, control_of).await?;
    // Only this scan's advertisements: the adapter also keeps peripherals
    // from earlier scans.
    found.retain(|a| a.source == Source::Advertisement);

    // Headphones connected to this Mac (carrying its audio, say) do not advertise.
    let options =
        RetrievePeripheralsOptions { services: Some(control_services()), ..Default::default() };
    for p in adapter.retrieve_peripherals(options).await.unwrap_or_default() {
        let control = control_id(&p);
        if found.iter().any(|a| a.device.control == control) {
            continue;
        }
        let name = p
            .properties()
            .await
            .ok()
            .flatten()
            .and_then(|props| props.local_name.or(props.advertisement_name))
            .filter(|n| !n.is_empty());
        found.push(Advert {
            device: DeviceId { control, audio: None },
            model: identify_device(name.as_deref(), &[]),
            name,
            rssi: None,
            manufacturer_hex: advert_hex(&[]),
            source: Source::Cache,
        });
    }

    let paired = classic::paired_devices().await;
    let mut matched = HashSet::new();
    for a in &mut found {
        a.device.audio = match_classic_mac(a.name.as_deref(), a.model, &paired);
        matched.extend(a.device.audio);
    }
    // Paired ROSE Classic devices not seen over LE (not advertising, or SPP only).
    for p in paired {
        if matched.contains(&p.mac) {
            continue;
        }
        let model = identify_device(p.name.as_deref(), &[]);
        if model.is_some() {
            found.push(Advert {
                device: DeviceId::from_address(p.mac.to_string()),
                name: p.name,
                rssi: None,
                manufacturer_hex: String::new(),
                model,
                source: Source::Cache,
            });
        }
    }

    btle::sort(&mut found);
    Ok(found)
}

// ---------------------------------------------------------------- connect

/// A fresh handle for the peripheral `control` names, if it is a
/// CoreBluetooth id (a Classic MAC is not).
async fn retrieve(adapter: &Adapter, control: &str) -> Option<Peripheral> {
    let id = Uuid::parse_str(control).ok()?;
    let options =
        RetrievePeripheralsOptions { identifiers: Some(vec![id.into()]), ..Default::default() };
    adapter.retrieve_peripherals(options).await.ok()?.into_iter().next()
}

/// Looks the peripheral up by its id, then by a short scan matching the id
/// or the paired Classic address.
async fn find(adapter: &Adapter, device: &DeviceId) -> Result<Peripheral> {
    if let Some(p) = retrieve(adapter, &device.control).await {
        return Ok(p);
    }
    let found = scan_with(adapter, FIND_SCAN_TIMEOUT).await?;
    if let Some(a) = found.iter().find(|a| {
        a.device.control.eq_ignore_ascii_case(&device.control)
            || (device.audio.is_some() && a.device.audio == device.audio)
    }) && let Some(p) = retrieve(adapter, &a.device.control).await
    {
        return Ok(p);
    }
    Err(Error::DeviceNotFound(device.control.clone()))
}

pub(super) async fn connect(
    device: &DeviceId,
    transport: &Transport,
) -> Result<(Link, GattHandle)> {
    let uuids = Uuids::parse(transport)?;
    let adapter = adapter().await?;
    let p = find(&adapter, device).await?;
    let events = adapter.events().await.map_err(|e| bt("events", e))?;
    let control = control_id(&p);
    btle::connect(p, &control, &uuids, transport.service, events, &STEPS).await
}

/// Cancels the CoreBluetooth connection, a pending one too.
pub(crate) async fn link_down(p: &Peripheral, _address: &str) {
    let _ = timeout(Duration::from_secs(3), p.disconnect()).await;
}

/// A write error that means the link is gone.
pub(crate) fn is_link_lost(e: &btleplug::Error) -> bool {
    btle::is_not_connected(e)
}
