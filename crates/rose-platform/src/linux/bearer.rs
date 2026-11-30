//! LE-only links through BlueZ's `org.bluez.Bearer.LE1` (BlueZ 5.81+).
//!
//! `Device1.Connect` on a dual-mode headphone also brings up the Classic
//! audio profiles: the earbuds announce "connected" each time, the audio
//! route can move to this host, and the Classic and LE links fight (BlueZ logs
//! "Device is already marked as connected" / "No matching connection").
//! Control only needs GATT, so the LE bearer is connected and disconnected on
//! its own and the user's audio link is left alone.

use std::time::{Duration, Instant};

use dbus::arg::{PropMap, prop_cast};
use dbus::blocking::Connection;
use dbus::blocking::stdintf::org_freedesktop_dbus::{ObjectManager, Properties};
use dbus::Path;

const BLUEZ: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const LE_BEARER: &str = "org.bluez.Bearer.LE1";
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Outcome of an LE bearer call.
pub(super) enum Le {
    Done,
    /// This BlueZ has no `Bearer.LE1` for the device; the caller falls back.
    Unsupported,
}

/// The device object path for `address`, and whether it exposes `Bearer.LE1`.
fn device(conn: &Connection, address: &str) -> Result<Option<(Path<'static>, bool)>, String> {
    let root = conn.with_proxy(BLUEZ, "/", CALL_TIMEOUT);
    let objects = root.get_managed_objects().map_err(|e| e.to_string())?;
    for (path, ifaces) in objects {
        let Some(props) = ifaces.get(DEVICE) else { continue };
        let matches = prop_cast::<String>(props as &PropMap, "Address")
            .is_some_and(|a| a.eq_ignore_ascii_case(address));
        if matches {
            return Ok(Some((path, ifaces.contains_key(LE_BEARER))));
        }
    }
    Ok(None)
}

fn call(address: String, method: &'static str) -> Result<Le, String> {
    let conn = Connection::new_system().map_err(|e| format!("system bus: {e}"))?;
    let Some((path, has_le)) = device(&conn, &address)? else {
        return Err(format!("BlueZ has no device {address}"));
    };
    if !has_le {
        return Ok(Le::Unsupported);
    }
    let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
    match proxy.method_call::<(), _, _, _>(LE_BEARER, method, ()) {
        Ok(()) => Ok(Le::Done),
        // Connect on an LE link that is up, Disconnect on one that is down.
        Err(e)
            if matches!(
                e.name(),
                Some("org.bluez.Error.AlreadyConnected" | "org.bluez.Error.NotConnected")
            ) =>
        {
            Ok(Le::Done)
        }
        Err(e) => Err(format!("{LE_BEARER}.{method}: {}", e.message().unwrap_or("failed"))),
    }
}

async fn run(address: &str, method: &'static str) -> Result<Le, String> {
    let address = address.to_owned();
    tokio::task::spawn_blocking(move || call(address, method))
        .await
        .map_err(|e| format!("{LE_BEARER}.{method}: {e}"))?
}

/// Connects the LE bearer and returns once BlueZ has attached its GATT client
/// (`Device1.ServicesResolved`). `Connect` returns as soon as the link is up;
/// with a cached GATT database the characteristics are visible at once, but a
/// write before `ServicesResolved` fails with `Not connected` (seen on the i5
/// whenever the LE link was not already up).
pub(super) async fn connect(address: &str) -> Result<Le, String> {
    match run(address, "Connect").await? {
        Le::Done => {}
        Le::Unsupported => return Ok(Le::Unsupported),
    }
    let address = address.to_owned();
    tokio::task::spawn_blocking(move || wait_resolved(&address))
        .await
        .map_err(|e| format!("ServicesResolved: {e}"))??;
    Ok(Le::Done)
}

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

fn wait_resolved(address: &str) -> Result<(), String> {
    let conn = Connection::new_system().map_err(|e| format!("system bus: {e}"))?;
    let Some((path, _)) = device(&conn, address)? else {
        return Err(format!("BlueZ has no device {address}"));
    };
    let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
    let deadline = Instant::now() + RESOLVE_TIMEOUT;
    loop {
        let resolved: bool = proxy.get(DEVICE, "ServicesResolved").map_err(|e| e.to_string())?;
        if resolved {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(format!("GATT services not resolved within {RESOLVE_TIMEOUT:?}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(super) async fn disconnect(address: &str) -> Result<Le, String> {
    run(address, "Disconnect").await
}
