//! Handoff in the app (`docs/architecture.md` 7): the `rose-handoff` node on the hub's
//! runtime, its state in `handoff.json`, and the audio link it moves.
//!
//! The state file keeps this host's key, the group's roster and the headphone this host
//! connected last. Handoff starts once per process: on Android from the Java host at process
//! start (`filesDir`), so a host woken without a screen still answers claims; on the desktop
//! from the first surface (NSH's data directory).
//!
//! The control session follows the audio link (7.2): releasing ends this host's session
//! while the link goes down; acquiring starts it once the link is up. On Android the
//! system's presence events start and end it too; `Hub::connect_model` ignores a second
//! connect to the same device. What this host holds is published to the group whenever the
//! platform reports an audio link change (`Platform::audio_changes`), on every connect,
//! claim and release of OpenRose's own, and with the session's snapshot whenever the
//! session's state changes (7.4). Another member's command runs in this host's session
//! (`HubAudio::execute`); this host's commands for a headphone another member holds go to
//! it (`send`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use rose_handoff::net::{Bound, Net, Ticket, generate_secret};
use rose_handoff::{
    ClaimError, Claimed, Config, Event, Executed, GroupView, Headphone, Held, Host, ModelKey,
    PeerId, RemoteCommand, RemoteError, Roster, SessionView,
};
use rose_platform::DeviceId;
use rose_proto::ModelSpec;
use rose_proto::adv::{hex, unhex};
use rose_session::Mac;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::command::CommandArg;
use crate::hub::{WriteReport, hub};
use crate::names::{HandoffFailure, HandoffKind, WriteResult};
use crate::view::{
    HandoffEventView, HandoffInvite, HandoffView, HeadphoneView, PeerView, RemoteView, model_key,
};

const FILE: &str = "handoff.json";
/// The group protocol of `docs/architecture.md` 7.4. A file without it is from the first
/// protocol: its key is kept, its group is not.
const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    /// The ed25519 secret, hex: the host's identity, kept for good.
    secret: String,
    roster: Roster,
    /// The headphone this host connected last (its Classic MAC): the one a claim moves.
    headphone: Option<String>,
    /// Host-local mapping from Classic MAC to BLE control handle (e.g. CoreBluetooth UUID
    /// on macOS). Never synced into the group roster.
    #[serde(default)]
    control_ids: HashMap<String, String>,
}

struct Handoff {
    path: PathBuf,
    net: Net,
    node: rose_handoff::Handle,
    saved: Mutex<Saved>,
    claiming: AtomicBool,
    last: Mutex<Option<HandoffEventView>>,
    seq: AtomicU32,
    /// The headphone whose audio link this host holds, as the platform last said.
    holding: Mutex<Option<Mac>>,
    /// The member that held the claim target last, so that it shows as offline once its sync
    /// conversation ends (its held headphones end with it).
    last_holder: Mutex<Option<(Mac, PeerId)>>,
}

static HANDOFF: OnceLock<Handoff> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
/// A headphone the hub connected before handoff was running.
static EARLY: Mutex<Option<(DeviceId, &'static ModelSpec)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().expect("handoff state is never held across a panic")
}

fn running() -> Result<&'static Handoff, String> {
    HANDOFF.get().ok_or_else(|| "handoff has not started".to_owned())
}

/// Starts handoff with its state in `dir`, as `name` to the group. Once per process; later
/// calls do nothing. A failure shows in `Snapshot.handoff.error`.
pub(crate) fn start(dir: PathBuf, name: String) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let hub = hub();
    hub.run(async move {
        if let Err(error) = run(&dir, name.clone()).await {
            hub.set_handoff(HandoffView {
                name,
                id: String::new(),
                peers: Vec::new(),
                headphone: None,
                claiming: false,
                last: None,
                error: Some(error),
            });
        }
    });
}

/// This desktop's name for the group: the host name.
#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_name() -> String {
    gethostname::gethostname()
        .into_string()
        .ok()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "OpenRose".to_owned())
}

async fn run(dir: &Path, name: String) -> Result<(), String> {
    let path = dir.join(FILE);
    let saved = load(dir, &path)?;
    let secret = unhex(&saved.secret)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("{}: bad secret", path.display()))?;
    let Bound { net, incoming, mut paired } = Net::bind(secret, name.clone()).await?;
    let node = rose_handoff::start(
        HubAudio,
        net.clone(),
        incoming,
        net.id(),
        name,
        saved.roster.clone(),
        Config::default(),
    );
    let mut events = node.events();
    let mut view = node.view();
    let mut roster = node.roster();
    let handoff = Handoff {
        path,
        net,
        node,
        saved: Mutex::new(saved),
        claiming: AtomicBool::new(false),
        last: Mutex::new(None),
        seq: AtomicU32::new(0),
        holding: Mutex::new(None),
        last_holder: Mutex::new(None),
    };
    if HANDOFF.set(handoff).is_err() {
        return Ok(());
    }
    let early = lock(&EARLY).take();
    if let Some((device, model)) = early {
        remember(&device, model);
    }
    publish();
    publish_held();
    match hub().platform().audio_changes() {
        Ok(mut changes) => {
            tokio::spawn(async move {
                while let Ok(_) | Err(RecvError::Lagged(_)) = changes.recv().await {
                    publish_held();
                }
            });
        }
        Err(e) => log::info!("handoff: no audio link events here ({e}); publishing on own moves"),
    }
    tokio::spawn(async move {
        while let Some(p) = paired.recv().await {
            if let Some(h) = HANDOFF.get() {
                h.node.add_member(p.peer, p.name);
            }
        }
    });
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => on_event(event),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
    tokio::spawn(async move {
        while view.changed().await.is_ok() {
            publish();
        }
    });
    tokio::spawn(async move {
        roster.mark_changed();
        while roster.changed().await.is_ok() {
            let roster = roster.borrow_and_update().clone();
            let Some(h) = HANDOFF.get() else { continue };
            let mut saved = lock(&h.saved);
            saved.roster = roster;
            if let Err(e) = write(&h.path, &saved) {
                log::warn!("handoff state: {e}");
            }
        }
    });
    Ok(())
}

fn load(dir: &Path, path: &Path) -> Result<Saved, String> {
    let fresh = |secret: String| Saved {
        version: VERSION,
        secret,
        roster: Roster::default(),
        headphone: None,
        control_ids: HashMap::new(),
    };
    let saved = match std::fs::read(path) {
        Ok(bytes) => {
            let value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            if value["version"] == VERSION {
                return serde_json::from_value(value)
                    .map_err(|e| format!("{}: {e}", path.display()));
            }
            let secret =
                value["secret"].as_str().ok_or_else(|| format!("{}: no secret", path.display()))?;
            log::info!("handoff state from the first protocol: keeping the key, pair again");
            fresh(secret.to_owned())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            fresh(hex(&generate_secret()))
        }
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    write(path, &saved)?;
    Ok(saved)
}

/// Writes the state through a temporary file, readable by this user only: it holds the key.
fn write(path: &Path, saved: &Saved) -> Result<(), String> {
    use std::io::Write;
    let body = serde_json::to_vec_pretty(saved).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    file.write_all(&body).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `view::model_key` of a roster model, also for one this build does not know.
fn key_of(model: &ModelKey) -> String {
    match (model.spec(), &model.branch) {
        (Some(spec), _) => model_key(spec),
        (None, Some(branch)) => format!("{}#{branch}", model.id),
        (None, None) => model.id.clone(),
    }
}

/// The headphone a claim moves: the one this host connected last, else the one a member
/// holds, else the first in the roster.
fn target<'a>(h: &Handoff, view: &'a GroupView) -> Option<&'a rose_handoff::HeadphoneView> {
    let local: Option<Mac> = lock(&h.saved).headphone.as_deref().and_then(|a| a.parse().ok());
    view.headphones
        .iter()
        .find(|hp| Some(hp.mac) == local)
        .or_else(|| view.headphones.iter().find(|hp| hp.holder.is_some()))
        .or_else(|| view.headphones.first())
}

fn publish() {
    let Some(h) = HANDOFF.get() else { return };
    let group = h.node.view().borrow().clone();
    let name_of =
        |peer: PeerId| group.members.iter().find(|m| m.peer == peer).map(|m| m.name.clone());
    let headphone = target(h, &group);
    let holder = headphone.and_then(|hp| hp.holder);
    let elsewhere = holder.filter(|p| *p != group.me);
    let view = HandoffView {
        name: name_of(group.me).unwrap_or_default(),
        id: hex(&group.me.0),
        peers: group
            .members
            .iter()
            .filter(|m| m.peer != group.me)
            .map(|m| PeerView {
                id: hex(&m.peer.0),
                name: m.name.clone(),
                online: m.online,
                holding: holder == Some(m.peer),
            })
            .collect(),
        headphone: headphone.map(|hp| HeadphoneView {
            address: hp.mac.to_string(),
            model_key: key_of(&hp.headphone.model),
            held_here: holder == Some(group.me),
            holder: elsewhere.and_then(name_of),
            holder_offline: offline_holder(h, &group, hp.mac, holder),
            remote: elsewhere
                .and(hp.session.as_ref())
                .and_then(|s| s.state(Instant::now()))
                .map(|state| RemoteView::of(&state)),
        }),
        claiming: h.claiming.load(Ordering::SeqCst),
        last: lock(&h.last).clone(),
        error: None,
    };
    hub().set_handoff(view);
}

/// The member that held `mac` last when it is offline now; the holder `holder` in view now
/// takes its place.
fn offline_holder(
    h: &Handoff,
    group: &GroupView,
    mac: Mac,
    holder: Option<PeerId>,
) -> Option<String> {
    let mut last = lock(&h.last_holder);
    match holder {
        Some(peer) if peer != group.me => {
            *last = Some((mac, peer));
            None
        }
        Some(_) => {
            *last = None;
            None
        }
        None => {
            let (held, peer) = (*last)?;
            match group.members.iter().find(|m| m.peer == peer) {
                Some(m) if held == mac && !m.online => Some(m.name.clone()),
                _ => {
                    *last = None;
                    None
                }
            }
        }
    }
}

/// Tells the group whether this host holds the audio link of the headphone it connected
/// last. Without waiting.
fn publish_held() {
    let Some(h) = HANDOFF.get() else { return };
    let Some(mac) = lock(&h.saved).headphone.as_deref().and_then(|a| a.parse::<Mac>().ok()) else {
        return;
    };
    hub().run(async move {
        let holding = match hub().platform().audio_connected(mac).await {
            Ok(holding) => holding,
            Err(e) => {
                log::warn!("handoff: cannot tell whether {mac} is here: {e}");
                return;
            }
        };
        *lock(&h.holding) = holding.then_some(mac);
        send_held(h);
    });
}

/// The hub's session changed: the group gets its snapshot. Before handoff runs, nothing.
pub(crate) fn session_changed() {
    if let Some(h) = HANDOFF.get() {
        send_held(h);
    }
}

/// Publishes the held headphone with its session's snapshot; the node gathers bursts.
fn send_held(h: &Handoff) {
    let held = *lock(&h.holding);
    let held = held.map(|mac| {
        let session = hub().session_state(mac).map(|state| SessionView::of(&state));
        Held { mac, session }
    });
    h.node.publish(held.into_iter().collect());
}

/// A member's name in the group, else its short id.
fn peer_name(h: &Handoff, peer: PeerId) -> String {
    let view = h.node.view();
    let view = view.borrow();
    view.members
        .iter()
        .find(|m| m.peer == peer)
        .map_or_else(|| peer.to_string(), |m| m.name.clone())
}

fn ms(d: std::time::Duration) -> u32 {
    u32::try_from(d.as_millis()).unwrap_or(u32::MAX)
}

/// Records the last move and publishes it.
fn record(h: &Handoff, make: impl FnOnce(u32) -> HandoffEventView) {
    let seq = h.seq.fetch_add(1, Ordering::SeqCst) + 1;
    *lock(&h.last) = Some(make(seq));
    publish();
}

/// A move of `kind` with nothing else known yet.
fn blank(seq: u32, kind: HandoffKind) -> HandoffEventView {
    HandoffEventView {
        seq,
        kind,
        peer: None,
        release_ms: None,
        connect_ms: None,
        ok: None,
        failure: None,
        message: None,
    }
}

fn on_event(event: Event) {
    let Some(h) = HANDOFF.get() else { return };
    match event {
        Event::In(s) => {
            let peer = s.from.map(|p| peer_name(h, p));
            record(h, |seq| HandoffEventView {
                peer,
                release_ms: Some(ms(s.release)),
                connect_ms: Some(ms(s.connect)),
                ..blank(seq, HandoffKind::In)
            });
        }
        Event::Out { to, .. } => {
            let peer = Some(peer_name(h, to));
            record(h, |seq| HandoffEventView { peer, ..blank(seq, HandoffKind::Out) });
        }
        Event::Restored { peer, ok, .. } => {
            let peer = Some(peer_name(h, peer));
            record(h, |seq| HandoffEventView {
                peer,
                ok: Some(ok),
                ..blank(seq, HandoffKind::Restored)
            });
        }
    }
}

/// The hub connected `device` as `model`: the group learns the headphone, and a claim
/// here moves it from now on. A device without a known Classic address (`device.audio == None`,
/// e.g. an unmatched Apple peripheral) cannot take part in handoff.
pub(crate) fn remember(device: &DeviceId, model: &'static ModelSpec) {
    let Some(mac) = device.audio else {
        log::info!(
            "handoff: {} has no Classic Bluetooth address; not in the group",
            device.control
        );
        return;
    };
    let Some(h) = HANDOFF.get() else {
        *lock(&EARLY) = Some((device.clone(), model));
        return;
    };
    let headphone = Headphone { model: ModelKey::of(model), name: model.display_name.to_owned() };
    h.node.add_headphone(mac, headphone);
    remember_local(h, mac, &device.control);
    publish_held();
    publish();
}

/// Persists `mac` as the headphone this host connected last, plus its host-local
/// control handle when it differs from `mac` (e.g. CoreBluetooth UUID on macOS).
fn remember_local(h: &Handoff, mac: Mac, control: &str) {
    let mut saved = lock(&h.saved);
    let address = mac.to_string();
    let mut changed = false;
    if saved.headphone.as_deref() != Some(address.as_str()) {
        saved.headphone = Some(address.clone());
        changed = true;
    }
    if !control.eq_ignore_ascii_case(&address)
        && saved.control_ids.get(&address).map(String::as_str) != Some(control)
    {
        saved.control_ids.insert(address, control.to_owned());
        changed = true;
    }
    if changed {
        let _ = write(&h.path, &saved);
    }
}
/// Makes `mac` the headphone this host connected last.
fn set_local(h: &Handoff, mac: Mac) {
    let mut saved = lock(&h.saved);
    let address = mac.to_string();
    if saved.headphone.as_deref() != Some(address.as_str()) {
        saved.headphone = Some(address);
        let _ = write(&h.path, &saved);
    }
}

/// A pairing code for another host, valid 10 minutes, once, with its QR matrix.
pub(crate) async fn invite() -> Result<HandoffInvite, String> {
    let code = running()?.net.invite().await.to_string();
    let qr = qrcode::QrCode::with_error_correction_level(&code, qrcode::EcLevel::L)
        .map_err(|e| format!("QR code: {e}"))?;
    let size = u32::try_from(qr.width()).map_err(|e| e.to_string())?;
    let modules = qr.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(HandoffInvite { code, size, modules })
}

/// Pairs with the host whose code this is: both join one group, the rest of each side's
/// group included.
pub(crate) async fn pair(code: String) -> Result<PeerView, String> {
    let h = running()?;
    let ticket: Ticket = code.parse()?;
    if ticket.peer == h.net.id() {
        return Err("this is this device's own pairing code".to_owned());
    }
    let paired = h.net.pair(&ticket).await?;
    let view = PeerView {
        id: hex(&paired.peer.0),
        name: paired.name.clone(),
        online: false,
        holding: false,
    };
    h.node.add_member(paired.peer, paired.name);
    Ok(view)
}

/// Removes a host from the group, on every member; it has to pair again to rejoin.
pub(crate) async fn forget(id: String) -> Result<(), String> {
    let h = running()?;
    let peer = unhex(&id)
        .and_then(|b| b.try_into().ok())
        .map(PeerId)
        .ok_or_else(|| format!("{id} is not a device id"))?;
    let member = h.node.view().borrow().members.iter().any(|m| m.peer == peer);
    if !member {
        return Err(format!("{id} is not in the group"));
    }
    h.node.remove(peer);
    Ok(())
}

/// The host's default network changed (Android reports it; iroh cannot see it there). Until
/// told, the endpoint keeps the old network's sockets and DNS servers and reaches no member.
/// A no-op before handoff runs.
#[cfg(target_os = "android")]
pub(crate) fn network_changed() {
    let Some(h) = HANDOFF.get() else { return };
    hub().run(async move {
        h.net.network_change().await;
        h.node.redial();
        log::info!("network changed: endpoint told, members dialled again");
    });
}

/// Moves the headphone to this host. The move shows in `Snapshot.handoff.last`.
pub(crate) async fn claim() -> Result<(), String> {
    let h = running()?;
    let view = h.node.view().borrow().clone();
    let mac = target(h, &view)
        .map(|hp| hp.mac)
        .ok_or("no headphone yet: connect one in the group first")?;
    if h.claiming.swap(true, Ordering::SeqCst) {
        return Err("a handoff is already running on this device".to_owned());
    }
    publish();
    let result = h.node.claim(mac).await;
    h.claiming.store(false, Ordering::SeqCst);
    match result {
        Ok(Claimed::AlreadyHere) => {
            follow_audio(mac);
            publish();
            Ok(())
        }
        Ok(Claimed::Switched(_)) => {
            publish();
            Ok(())
        }
        Err(error) => {
            let (peer, ok, failure) = match &error {
                ClaimError::Busy(peer) => (*peer, None, Some(HandoffFailure::Busy)),
                ClaimError::Refused { peer, .. } => {
                    (Some(*peer), None, Some(HandoffFailure::Refused))
                }
                ClaimError::Connect { from, restored, .. } => {
                    (*from, *restored, Some(HandoffFailure::Connect))
                }
                ClaimError::Audio(_) => (None, None, Some(HandoffFailure::Audio)),
                ClaimError::Stopped => (None, None, None),
            };
            let peer = peer.map(|p| peer_name(h, p));
            let message = error.to_string();
            record(h, |seq| HandoffEventView {
                peer,
                ok,
                failure,
                message: Some(message.clone()),
                ..blank(seq, HandoffKind::Failed)
            });
            Err(message)
        }
    }
}

/// Has the device holding the headphone (`Snapshot.handoff.headphone`) run `arg` in its
/// session (7.4). Only noise control, sound effects and find device go to another device.
pub(crate) async fn send(arg: CommandArg) -> WriteReport {
    let command = match arg.to_command() {
        Ok(command) => command,
        Err(message) => return WriteReport::failed(WriteResult::Invalid, message),
    };
    let Some(remote) = RemoteCommand::of(&command) else {
        let message = "only the device holding the headphone changes this setting";
        return WriteReport::failed(WriteResult::Invalid, message);
    };
    let h = match running() {
        Ok(h) => h,
        Err(message) => return WriteReport::failed(WriteResult::Offline, message),
    };
    let mac = target(h, &h.node.view().borrow()).map(|hp| hp.mac);
    let Some(mac) = mac else {
        return WriteReport::failed(WriteResult::Offline, "no headphone in the group");
    };
    match h.node.command(mac, remote).await {
        Ok(executed) => WriteReport::from_remote(executed),
        Err(error) => {
            let result = match error {
                RemoteError::Timeout(_) => WriteResult::Unconfirmed,
                RemoteError::Busy(_) | RemoteError::NotHolding(_) => WriteResult::Switching,
                RemoteError::NoHolder | RemoteError::Unreachable(_) => WriteResult::Offline,
                RemoteError::Outdated(_) => WriteResult::Outdated,
                RemoteError::Here => WriteResult::Invalid,
                RemoteError::Stopped => WriteResult::Closed,
            };
            WriteReport::failed(result, error.to_string())
        }
    }
}

/// Starts the control session on the roster headphone at `mac`, without waiting.
fn follow_audio(mac: Mac) {
    let Some(h) = HANDOFF.get() else { return };
    let model = {
        let view = h.node.view();
        let view = view.borrow();
        let hp = view.headphones.iter().find(|hp| hp.mac == mac);
        hp.and_then(|hp| hp.headphone.model.spec())
    };
    let Some(model) = model else { return };
    let cached_control = lock(&h.saved).control_ids.get(&mac.to_string()).cloned();
    let hub = hub();
    hub.run(async move {
        let device = match cached_control {
            Some(control) => DeviceId { control, audio: Some(mac) },
            None => resolve_device_for_audio(hub, mac).await,
        };
        let _ = hub.connect_device(device, model).await;
    });
}

/// Resolves the `DeviceId` for `mac` when no cached host-local control ID exists.
/// On macOS, a headphone learned from another group member has never had its
/// CoreBluetooth UUID recorded locally, so a short scan finds it first.
async fn resolve_device_for_audio(hub: &'static crate::hub::Hub, mac: Mac) -> DeviceId {
    #[cfg(target_os = "macos")]
    {
        if let Ok(found) = hub.platform().scan(std::time::Duration::from_secs(4)).await
            && let Some(a) = found.into_iter().find(|a| a.device.audio == Some(mac))
        {
            return a.device;
        }
    }
    let _ = hub;
    DeviceId { control: mac.to_string(), audio: Some(mac) }
}

/// How long a release waits for a control connect in flight to come up and go down again.
const SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// This host's audio link, through `rose-platform`, with the control session following it.
struct HubAudio;

impl Host for HubAudio {
    async fn holding(&self, mac: Mac) -> Result<bool, String> {
        hub().platform().audio_connected(mac).await.map_err(|e| e.to_string())
    }

    async fn release(&self, mac: Mac) -> Result<(), String> {
        let device = mac.to_string();
        let started = Instant::now();
        let paused = hub().platform().pause_playback().await;
        let paused_at = started.elapsed();
        let hub = hub();
        let control = async {
            let ours = hub
                .active_device()
                .is_some_and(|d| d.audio == Some(mac) || d.control.eq_ignore_ascii_case(&device));
            if ours {
                hub.disconnect().await;
            }
            (ours, started.elapsed())
        };
        let audio = async {
            let down = hub.platform().disconnect_audio(mac).await;
            (down, started.elapsed())
        };
        let ((control, control_at), (down, audio_at)) = tokio::join!(control, audio);
        let settled = match tokio::time::timeout(SETTLE, hub.settled()).await {
            Ok(()) => "settled",
            Err(_) => "connect still in flight",
        };
        let paused = paused.map_or_else(|e| e.to_string(), |n| n.to_string());
        log::info!(
            "release {device}: paused {paused} at {} ms, control {} at {} ms, audio down at {} ms, \
             {} at {} ms",
            paused_at.as_millis(),
            if control { "ended" } else { "none" },
            control_at.as_millis(),
            audio_at.as_millis(),
            settled,
            started.elapsed().as_millis(),
        );
        publish_held();
        down.map_err(|e| e.to_string())
    }

    async fn acquire(&self, mac: Mac) -> Result<(), String> {
        let device = mac.to_string();
        let started = Instant::now();
        if let Err(e) = hub().platform().connect_audio(mac).await {
            log::warn!("acquire {device}: failed after {} ms: {e}", started.elapsed().as_millis());
            return Err(e.to_string());
        }
        let up_at = started.elapsed();
        let routed = hub().platform().route_audio_output(mac).await;
        log::info!(
            "acquire {device}: audio up at {} ms, output routed {routed:?} at {} ms",
            up_at.as_millis(),
            started.elapsed().as_millis(),
        );
        follow_audio(mac);
        if let Some(h) = HANDOFF.get() {
            set_local(h, mac);
        }
        publish_held();
        Ok(())
    }

    async fn execute(&self, from: PeerId, mac: Mac, command: RemoteCommand) -> Option<Executed> {
        let name = HANDOFF.get().map_or_else(|| from.to_string(), |h| peer_name(h, from));
        hub().execute_remote(&name, mac, command.command()).await
    }
}

/// Decodes the first QR code in an 8-bit grayscale (`Y` plane) buffer of `width x height`
/// with `row_stride` bytes per row: its text and its four corners in frame pixels, as `[x, y]`.
#[cfg(any(target_os = "android", test))]
pub(crate) fn decode_qr_luma(
    luma: &[u8],
    width: usize,
    height: usize,
    row_stride: usize,
) -> Option<(String, [[i32; 2]; 4])> {
    if width == 0 || height == 0 || row_stride < width {
        return None;
    }
    let needed = (height - 1).checked_mul(row_stride)?.checked_add(width)?;
    if luma.len() < needed {
        return None;
    }
    let mut img =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| luma[y * row_stride + x]);
    for grid in img.detect_grids() {
        if let Ok((_, content)) = grid.decode() {
            return Some((content, grid.bounds.map(|p| [p.x, p.y])));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Roster, Saved, VERSION, decode_qr_luma};
    #[test]
    fn generated_pairing_qr_round_trips_through_luma_decoder() {
        let ticket = format!(
            "openrose-pair:{};r=https://aps1-1.relay.n0.iroh-canary.iroh.link./;i=192.168.1.42:54321;i=[fe80::1]:54321",
            "ab".repeat(48)
        );
        let qr = qrcode::QrCode::with_error_correction_level(&ticket, qrcode::EcLevel::L)
            .expect("encode qr");
        let quiet = 4usize;
        let scale = 6usize;
        let modules = qr.width();
        let total = modules + quiet * 2;
        let side = total * scale;
        let row_stride = side + 16;
        let mut luma = vec![255u8; side * row_stride];
        for r in 0..modules {
            for c in 0..modules {
                if qr[(c, r)] != qrcode::Color::Dark {
                    continue;
                }
                for dy in 0..scale {
                    let y = (quiet + r) * scale + dy;
                    for dx in 0..scale {
                        let x = (quiet + c) * scale + dx;
                        luma[y * row_stride + x] = 0;
                    }
                }
            }
        }
        let (content, corners) = decode_qr_luma(&luma, side, side, row_stride).expect("decoded");
        assert_eq!(content, ticket);
        let near = (quiet * scale) as i32;
        let far = ((quiet + modules) * scale) as i32;
        for expected in [[near, near], [far, near], [far, far], [near, far]] {
            assert!(
                corners.iter().any(|c| (c[0] - expected[0]).abs() <= scale as i32
                    && (c[1] - expected[1]).abs() <= scale as i32),
                "no corner near {expected:?} in {corners:?}"
            );
        }
    }

    #[test]
    fn saved_state_defaults_control_ids_for_existing_v2_files() {
        let json = serde_json::json!({
            "version": VERSION,
            "secret": "aa".repeat(32),
            "roster": Roster::default(),
            "headphone": "AA:BB:CC:DD:EE:FF"
        });
        let saved: Saved = serde_json::from_value(json).expect("v2 file without control_ids");
        assert!(saved.control_ids.is_empty());
        assert_eq!(saved.headphone.as_deref(), Some("AA:BB:CC:DD:EE:FF"));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn desktop_name_is_non_empty() {
        assert!(!super::desktop_name().trim().is_empty());
    }
}
