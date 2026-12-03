//! Per-bearer links through BlueZ's `org.bluez.Bearer.LE1` and
//! `org.bluez.Bearer.BREDR1` (BlueZ 5.81+).
//!
//! `Device1.Connect` on a dual-mode headphone also brings up the Classic
//! audio profiles: the earbuds announce "connected" each time, the audio
//! route can move to this host, and the Classic and LE links fight (BlueZ logs
//! "Device is already marked as connected" / "No matching connection").
//! Control only needs GATT, so the LE bearer is connected and disconnected on
//! its own and the user's audio link is left alone. The reverse holds for
//! handoff: the audio link (BR/EDR: A2DP, HFP) moves between hosts while a
//! control connection on LE is left to the session.

use std::time::{Duration, Instant};

use dbus::Path;
use dbus::arg::{PropMap, prop_cast};
use dbus::blocking::Connection;
use dbus::blocking::stdintf::org_freedesktop_dbus::{
    ObjectManager, Properties, PropertiesPropertiesChanged,
};
use dbus::message::MatchRule;

const BLUEZ: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy)]
pub(super) enum Bearer {
    Le,
    BrEdr,
}

impl Bearer {
    fn interface(self) -> &'static str {
        match self {
            Self::Le => "org.bluez.Bearer.LE1",
            Self::BrEdr => "org.bluez.Bearer.BREDR1",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Le => Self::BrEdr,
            Self::BrEdr => Self::Le,
        }
    }
}

/// Outcome of a bearer call.
pub(super) enum Outcome<T = ()> {
    Done(T),
    /// This BlueZ has no interface for the bearer; the caller falls back.
    Unsupported,
}

/// Calls `changed` with the address of every device whose Classic link
/// (`Bearer.BREDR1.Connected`, or `Device1.Connected` on BlueZ without
/// per-bearer interfaces) changes, from a thread of its own, until `changed`
/// returns false.
pub(super) fn watch_classic(changed: impl Fn(String) -> bool + Send + 'static) -> Result<(), String> {
    let conn = system()?;
    std::thread::Builder::new()
        .name("bluez-classic-watch".into())
        .spawn(move || {
            let rule = MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged")
                .with_sender(BLUEZ);
            let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
            let flag = running.clone();
            let added = conn.add_match(rule, move |s: PropertiesPropertiesChanged, _, msg| {
                let relevant = (s.interface_name == Bearer::BrEdr.interface()
                    || s.interface_name == DEVICE)
                    && s.changed_properties.contains_key("Connected");
                if let (true, Some(address)) = (relevant, msg.path().and_then(|p| address_of(&p)))
                    && !changed(address)
                {
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                true
            });
            if added.is_err() {
                return;
            }
            while running.load(std::sync::atomic::Ordering::SeqCst) {
                if conn.process(Duration::from_secs(1)).is_err() {
                    return;
                }
            }
        })
        .map(|_| ())
        .map_err(|e| format!("watch thread: {e}"))
}

/// `AA:BB:CC:DD:EE:FF` from a device object path (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`).
fn address_of(path: &Path) -> Option<String> {
    let dev = path.rsplit('/').next()?.strip_prefix("dev_")?;
    (dev.len() == 17).then(|| dev.replace('_', ":"))
}

/// The device object path for `address`, and whether it exposes `bearer`'s interface.
fn device(
    conn: &Connection,
    address: &str,
    bearer: Bearer,
) -> Result<Option<(Path<'static>, bool)>, String> {
    let root = conn.with_proxy(BLUEZ, "/", CALL_TIMEOUT);
    let objects = root.get_managed_objects().map_err(|e| e.to_string())?;
    for (path, ifaces) in objects {
        let Some(props) = ifaces.get(DEVICE) else {
            continue;
        };
        let matches = prop_cast::<String>(props as &PropMap, "Address")
            .is_some_and(|a| a.eq_ignore_ascii_case(address));
        if matches {
            return Ok(Some((path, ifaces.contains_key(bearer.interface()))));
        }
    }
    Ok(None)
}

fn device_path(
    conn: &Connection,
    address: &str,
    bearer: Bearer,
) -> Result<(Path<'static>, bool), String> {
    device(conn, address, bearer)?.ok_or_else(|| format!("BlueZ has no device {address}"))
}

fn system() -> Result<Connection, String> {
    Connection::new_system().map_err(|e| format!("system bus: {e}"))
}

/// Serializes temporary `Device1.Trusted = false` toggles across concurrent
/// bearer disconnects so one caller cannot read the other's temporary `false`
/// and skip restoring `true`.
static TRUST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn call(bearer: Bearer, address: &str, method: &'static str) -> Result<Outcome, String> {
    let conn = system()?;
    let (path, has) = device_path(&conn, address, bearer)?;
    if !has {
        return Ok(Outcome::Unsupported);
    }
    let iface = bearer.interface();
    let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
    match proxy.method_call::<(), _, _, _>(iface, method, ()) {
        Ok(()) => Ok(Outcome::Done(())),
        // Connect on a link that is up, Disconnect on one that is down.
        Err(e)
            if matches!(
                e.name(),
                Some("org.bluez.Error.AlreadyConnected" | "org.bluez.Error.NotConnected")
            ) =>
        {
            Ok(Outcome::Done(()))
        }
        Err(e) => Err(format!("{iface}.{method}: {}", e.message().unwrap_or("failed"))),
    }
}

fn bearer_connected(conn: &Connection, path: &Path<'_>, bearer: Bearer) -> bool {
    conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT)
        .get::<bool>(bearer.interface(), "Connected")
        .unwrap_or(false)
}

fn any_connected(conn: &Connection, path: &Path<'_>) -> bool {
    conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT)
        .get::<bool>(DEVICE, "Connected")
        .unwrap_or(false)
}

/// Calls `Device1.Disconnect` while `Device1.Trusted` is temporarily `false`,
/// then restores `Trusted`.
///
/// BlueZ 5.88+ defaults dual-mode devices to `PreferredBearer=last-used`:
/// connecting LE after Classic marks LE as last-used and adds the device to
/// the kernel LE auto-connect list (`MGMT_OP_ADD_DEVICE`).
/// `Bearer.LE1.Disconnect` does not clear that flag in 5.88, and BlueZ's
/// `device_pause_auto_connect` skips `Trusted` devices; only
/// `Device1.Disconnect` while untrusted calls `device_set_auto_connect(FALSE)`
/// (`MGMT_OP_REMOVE_DEVICE`). When neither bearer is connected, it still clears
/// auto-connect and replies immediately.
fn device_disconnect_no_auto_connect(conn: &Connection, path: &Path<'_>) -> Result<(), String> {
    let _guard = TRUST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let proxy = conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT);
    let was_trusted = proxy.get::<bool>(DEVICE, "Trusted").unwrap_or(false);

    struct RestoreTrusted<'a> {
        proxy: dbus::blocking::Proxy<'a, &'a Connection>,
        restore: bool,
    }
    impl Drop for RestoreTrusted<'_> {
        fn drop(&mut self) {
            if self.restore {
                let _ = self.proxy.set(DEVICE, "Trusted", true);
            }
        }
    }

    let mut restore =
        RestoreTrusted { proxy: conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT), restore: false };
    if was_trusted && proxy.set(DEVICE, "Trusted", false).is_ok() {
        restore.restore = true;
    }

    let res = match proxy.method_call::<(), _, _, _>(DEVICE, "Disconnect", ()) {
        Ok(()) => Ok(()),
        Err(e) if e.name() == Some("org.bluez.Error.NotConnected") => Ok(()),
        Err(e) => Err(format!("{DEVICE}.Disconnect: {}", e.message().unwrap_or("failed"))),
    };
    drop(restore);
    res
}

fn disconnect_inner(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    let conn = system()?;
    let (path, has) = device_path(&conn, address, bearer)?;
    if !has {
        return Ok(Outcome::Unsupported);
    }
    // When the other bearer is already down, tearing down this bearer leaves
    // the device disconnected: use `Device1.Disconnect` (temporarily
    // untrusted) so BlueZ removes it from the kernel LE auto-connect list
    // before the link drops.
    if !bearer_connected(&conn, &path, bearer.other()) {
        device_disconnect_no_auto_connect(&conn, &path)?;
        return Ok(Outcome::Done(()));
    }

    let iface = bearer.interface();
    let proxy = conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT);
    match proxy.method_call::<(), _, _, _>(iface, "Disconnect", ()) {
        Ok(()) => {}
        Err(e) if e.name() == Some("org.bluez.Error.NotConnected") => {}
        Err(e) => return Err(format!("{iface}.Disconnect: {}", e.message().unwrap_or("failed"))),
    }

    // If the other bearer also went down while we were disconnecting (e.g.
    // handoff releases Classic and LE in parallel), clear LE auto-connect now
    // that neither bearer is up.
    if !any_connected(&conn, &path) {
        let _ = device_disconnect_no_auto_connect(&conn, &path);
    }
    Ok(Outcome::Done(()))
}

async fn blocking<T: Send + 'static>(
    what: &'static str,
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| format!("{what}: {e}"))?
}

async fn run(bearer: Bearer, address: &str, method: &'static str) -> Result<Outcome, String> {
    let address = address.to_owned();
    blocking(method, move || call(bearer, &address, method)).await
}

/// Connects `bearer`. For LE, returns once BlueZ has attached its GATT client
/// (`Device1.ServicesResolved`): `Connect` returns as soon as the link is up;
/// with a cached GATT database the characteristics are visible at once, but a
/// write before `ServicesResolved` fails with `Not connected` (seen on the i5
/// whenever the LE link was not already up). For BR/EDR, BlueZ connects every
/// auto-connectable Classic profile (A2DP, HFP) before returning.
pub(super) async fn connect(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    if let Outcome::Unsupported = run(bearer, address, "Connect").await? {
        return Ok(Outcome::Unsupported);
    }
    if let Bearer::Le = bearer {
        let address = address.to_owned();
        blocking("ServicesResolved", move || wait_resolved(&address)).await?;
    }
    Ok(Outcome::Done(()))
}

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

fn wait_resolved(address: &str) -> Result<(), String> {
    let conn = system()?;
    let (path, _) = device_path(&conn, address, Bearer::Le)?;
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

pub(super) async fn disconnect(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    let address = address.to_owned();
    blocking("Disconnect", move || disconnect_inner(bearer, &address)).await
}

/// Whether `bearer` is connected. An address BlueZ does not know is not
/// connected.
pub(super) async fn connected(bearer: Bearer, address: &str) -> Result<Outcome<bool>, String> {
    let address = address.to_owned();
    blocking("Connected", move || {
        let conn = system()?;
        let Some((path, has)) = device(&conn, &address, bearer)? else {
            return Ok(Outcome::Done(false));
        };
        if !has {
            return Ok(Outcome::Unsupported);
        }
        let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
        let up: bool = proxy.get(bearer.interface(), "Connected").map_err(|e| e.to_string())?;
        Ok(Outcome::Done(up))
    })
    .await
}

/// `Device1.Connect` / `Disconnect`, for BlueZ without per-bearer interfaces.
pub(super) async fn device_call(address: &str, method: &'static str) -> Result<(), String> {
    let address = address.to_owned();
    blocking(method, move || {
        let conn = system()?;
        let (path, _) = device_path(&conn, &address, Bearer::BrEdr)?;
        if method == "Disconnect" {
            return device_disconnect_no_auto_connect(&conn, &path);
        }
        let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
        proxy
            .method_call::<(), _, _, _>(DEVICE, method, ())
            .map_err(|e| format!("{DEVICE}.{method}: {}", e.message().unwrap_or("failed")))
    })
    .await
}

/// `Device1.Connected`: any bearer. Fallback for [`connected`].
pub(super) async fn device_connected(address: &str) -> Result<bool, String> {
    let address = address.to_owned();
    blocking("Connected", move || {
        let conn = system()?;
        let Some((path, _)) = device(&conn, &address, Bearer::BrEdr)? else {
            return Ok(false);
        };
        conn.with_proxy(BLUEZ, path, CALL_TIMEOUT)
            .get(DEVICE, "Connected")
            .map_err(|e| e.to_string())
    })
    .await
}
