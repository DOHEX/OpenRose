//! The process's D-Bus connections (dbus-tokio, opened on first use and shared
//! by every caller) and the BlueZ object lookups [`super::bearer`] and
//! [`super::spp`] share.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dbus::Path;
use dbus::arg::{PropMap, ReadAll, prop_cast};
use dbus::channel::{BusType, MatchingReceiver, Sender};
use dbus::message::{MatchRule, Message};
use dbus::nonblock::stdintf::org_freedesktop_dbus::ObjectManager;
use dbus::nonblock::{MsgMatch, Proxy, SyncConnection};
use futures_util::Stream;

pub(super) const BLUEZ: &str = "org.bluez";
pub(super) const DEVICE: &str = "org.bluez.Device1";

/// One shared connection to a bus.
pub(super) struct Bus {
    kind: BusType,
    name: &'static str,
    /// Runs once a lost connection has been forgotten.
    lost: fn(),
    conn: Mutex<Option<Arc<SyncConnection>>>,
}

pub(super) static SYSTEM: Bus = Bus {
    kind: BusType::System,
    name: "system bus",
    lost: super::spp::bus_lost,
    conn: Mutex::new(None),
};
pub(super) static SESSION: Bus =
    Bus { kind: BusType::Session, name: "session bus", lost: || {}, conn: Mutex::new(None) };

impl Bus {
    /// The shared connection, opened on first use; its I/O runs as a task on
    /// the caller's Tokio runtime. A lost connection (the bus went away, or
    /// that runtime shut down) is forgotten and opened again on the next call.
    pub(super) fn get(&'static self) -> Result<Arc<SyncConnection>, String> {
        let mut slot = self.conn.lock().unwrap();
        if let Some(conn) = slot.as_ref() {
            return Ok(conn.clone());
        }
        let (resource, conn) = dbus_tokio::connection::new::<SyncConnection>(self.kind)
            .map_err(|e| format!("{}: {e}", self.name))?;
        // Watches may overlap (every BlueZ `PropertiesChanged`, and one device's):
        // each matching rule gets the signal, not only the first.
        conn.set_signal_match_mode(true);
        *slot = Some(conn.clone());
        let lost = Lost { bus: self, conn: conn.clone() };
        tokio::spawn(async move {
            let _lost = lost;
            let _ = resource.await;
        });
        Ok(conn)
    }
}

/// Forgets its connection when the I/O task ends or is dropped.
struct Lost {
    bus: &'static Bus,
    conn: Arc<SyncConnection>,
}

impl Drop for Lost {
    fn drop(&mut self) {
        let mut slot = self.bus.conn.lock().unwrap();
        if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, &self.conn)) {
            *slot = None;
            drop(slot);
            (self.bus.lost)();
        }
    }
}

/// A signal match on a shared connection; dropping it removes the match.
pub(super) struct Subscription {
    conn: Arc<SyncConnection>,
    /// The match's callback feeds the stream only while this is alive.
    matched: MsgMatch,
    rule: String,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // The callback may already be gone (its stream was dropped first and a
        // signal arrived); the bus-side rule still needs removing.
        self.conn.stop_receive(self.matched.token());
        // Fire and forget, so dropping needs no runtime.
        let mut msg = Message::method_call(
            &"org.freedesktop.DBus".into(),
            &"/org/freedesktop/DBus".into(),
            &"org.freedesktop.DBus".into(),
            &"RemoveMatch".into(),
        )
        .append1(&self.rule);
        msg.set_no_reply(true);
        let _ = self.conn.send(msg);
    }
}

/// Subscribes to signals matching `rule`, parsed as `T`; signals that do not
/// parse are skipped.
pub(super) async fn subscribe<T: ReadAll + Send + 'static>(
    conn: &Arc<SyncConnection>,
    rule: MatchRule<'static>,
) -> Result<(Subscription, impl Stream<Item = (Message, T)> + Send + Unpin + use<T>), String> {
    let match_str = rule.match_str();
    let (matched, stream) =
        conn.add_match(rule).await.map_err(|e| format!("AddMatch: {e}"))?.stream();
    Ok((Subscription { conn: conn.clone(), matched, rule: match_str }, stream))
}

pub(super) type Objects = HashMap<Path<'static>, HashMap<String, PropMap>>;

/// BlueZ's object tree (`ObjectManager.GetManagedObjects`).
pub(super) async fn objects(
    conn: &SyncConnection,
    timeout: Duration,
) -> Result<Objects, dbus::Error> {
    Proxy::new(BLUEZ, "/", timeout, conn).get_managed_objects().await
}

/// The device object of `address` in `objects`: its path and interfaces.
pub(super) fn device<'a>(
    objects: &'a Objects,
    address: &str,
) -> Option<(&'a Path<'static>, &'a HashMap<String, PropMap>)> {
    objects.iter().find(|(_, ifaces)| {
        ifaces
            .get(DEVICE)
            .and_then(|d| prop_cast::<String>(d, "Address"))
            .is_some_and(|a| a.eq_ignore_ascii_case(address))
    })
}

/// `AA:BB:CC:DD:EE:FF` from a device or child object path
/// (`/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF[/sep1/fd0]`).
pub(super) fn path_address(path: &str) -> Option<String> {
    let dev = path.split('/').find_map(|seg| seg.strip_prefix("dev_"))?;
    (dev.len() == 17).then(|| dev.replace('_', ":").to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_address_parsing() {
        assert_eq!(
            path_address("/org/bluez/hci0/dev_D1_02_03_04_14_87"),
            Some("D1:02:03:04:14:87".into())
        );
        assert_eq!(
            path_address("/org/bluez/hci0/dev_d1_02_03_04_14_87/sep1/fd0"),
            Some("D1:02:03:04:14:87".into())
        );
        assert_eq!(path_address("/org/bluez/hci0"), None);
    }
}
