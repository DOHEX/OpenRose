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
    ObjectManager, ObjectManagerInterfacesAdded, ObjectManagerInterfacesRemoved, Properties,
    PropertiesPropertiesChanged,
};
use dbus::message::MatchRule;

const BLUEZ: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const MEDIA_CONTROL: &str = "org.bluez.MediaControl1";
const MEDIA_TRANSPORT: &str = "org.bluez.MediaTransport1";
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
}

/// Outcome of a bearer call.
pub(super) enum Outcome<T = ()> {
    Done(T),
    /// This BlueZ has no interface for the bearer; the caller falls back.
    Unsupported,
}

/// Result of probing BlueZ for an active Classic audio link.
pub(super) enum AudioProbe {
    /// A2DP / MediaControl1 or MediaTransport1 is definitely up.
    Connected,
    /// BR/EDR is down (or device unknown); no Classic audio can be active.
    Disconnected,
    /// BR/EDR is connected without A2DP objects: could be HFP-only or SPP-only.
    BrEdrOnly,
}

/// Calls `changed` with the address of every device whose Classic audio link
/// (`MediaControl1.Connected`, `MediaTransport1` appearance/removal,
/// `Bearer.BREDR1.Connected`, or `Device1.Connected`) changes, from a thread of
/// its own, until `changed` returns false.
pub(super) fn watch_classic(
    changed: impl Fn(String) -> bool + Send + Sync + 'static,
) -> Result<(), String> {
    let conn = system()?;
    let changed = std::sync::Arc::new(changed);
    std::thread::Builder::new()
        .name("bluez-classic-watch".into())
        .spawn(move || {
            let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));

            let prop_rule =
                MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged")
                    .with_sender(BLUEZ);
            let flag = running.clone();
            let cb = changed.clone();
            let prop_added =
                conn.add_match(prop_rule, move |s: PropertiesPropertiesChanged, _, msg| {
                    let relevant = (s.interface_name == Bearer::BrEdr.interface()
                        || s.interface_name == MEDIA_CONTROL
                        || s.interface_name == DEVICE)
                        && s.changed_properties.contains_key("Connected");
                    if let (true, Some(address)) =
                        (relevant, msg.path().and_then(|p| address_of(&p)))
                        && !cb(address)
                    {
                        flag.store(false, std::sync::atomic::Ordering::SeqCst);
                    }
                    true
                });
            if prop_added.is_err() {
                return;
            }

            let added_rule =
                MatchRule::new_signal("org.freedesktop.DBus.ObjectManager", "InterfacesAdded")
                    .with_sender(BLUEZ);
            let flag = running.clone();
            let cb = changed.clone();
            let _ = conn.add_match(added_rule, move |s: ObjectManagerInterfacesAdded, _, _| {
                if s.interfaces.contains_key(MEDIA_TRANSPORT)
                    && let Some(address) = address_of(&s.object)
                    && !cb(address)
                {
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                true
            });

            let removed_rule =
                MatchRule::new_signal("org.freedesktop.DBus.ObjectManager", "InterfacesRemoved")
                    .with_sender(BLUEZ);
            let flag = running.clone();
            let cb = changed;
            let _ = conn.add_match(removed_rule, move |s: ObjectManagerInterfacesRemoved, _, _| {
                if s.interfaces.iter().any(|i| i == MEDIA_TRANSPORT)
                    && let Some(address) = address_of(&s.object)
                    && !cb(address)
                {
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                true
            });

            while running.load(std::sync::atomic::Ordering::SeqCst) {
                if conn.process(Duration::from_secs(1)).is_err() {
                    return;
                }
            }
        })
        .map(|_| ())
        .map_err(|e| format!("watch thread: {e}"))
}

/// `AA:BB:CC:DD:EE:FF` from a device or child object path
/// (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF[/sep1/fd0]`).
fn address_of(path: &Path) -> Option<String> {
    let dev = path.split('/').find_map(|seg| seg.strip_prefix("dev_"))?;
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

fn connect_inner(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    let conn = system()?;
    let (path, has) = device_path(&conn, address, bearer)?;
    if !has {
        return Ok(Outcome::Unsupported);
    }
    let iface = bearer.interface();
    let proxy = conn.with_proxy(BLUEZ, path, CALL_TIMEOUT);
    match proxy.method_call::<(), _, _, _>(iface, "Connect", ()) {
        Ok(()) => Ok(Outcome::Done(())),
        Err(e) if e.name() == Some("org.bluez.Error.AlreadyConnected") => Ok(Outcome::Done(())),
        // BlueZ 5.88 leaks `bearer->connect` when `Device1.Disconnect` cancels
        // an in-flight `Bearer.LE1.Connect` (`src/device.c:2082-2101`), causing
        // later `Bearer.LE1.Connect` calls to fail with `InProgress` forever.
        // When BR/EDR is already connected, `Device1.Connect` routes to LE
        // without checking `bearer->connect` (`src/device.c:2901-2909`), and a
        // successful LE connection clears `bearer->connect` in `btd_bearer_connected`.
        Err(e)
            if matches!(bearer, Bearer::Le)
                && e.name() == Some("org.bluez.Error.InProgress")
                && proxy.get::<bool>(Bearer::BrEdr.interface(), "Connected").unwrap_or(false) =>
        {
            match proxy.method_call::<(), _, _, _>(DEVICE, "Connect", ()) {
                Ok(()) => Ok(Outcome::Done(())),
                Err(e2) if e2.name() == Some("org.bluez.Error.AlreadyConnected") => {
                    Ok(Outcome::Done(()))
                }
                Err(e2) => Err(format!("{iface}.Connect: {}", e2.message().unwrap_or("failed"))),
            }
        }
        Err(e) => Err(format!("{iface}.Connect: {}", e.message().unwrap_or("failed"))),
    }
}

fn any_connected(conn: &Connection, path: &Path<'_>) -> bool {
    conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT)
        .get::<bool>(DEVICE, "Connected")
        .unwrap_or(false)
}

/// Delay after a bearer disconnect before temporarily untrusting the device.
///
/// `Bearer.LE1.Disconnect` replies on `MGMT_EV_DEVICE_DISCONNECTED`, while the
/// kernel's `MGMT_EV_CMD_COMPLETE(MGMT_OP_DISCONNECT)` arrives ~15 ms later and
/// runs `disconnect_complete` -> `dev_disconnected` -> `device_bonding_complete`
/// a second time (`src/adapter.c:9125`, `src/device.c:7556`). If `Trusted` is
/// `false` when that trailing event runs on an unpaired LE bearer, BlueZ marks
/// the paired device `temporary = true` and deletes its pairing. Waiting 250 ms
/// lets the trailing event finish while `Trusted` is still `true`, well before
/// kernel LE passive scanning auto-reconnects (~1.5–2 s).
const AUTO_CONNECT_SETTLE: Duration = Duration::from_millis(250);

/// Clears BlueZ's kernel LE auto-connect entry after all bearers are down.
///
/// BlueZ 5.88+ defaults dual-mode devices to `PreferredBearer=last-used`:
/// connecting LE after Classic marks LE as last-used and adds the device to
/// the kernel LE auto-connect list (`MGMT_OP_ADD_DEVICE`).
/// `Bearer.LE1.Disconnect` does not clear that flag in 5.88, and BlueZ's
/// `device_pause_auto_connect` skips `Trusted` devices; only
/// `Device1.Disconnect` while untrusted calls `device_set_auto_connect(FALSE)`
/// (`MGMT_OP_REMOVE_DEVICE`). Calling `Device1.Disconnect` once both bearers
/// are down and the trailing `disconnect_complete` event has settled clears
/// `auto_connect` without triggering `dev_disconnected` and replies immediately.
fn clear_auto_connect(conn: &Connection, path: &Path<'_>) {
    std::thread::sleep(AUTO_CONNECT_SETTLE);
    let _guard = TRUST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if any_connected(conn, path) {
        return;
    }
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

    let _ = proxy.method_call::<(), _, _, _>(DEVICE, "Disconnect", ());
    drop(restore);
}

fn disconnect_inner(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    let conn = system()?;
    let (path, has) = device_path(&conn, address, bearer)?;
    if !has {
        return Ok(Outcome::Unsupported);
    }

    let iface = bearer.interface();
    let proxy = conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT);
    let disconnected = match proxy.method_call::<(), _, _, _>(iface, "Disconnect", ()) {
        Ok(()) => true,
        Err(e) if e.name() == Some("org.bluez.Error.NotConnected") => false,
        Err(e) => return Err(format!("{iface}.Disconnect: {}", e.message().unwrap_or("failed"))),
    };

    // Clear LE auto-connect only after the link is down and neither bearer is
    // connected, so `Trusted` is never `false` while an ACL is tearing down.
    if disconnected && !any_connected(&conn, &path) {
        clear_auto_connect(&conn, &path);
    }
    Ok(Outcome::Done(()))
}

async fn blocking<T: Send + 'static>(
    what: &'static str,
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| format!("{what}: {e}"))?
}

/// Connects `bearer`. For LE, returns once BlueZ has attached its GATT client
/// (`Device1.ServicesResolved`): `Connect` returns as soon as the link is up;
/// with a cached GATT database the characteristics are visible at once, but a
/// write before `ServicesResolved` fails with `Not connected` (seen on the i5
/// whenever the LE link was not already up). For BR/EDR, BlueZ connects every
/// auto-connectable Classic profile (A2DP, HFP) before returning.
pub(super) async fn connect(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    let address_owned = address.to_owned();
    if let Outcome::Unsupported =
        blocking("Connect", move || connect_inner(bearer, &address_owned)).await?
    {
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

/// Checks BlueZ's managed objects for an active Classic audio profile of
/// `address`, distinguishing A2DP (`MediaControl1` / `MediaTransport1`) from a
/// bare BR/EDR bearer (which might only carry SPP or HFP).
pub(super) async fn audio_probe(address: &str) -> Result<AudioProbe, String> {
    let address = address.to_owned();
    blocking("AudioProbe", move || {
        let conn = system()?;
        let root = conn.with_proxy(BLUEZ, "/", CALL_TIMEOUT);
        let objects = root.get_managed_objects().map_err(|e| e.to_string())?;

        let mut device_path: Option<String> = None;
        let mut media_control_up = false;
        let mut bredr_up = false;

        for (path, ifaces) in &objects {
            let Some(props) = ifaces.get(DEVICE) else {
                continue;
            };
            let matches = prop_cast::<String>(props, "Address")
                .is_some_and(|a| a.eq_ignore_ascii_case(&address));
            if !matches {
                continue;
            }
            device_path = Some(path.to_string());
            media_control_up = ifaces
                .get(MEDIA_CONTROL)
                .and_then(|p| prop_cast::<bool>(p, "Connected"))
                .copied()
                .unwrap_or(false);
            bredr_up = ifaces
                .get(Bearer::BrEdr.interface())
                .and_then(|p| prop_cast::<bool>(p, "Connected"))
                .copied()
                .unwrap_or_else(|| {
                    prop_cast::<bool>(props, "Connected").copied().unwrap_or(false)
                });
            break;
        }

        let Some(dev_path) = device_path else {
            return Ok(AudioProbe::Disconnected);
        };
        if media_control_up {
            return Ok(AudioProbe::Connected);
        }
        let prefix = format!("{dev_path}/");
        let has_transport = objects
            .iter()
            .any(|(path, ifaces)| path.starts_with(&prefix) && ifaces.contains_key(MEDIA_TRANSPORT));
        if has_transport {
            return Ok(AudioProbe::Connected);
        }
        if bredr_up { Ok(AudioProbe::BrEdrOnly) } else { Ok(AudioProbe::Disconnected) }
    })
    .await
}

/// `Device1.Connect` / `Disconnect`, for BlueZ without per-bearer interfaces.
pub(super) async fn device_call(address: &str, method: &'static str) -> Result<(), String> {
    let address = address.to_owned();
    blocking(method, move || {
        let conn = system()?;
        let (path, _) = device_path(&conn, &address, Bearer::BrEdr)?;
        let proxy = conn.with_proxy(BLUEZ, path.clone(), CALL_TIMEOUT);
        proxy
            .method_call::<(), _, _, _>(DEVICE, method, ())
            .map_err(|e| format!("{DEVICE}.{method}: {}", e.message().unwrap_or("failed")))?;
        if method == "Disconnect" && !any_connected(&conn, &path) {
            clear_auto_connect(&conn, &path);
        }
        Ok(())
    })
    .await
}

