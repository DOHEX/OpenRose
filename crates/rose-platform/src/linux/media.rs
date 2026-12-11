//! Media around an audio-link move: pausing playback over MPRIS before the
//! link is released, so the sound server does not move a playing stream to
//! the speakers; and making the headphone this host's default output once
//! the link is up, since a default output the user picked earlier (PipeWire
//! `default.configured.audio.sink`) keeps winning over a new Bluetooth sink.

use std::process::Command;
use std::time::{Duration, Instant};

use dbus::nonblock::Proxy;
use dbus::nonblock::stdintf::org_freedesktop_dbus::Properties;

use super::bus;

const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PREFIX: &str = "org.mpris.MediaPlayer2.";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);

/// Pauses every MPRIS player that reports `Playing`, returns how many were
/// paused. A player that fails to answer is skipped.
pub(super) async fn pause_playback() -> Result<usize, String> {
    let conn = bus::SESSION.get()?;
    let bus = Proxy::new("org.freedesktop.DBus", "/org/freedesktop/DBus", CALL_TIMEOUT, &*conn);
    let (names,): (Vec<String>,) = bus
        .method_call("org.freedesktop.DBus", "ListNames", ())
        .await
        .map_err(|e| format!("ListNames: {e}"))?;
    let mut paused = 0;
    for name in names.iter().filter(|n| n.starts_with(PREFIX)) {
        let player = Proxy::new(name.as_str(), "/org/mpris/MediaPlayer2", CALL_TIMEOUT, &*conn);
        let playing =
            player.get::<String>(PLAYER, "PlaybackStatus").await.is_ok_and(|s| s == "Playing");
        if playing && player.method_call::<(), _, _, _>(PLAYER, "Pause", ()).await.is_ok() {
            paused += 1;
        }
    }
    Ok(paused)
}

const SINK_WAIT: Duration = Duration::from_secs(5);

/// Every PipeWire object's `info.props` paired with its id, from `pw-dump`.
fn pw_props() -> Result<Vec<(Option<u64>, serde_json::Value)>, String> {
    let out = Command::new("pw-dump").output().map_err(|e| format!("pw-dump: {e}"))?;
    if !out.status.success() {
        return Err(format!("pw-dump: {}", out.status));
    }
    let objects: Vec<serde_json::Value> =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("pw-dump: {e}"))?;
    Ok(objects
        .into_iter()
        .filter_map(|mut o| {
            Some((
                o.get("id").and_then(serde_json::Value::as_u64),
                o.pointer_mut("/info/props")?.take(),
            ))
        })
        .collect())
}

/// The `media.class` of a PipeWire node of the Bluetooth device `address`.
fn bluez_class<'a>(props: &'a serde_json::Value, address: &str) -> Option<&'a str> {
    let same = props.get("api.bluez5.address")?.as_str()?.eq_ignore_ascii_case(address);
    if same { props.get("media.class")?.as_str() } else { None }
}

/// The PipeWire node id of the A2DP sink for `address`.
fn bluez_sink(address: &str) -> Result<Option<u64>, String> {
    Ok(pw_props()?
        .into_iter()
        .find_map(|(id, props)| (bluez_class(&props, address)? == "Audio/Sink").then_some(id?)))
}

/// Waits for the headphone's sink to appear and makes it the default output
/// (`wpctl set-default`, the same as picking it in the sound settings).
/// Returns false when no sink appeared within the wait.
fn route(address: &str) -> Result<bool, String> {
    let deadline = Instant::now() + SINK_WAIT;
    let id = loop {
        if let Some(id) = bluez_sink(address)? {
            break id;
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let status = Command::new("wpctl")
        .args(["set-default", &id.to_string()])
        .status()
        .map_err(|e| format!("wpctl: {e}"))?;
    if status.success() { Ok(true) } else { Err(format!("wpctl set-default {id}: {status}")) }
}

pub(super) async fn route_output(address: &str) -> Result<bool, String> {
    let address = address.to_owned();
    tokio::task::spawn_blocking(move || route(&address)).await.map_err(|e| format!("route: {e}"))?
}

/// Whether PipeWire currently has any Bluetooth audio node (A2DP sink or HFP/HSP
/// duplex/source/sink) for `address`. Used when BlueZ reports `Bearer.BREDR1`
/// connected without A2DP objects, distinguishing HFP-only from pure SPP.
fn bluez_audio_node_exists(address: &str) -> Result<bool, String> {
    Ok(pw_props()?
        .iter()
        .any(|(_, props)| bluez_class(props, address).is_some_and(|c| c.starts_with("Audio/"))))
}

pub(super) async fn has_bluez_audio_node(address: &str) -> Result<bool, String> {
    let address = address.to_owned();
    tokio::task::spawn_blocking(move || bluez_audio_node_exists(&address))
        .await
        .map_err(|e| format!("audio node: {e}"))?
}
