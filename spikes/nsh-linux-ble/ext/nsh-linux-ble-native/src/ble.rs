//! btleplug side of the spike: find the i5, connect, bind the control
//! characteristics, send `getInfo`, wait for the `0101` notification.
//!
//! BlueZ quirks handled (rose_reverse analysis/i5_hardware_validation.md):
//! * the i5 is a dual-mode device: with the Classic link already up, the first
//!   `Device1.Connect` yields an empty GATT table, so `connect` is issued
//!   again until the control service shows up;
//! * a cached notify subscription can exist while the first write fails with
//!   `NotConnected`: the read-only query is retried once after reconnecting
//!   and rebinding;
//! * `Disconnect` may leave the other bearer up, so it is issued twice.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use btleplug::api::{
    Central, CharPropFlags, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_util::StreamExt;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

use crate::i5::{self, BatteryFrame, FrameError};

/// What a read found, with how the device was reached.
#[derive(Debug, Clone)]
pub struct Reading {
    pub battery: BatteryFrame,
    pub raw_hex: String,
    pub address: String,
    pub name: Option<String>,
    /// `advertisement` (manufacturer prefix matched) or `paired-cache` (fallback address).
    pub found_via: &'static str,
    /// Extra `Connect` calls needed before the GATT table had the control service.
    pub reconnects: u32,
}

pub type Result<T, E = String> = std::result::Result<T, E>;

fn err<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// Scans until an i5 shows up, by manufacturer prefix, else by the paired address.
async fn find_i5(adapter: &Adapter, scan_for: Duration) -> Result<(Peripheral, &'static str)> {
    adapter.start_scan(ScanFilter::default()).await.map_err(err("start_scan"))?;
    let deadline = Instant::now() + scan_for;
    let mut by_address: Option<Peripheral> = None;
    let mut found: Option<Peripheral> = None;
    while found.is_none() && Instant::now() < deadline {
        for p in adapter.peripherals().await.map_err(err("peripherals"))? {
            let Ok(Some(props)) = p.properties().await else { continue };
            let entries: Vec<(u16, &[u8])> = props
                .manufacturer_data
                .iter()
                .map(|(id, data)| (*id, data.as_slice()))
                .collect();
            if rose_proto::adv::manufacturer_hex(&entries).starts_with(i5::ADV_PREFIX) {
                found = Some(p);
                break;
            }
            if props.address.to_string().eq_ignore_ascii_case(i5::FALLBACK_ADDRESS) {
                by_address = Some(p);
            }
        }
        if found.is_none() {
            sleep(Duration::from_millis(300)).await;
        }
    }
    let _ = adapter.stop_scan().await;
    match (found, by_address) {
        (Some(p), _) => Ok((p, "advertisement")),
        (None, Some(p)) => Ok((p, "paired-cache")),
        (None, None) => Err(format!(
            "no i5 seen in {scan_for:?} (no manufacturer prefix {} and no paired {} cached): take the earbuds out of the case",
            i5::ADV_PREFIX,
            i5::FALLBACK_ADDRESS
        )),
    }
}

fn control_characteristics(p: &Peripheral) -> Option<(Characteristic, Characteristic)> {
    let service = Uuid::parse_str(i5::SERVICE_UUID).unwrap();
    let write = Uuid::parse_str(i5::WRITE_UUID).unwrap();
    let notify = Uuid::parse_str(i5::NOTIFY_UUID).unwrap();
    let chars = p.characteristics();
    let pick = |uuid| chars.iter().find(|c| c.uuid == uuid && c.service_uuid == service).cloned();
    Some((pick(write)?, pick(notify)?))
}

/// Connects (again, while the control service is missing) and returns `(write, notify)`.
async fn connect_and_bind(p: &Peripheral, reconnects: &mut u32) -> Result<(Characteristic, Characteristic)> {
    for attempt in 0..4 {
        if attempt == 0 && p.is_connected().await.unwrap_or(false) {
            // already linked (Classic): fall through to discovery, the loop connects again if empty
        } else {
            if attempt > 0 {
                *reconnects += 1;
            }
            timeout(Duration::from_secs(30), p.connect())
                .await
                .map_err(|_| "connect timed out after 30s".to_string())?
                .map_err(err("connect"))?;
        }
        // GATT objects can be published after Connect returns.
        for _ in 0..20 {
            p.discover_services().await.map_err(err("discover_services"))?;
            if let Some(pair) = control_characteristics(p) {
                return Ok(pair);
            }
            sleep(Duration::from_millis(100)).await;
        }
    }
    let services: Vec<String> = p.services().iter().map(|s| s.uuid.to_string()).collect();
    Err(format!("control service {} not found; GATT services: {services:?}", i5::SERVICE_UUID))
}

fn write_type(c: &Characteristic) -> WriteType {
    if c.properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    }
}

/// Waits for a `0101` frame; other notifications are ignored (the query answers with exactly one).
async fn wait_battery(
    stream: &mut (impl futures_util::Stream<Item = btleplug::api::ValueNotification> + Unpin),
    within: Duration,
) -> Result<Vec<u8>> {
    let deadline = Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match timeout(left, stream.next()).await {
            Err(_) => return Err(format!("no 0101 notification within {within:?}")),
            Ok(None) => return Err("notification stream ended".into()),
            Ok(Some(n)) => match i5::parse_battery(&n.value) {
                Ok(_) => return Ok(n.value),
                Err(FrameError::OtherTag(_)) => continue,
                Err(e) => return Err(format!("malformed 0101 frame {:02x?}: {e:?}", n.value)),
            },
        }
    }
}

/// Reads the i5 battery. `scan_for` bounds discovery only.
pub async fn read_battery(scan_for: Duration) -> Result<Reading> {
    let manager = Manager::new().await.map_err(err("bluetooth manager"))?;
    let adapter = manager
        .adapters()
        .await
        .map_err(err("adapters"))?
        .into_iter()
        .next()
        .ok_or("no bluetooth adapter")?;

    let (p, found_via) = find_i5(&adapter, scan_for).await?;
    let props = p.properties().await.ok().flatten();
    let address = props.as_ref().map(|x| x.address.to_string()).unwrap_or_default();
    let name = props.and_then(|x| x.local_name);

    let mut reconnects = 0;
    let result = query(&p, &mut reconnects).await;
    // Disconnect twice: the first request can leave the other bearer connected.
    for _ in 0..2 {
        let _ = timeout(Duration::from_secs(10), p.disconnect()).await;
    }
    let raw = result.map_err(|e| format!("{address} (found via {found_via}): {e}"))?;
    let battery = i5::parse_battery(&raw).map_err(|e| format!("{e:?}"))?;
    Ok(Reading {
        battery,
        raw_hex: raw.iter().map(|b| format!("{b:02x}")).collect(),
        address,
        name,
        found_via,
        reconnects,
    })
}

async fn query(p: &Peripheral, reconnects: &mut u32) -> Result<Vec<u8>> {
    let mut last = String::new();
    // Second round = reconnect + rebind after NotConnected on the first write.
    for round in 0..2 {
        if round > 0 {
            *reconnects += 1;
            let _ = timeout(Duration::from_secs(10), p.disconnect()).await;
            sleep(Duration::from_millis(500)).await;
        }
        let (write, notify) = connect_and_bind(p, reconnects).await?;
        // Subscribe, and take the stream before writing so no reply is missed.
        if let Err(e) = p.subscribe(&notify).await {
            last = format!("subscribe: {e}");
            continue;
        }
        let mut stream = p.notifications().await.map_err(err("notifications"))?;
        if let Err(e) = p.write(&write, &i5::GET_INFO, write_type(&write)).await {
            last = format!("write getInfo: {e}");
            continue;
        }
        let out = wait_battery(&mut stream, Duration::from_secs(5)).await;
        let _ = p.unsubscribe(&notify).await;
        return out;
    }
    Err(last)
}

/// For the example binary: a one-line summary.
pub fn describe(r: &Reading) -> String {
    let side = |v: Option<u8>| v.map_or("-".to_string(), |n| format!("{n}%"));
    let mut by: HashMap<&str, String> = HashMap::new();
    by.insert("left", side(r.battery.left));
    by.insert("right", side(r.battery.right));
    by.insert("case", side(r.battery.case));
    format!("L {} R {} case {}", by["left"], by["right"], by["case"])
}
