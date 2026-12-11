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

use std::sync::Arc;
use std::time::Duration;

use dbus::Path;
use dbus::arg::prop_cast;
use dbus::message::{MatchRule, Message};
use dbus::nonblock::stdintf::org_freedesktop_dbus::{
    ObjectManagerInterfacesAdded, ObjectManagerInterfacesRemoved, Properties,
    PropertiesPropertiesChanged,
};
use dbus::nonblock::{Proxy, SyncConnection};
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use tokio::time::{Instant, sleep, timeout_at};

use super::bus::{self, BLUEZ, DEVICE};

const MEDIA_CONTROL: &str = "org.bluez.MediaControl1";
const MEDIA_TRANSPORT: &str = "org.bluez.MediaTransport1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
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
/// `Bearer.BREDR1.Connected`, or `Device1.Connected`) changes, from a task of
/// its own, until `changed` returns false.
pub(super) fn watch_classic(
    changed: impl Fn(String) -> bool + Send + 'static,
) -> Result<(), String> {
    let conn = bus::SYSTEM.get()?;
    tokio::spawn(async move {
        let signal = |iface, member| MatchRule::new_signal(iface, member).with_sender(BLUEZ);
        let Ok((_props, props)) = bus::subscribe::<PropertiesPropertiesChanged>(
            &conn,
            signal(PROPERTIES, "PropertiesChanged"),
        )
        .await
        else {
            return;
        };
        let props = props.map(|(msg, s): (Message, PropertiesPropertiesChanged)| {
            let relevant = (s.interface_name == Bearer::BrEdr.interface()
                || s.interface_name == MEDIA_CONTROL
                || s.interface_name == DEVICE)
                && s.changed_properties.contains_key("Connected");
            msg.path().filter(|_| relevant).and_then(|p| bus::path_address(&p))
        });
        let added = bus::subscribe::<ObjectManagerInterfacesAdded>(
            &conn,
            signal(OBJECT_MANAGER, "InterfacesAdded"),
        )
        .await;
        let removed = bus::subscribe::<ObjectManagerInterfacesRemoved>(
            &conn,
            signal(OBJECT_MANAGER, "InterfacesRemoved"),
        )
        .await;
        // A transport watch that could not be set up leaves the others running.
        let (_added, added): (_, BoxStream<'_, Option<String>>) = match added {
            Ok((sub, s)) => (
                Some(sub),
                s.map(|(_, s): (Message, ObjectManagerInterfacesAdded)| {
                    s.interfaces
                        .contains_key(MEDIA_TRANSPORT)
                        .then(|| bus::path_address(&s.object))
                        .flatten()
                })
                .boxed(),
            ),
            Err(_) => (None, stream::empty().boxed()),
        };
        let (_removed, removed): (_, BoxStream<'_, Option<String>>) = match removed {
            Ok((sub, s)) => (
                Some(sub),
                s.map(|(_, s): (Message, ObjectManagerInterfacesRemoved)| {
                    s.interfaces
                        .iter()
                        .any(|i| i == MEDIA_TRANSPORT)
                        .then(|| bus::path_address(&s.object))
                        .flatten()
                })
                .boxed(),
            ),
            Err(_) => (None, stream::empty().boxed()),
        };
        let mut changes = stream::select_all([props.boxed(), added, removed]);
        while let Some(change) = changes.next().await {
            if let Some(address) = change
                && !changed(address)
            {
                break;
            }
        }
    });
    Ok(())
}

fn proxy<'c>(conn: &'c SyncConnection, path: Path<'static>) -> Proxy<'static, &'c SyncConnection> {
    Proxy::new(BLUEZ, path, CALL_TIMEOUT, conn)
}

/// The device object path for `address`, and whether it exposes `bearer`'s interface.
async fn device_path(
    conn: &SyncConnection,
    address: &str,
    bearer: Bearer,
) -> Result<(Path<'static>, bool), String> {
    let objects = bus::objects(conn, CALL_TIMEOUT).await.map_err(|e| e.to_string())?;
    let (path, ifaces) =
        bus::device(&objects, address).ok_or_else(|| format!("BlueZ has no device {address}"))?;
    Ok((path.clone(), ifaces.contains_key(bearer.interface())))
}

/// Runs a BlueZ call sequence as a task of its own, so it completes even when
/// the caller times out: a disconnect cut short would leave `Trusted` false or
/// the LE auto-connect entry set.
async fn to_completion<T: Send + 'static>(
    what: &'static str,
    f: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    tokio::spawn(f).await.map_err(|e| format!("{what}: {e}"))?
}

fn is_already_connected(e: &dbus::Error) -> bool {
    e.name() == Some("org.bluez.Error.AlreadyConnected")
}

async fn connect_inner(bearer: Bearer, address: String) -> Result<Outcome, String> {
    let conn = bus::SYSTEM.get()?;
    let (path, has) = device_path(&conn, &address, bearer).await?;
    if !has {
        return Ok(Outcome::Unsupported);
    }
    let iface = bearer.interface();
    let proxy = proxy(&conn, path);
    let Err(e) = proxy.method_call::<(), _, _, _>(iface, "Connect", ()).await else {
        return Ok(Outcome::Done(()));
    };
    if is_already_connected(&e) {
        return Ok(Outcome::Done(()));
    }
    // BlueZ 5.88 leaks `bearer->connect` when `Device1.Disconnect` cancels
    // an in-flight `Bearer.LE1.Connect` (`src/device.c:2082-2101`), causing
    // later `Bearer.LE1.Connect` calls to fail with `InProgress` forever.
    // When BR/EDR is already connected, `Device1.Connect` routes to LE
    // without checking `bearer->connect` (`src/device.c:2901-2909`), and a
    // successful LE connection clears `bearer->connect` in `btd_bearer_connected`.
    let stuck = matches!(bearer, Bearer::Le)
        && e.name() == Some("org.bluez.Error.InProgress")
        && proxy.get::<bool>(Bearer::BrEdr.interface(), "Connected").await.unwrap_or(false);
    if !stuck {
        return Err(format!("{iface}.Connect: {}", e.message().unwrap_or("failed")));
    }
    match proxy.method_call::<(), _, _, _>(DEVICE, "Connect", ()).await {
        Ok(()) => Ok(Outcome::Done(())),
        Err(e2) if is_already_connected(&e2) => Ok(Outcome::Done(())),
        Err(e2) => Err(format!("{iface}.Connect: {}", e2.message().unwrap_or("failed"))),
    }
}

async fn any_connected(conn: &SyncConnection, path: &Path<'static>) -> bool {
    proxy(conn, path.clone()).get::<bool>(DEVICE, "Connected").await.unwrap_or(false)
}

/// Serializes temporary `Device1.Trusted = false` toggles across concurrent
/// bearer disconnects so one caller cannot read the other's temporary `false`
/// and skip restoring `true`.
static TRUST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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
async fn clear_auto_connect(conn: &SyncConnection, path: &Path<'static>) {
    sleep(AUTO_CONNECT_SETTLE).await;
    let _guard = TRUST_LOCK.lock().await;
    if any_connected(conn, path).await {
        return;
    }
    let proxy = proxy(conn, path.clone());
    let was_trusted = proxy.get::<bool>(DEVICE, "Trusted").await.unwrap_or(false);
    let untrusted = was_trusted && proxy.set(DEVICE, "Trusted", false).await.is_ok();
    let _ = proxy.method_call::<(), _, _, _>(DEVICE, "Disconnect", ()).await;
    if untrusted {
        let _ = proxy.set(DEVICE, "Trusted", true).await;
    }
}

async fn disconnect_inner(bearer: Bearer, address: String) -> Result<Outcome, String> {
    let conn = bus::SYSTEM.get()?;
    let (path, has) = device_path(&conn, &address, bearer).await?;
    if !has {
        return Ok(Outcome::Unsupported);
    }

    let iface = bearer.interface();
    let disconnected = match proxy(&conn, path.clone())
        .method_call::<(), _, _, _>(iface, "Disconnect", ())
        .await
    {
        Ok(()) => true,
        Err(e) if e.name() == Some("org.bluez.Error.NotConnected") => false,
        Err(e) => return Err(format!("{iface}.Disconnect: {}", e.message().unwrap_or("failed"))),
    };

    // Clear LE auto-connect only after the link is down and neither bearer is
    // connected, so `Trusted` is never `false` while an ACL is tearing down.
    if disconnected && !any_connected(&conn, &path).await {
        clear_auto_connect(&conn, &path).await;
    }
    Ok(Outcome::Done(()))
}

/// Connects `bearer`. For LE, returns once BlueZ has attached its GATT client
/// (`Device1.ServicesResolved`): `Connect` returns as soon as the link is up;
/// with a cached GATT database the characteristics are visible at once, but a
/// write before `ServicesResolved` fails with `Not connected` (seen on the i5
/// whenever the LE link was not already up). For BR/EDR, BlueZ connects every
/// auto-connectable Classic profile (A2DP, HFP) before returning.
pub(super) async fn connect(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    if let Outcome::Unsupported =
        to_completion("Connect", connect_inner(bearer, address.to_owned())).await?
    {
        return Ok(Outcome::Unsupported);
    }
    if let Bearer::Le = bearer {
        wait_resolved(address).await?;
    }
    Ok(Outcome::Done(()))
}

const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

async fn wait_resolved(address: &str) -> Result<(), String> {
    let conn = bus::SYSTEM.get()?;
    let (path, _) = device_path(&conn, address, Bearer::Le).await?;
    let deadline = Instant::now() + RESOLVE_TIMEOUT;
    // Watch before reading the current value, so a change in between is not missed.
    let rule = MatchRule::new_signal(PROPERTIES, "PropertiesChanged")
        .with_sender(BLUEZ)
        .with_path(path.clone());
    let (_sub, mut changes) = bus::subscribe::<PropertiesPropertiesChanged>(&conn, rule).await?;
    let resolved: bool =
        proxy(&conn, path).get(DEVICE, "ServicesResolved").await.map_err(|e| e.to_string())?;
    if resolved {
        return Ok(());
    }
    let resolves = async {
        while let Some((_, s)) = changes.next().await {
            if s.interface_name == DEVICE
                && prop_cast::<bool>(&s.changed_properties, "ServicesResolved") == Some(&true)
            {
                return true;
            }
        }
        false
    };
    match timeout_at(deadline, resolves).await {
        Ok(true) => Ok(()),
        _ => Err(format!("GATT services not resolved within {RESOLVE_TIMEOUT:?}")),
    }
}

pub(super) async fn disconnect(bearer: Bearer, address: &str) -> Result<Outcome, String> {
    to_completion("Disconnect", disconnect_inner(bearer, address.to_owned())).await
}

/// Checks BlueZ's managed objects for an active Classic audio profile of
/// `address`, distinguishing A2DP (`MediaControl1` / `MediaTransport1`) from a
/// bare BR/EDR bearer (which might only carry SPP or HFP).
pub(super) async fn audio_probe(address: &str) -> Result<AudioProbe, String> {
    let conn = bus::SYSTEM.get()?;
    let objects = bus::objects(&conn, CALL_TIMEOUT).await.map_err(|e| e.to_string())?;
    let Some((dev_path, ifaces)) = bus::device(&objects, address) else {
        return Ok(AudioProbe::Disconnected);
    };
    let connected =
        |iface: &str| ifaces.get(iface).and_then(|p| prop_cast::<bool>(p, "Connected")).copied();
    if connected(MEDIA_CONTROL).unwrap_or(false) {
        return Ok(AudioProbe::Connected);
    }
    let prefix = format!("{dev_path}/");
    let has_transport = objects
        .iter()
        .any(|(path, ifaces)| path.starts_with(&prefix) && ifaces.contains_key(MEDIA_TRANSPORT));
    if has_transport {
        return Ok(AudioProbe::Connected);
    }
    let bredr_up =
        connected(Bearer::BrEdr.interface()).unwrap_or_else(|| connected(DEVICE).unwrap_or(false));
    if bredr_up { Ok(AudioProbe::BrEdrOnly) } else { Ok(AudioProbe::Disconnected) }
}

/// `Device1.Connect` / `Disconnect`, for BlueZ without per-bearer interfaces.
pub(super) async fn device_call(address: &str, method: &'static str) -> Result<(), String> {
    let address = address.to_owned();
    to_completion(method, async move {
        let conn: Arc<SyncConnection> = bus::SYSTEM.get()?;
        let (path, _) = device_path(&conn, &address, Bearer::BrEdr).await?;
        proxy(&conn, path.clone())
            .method_call::<(), _, _, _>(DEVICE, method, ())
            .await
            .map_err(|e| format!("{DEVICE}.{method}: {}", e.message().unwrap_or("failed")))?;
        if method == "Disconnect" && !any_connected(&conn, &path).await {
            clear_auto_connect(&conn, &path).await;
        }
        Ok(())
    })
    .await
}
