//! Handoff in the app (`docs/architecture.md` 7): the `rose-handoff` node on the hub's
//! runtime, its state in `handoff.json`, and the audio link it moves.
//!
//! The state file keeps this host's key, the group and the headphone a claim moves (the last
//! one this host connected). Handoff starts once per process: on Android from the Java host
//! at process start (`filesDir`), so a host woken without a screen still answers claims; on the
//! desktop from the first surface (NSH's data directory).
//!
//! The control session follows the audio link (7.2): releasing ends this host's session
//! while the link goes down; acquiring starts it once the link is up. On Android the
//! system's presence events start and end it too; `Hub::connect_model` ignores a second
//! connect to the same device.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

use rose_handoff::net::{Bound, Net, Paired, Ticket, generate_secret};
use rose_handoff::{AudioLink, ClaimError, Claimed, Config, Event, PeerId};
use rose_proto::ModelSpec;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::hub::hub;
use crate::names::{HandoffFailure, HandoffKind};
use crate::view::{
    HandoffEventView, HandoffInvite, HandoffView, HeadphoneView, PeerView, model_by_key, model_key,
};

const FILE: &str = "handoff.json";

#[derive(Clone, Serialize, Deserialize)]
struct SavedPeer {
    /// The key, hex.
    id: String,
    name: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct SavedHeadphone {
    address: String,
    /// `view::model_key`.
    model: String,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    /// The ed25519 secret, hex: the host's identity, kept for good.
    secret: String,
    peers: Vec<SavedPeer>,
    headphone: Option<SavedHeadphone>,
}

struct Handoff {
    path: PathBuf,
    name: String,
    net: Net,
    node: rose_handoff::Handle,
    saved: Mutex<Saved>,
    claiming: AtomicBool,
    last: Mutex<Option<HandoffEventView>>,
    seq: AtomicU32,
}

static HANDOFF: OnceLock<Handoff> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);
/// A headphone the hub connected before handoff was running.
static EARLY: Mutex<Option<(String, &'static ModelSpec)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock()
        .expect("handoff state is never held across a panic")
}

fn running() -> Result<&'static Handoff, String> {
    HANDOFF
        .get()
        .ok_or_else(|| "handoff has not started".to_owned())
}

// ------------------------------------------------------------------ start

/// Starts handoff with its state in `dir`, as `name` to paired hosts. Once per process;
/// later calls do nothing. A failure shows in `Snapshot.handoff.error`.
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

/// This desktop's name for paired hosts: the host name.
#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_name() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "OpenRose".to_owned())
}

async fn run(dir: &Path, name: String) -> Result<(), String> {
    let path = dir.join(FILE);
    let saved = load(dir, &path)?;
    let secret =
        unhex::<32>(&saved.secret).ok_or_else(|| format!("{}: bad secret", path.display()))?;
    let peers = peer_ids(&saved.peers);
    let Bound {
        net,
        incoming,
        mut paired,
    } = Net::bind(secret, name.clone(), peers.clone()).await?;
    let node = rose_handoff::start(HubAudio, net.clone(), incoming, Config::new(peers));
    let mut events = node.events();
    let handoff = Handoff {
        path,
        name,
        net,
        node,
        saved: Mutex::new(saved),
        claiming: AtomicBool::new(false),
        last: Mutex::new(None),
        seq: AtomicU32::new(0),
    };
    if HANDOFF.set(handoff).is_err() {
        return Ok(());
    }
    let early = lock(&EARLY).take();
    if let Some((address, model)) = early {
        remember(&address, model);
    }
    publish();
    tokio::spawn(async move {
        while let Some(peer) = paired.recv().await {
            let _ = add_peer(peer).await;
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
    Ok(())
}

// ------------------------------------------------------------------ state file

fn load(dir: &Path, path: &Path) -> Result<Saved, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let saved = Saved {
                secret: hex(&generate_secret()),
                peers: Vec::new(),
                headphone: None,
            };
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            write(path, &saved)?;
            Ok(saved)
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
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
    let mut file = options
        .open(&tmp)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    file.write_all(&body)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (b, pair) in out.iter_mut().zip(s.as_bytes().chunks(2)) {
        *b = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

fn peer_ids(peers: &[SavedPeer]) -> Vec<PeerId> {
    peers
        .iter()
        .filter_map(|p| unhex::<32>(&p.id).map(PeerId))
        .collect()
}

// ------------------------------------------------------------------ view

fn publish() {
    let Some(h) = HANDOFF.get() else { return };
    let view = {
        let saved = lock(&h.saved);
        HandoffView {
            name: h.name.clone(),
            id: hex(&h.net.id().0),
            peers: saved
                .peers
                .iter()
                .map(|p| PeerView {
                    id: p.id.clone(),
                    name: p.name.clone(),
                })
                .collect(),
            headphone: saved.headphone.as_ref().map(|hp| HeadphoneView {
                address: hp.address.clone(),
                model_key: hp.model.clone(),
            }),
            claiming: h.claiming.load(Ordering::SeqCst),
            last: lock(&h.last).clone(),
            error: None,
        }
    };
    hub().set_handoff(view);
}

/// A peer's name in the group, else its short id.
fn peer_name(h: &Handoff, peer: PeerId) -> String {
    let id = hex(&peer.0);
    let saved = lock(&h.saved);
    saved
        .peers
        .iter()
        .find(|p| p.id == id)
        .map_or_else(|| peer.to_string(), |p| p.name.clone())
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
            record(h, |seq| HandoffEventView {
                peer,
                ..blank(seq, HandoffKind::Out)
            });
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

// ------------------------------------------------------------------ calls

/// The hub connected `address` as `model`: the headphone a claim moves from now on.
pub(crate) fn remember(address: &str, model: &'static ModelSpec) {
    let Some(h) = HANDOFF.get() else {
        *lock(&EARLY) = Some((address.to_owned(), model));
        return;
    };
    let key = model_key(model);
    {
        let mut saved = lock(&h.saved);
        let same = saved
            .headphone
            .as_ref()
            .is_some_and(|hp| hp.address == address && hp.model == key);
        if same {
            return;
        }
        saved.headphone = Some(SavedHeadphone {
            address: address.to_owned(),
            model: key,
        });
        // A failed write keeps the headphone for this run; the next connect writes again.
        let _ = write(&h.path, &saved);
    }
    publish();
}

/// A pairing code for another host, valid 10 minutes, once, with its QR matrix.
pub(crate) async fn invite() -> Result<HandoffInvite, String> {
    let code = running()?.net.invite().await.to_string();
    // The code carries every address of the host (several hundred characters): the lowest
    // error correction keeps the matrix small enough to scan from a screen.
    let qr = qrcode::QrCode::with_error_correction_level(&code, qrcode::EcLevel::L)
        .map_err(|e| format!("QR code: {e}"))?;
    let size = u32::try_from(qr.width()).map_err(|e| e.to_string())?;
    let modules = qr
        .to_colors()
        .into_iter()
        .map(|c| c == qrcode::Color::Dark)
        .collect();
    Ok(HandoffInvite {
        code,
        size,
        modules,
    })
}

/// Pairs with the host whose code this is; both are in the group afterwards.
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
    };
    add_peer(paired).await?;
    Ok(view)
}

async fn add_peer(paired: Paired) -> Result<(), String> {
    let h = running()?;
    let id = hex(&paired.peer.0);
    let peers = {
        let mut saved = lock(&h.saved);
        saved.peers.retain(|p| p.id != id);
        saved.peers.push(SavedPeer {
            id,
            name: paired.name,
        });
        write(&h.path, &saved)?;
        peer_ids(&saved.peers)
    };
    set_peers(h, peers).await;
    Ok(())
}

/// Removes a host from the group (here only: the other host keeps this one until it forgets
/// it too, but this host no longer accepts it).
pub(crate) async fn forget(id: String) -> Result<(), String> {
    let h = running()?;
    let peers = {
        let mut saved = lock(&h.saved);
        let before = saved.peers.len();
        saved.peers.retain(|p| p.id != id);
        if saved.peers.len() == before {
            return Err(format!("{id} is not in the group"));
        }
        write(&h.path, &saved)?;
        peer_ids(&saved.peers)
    };
    set_peers(h, peers).await;
    Ok(())
}

async fn set_peers(h: &Handoff, peers: Vec<PeerId>) {
    h.net.set_members(peers.clone()).await;
    h.node.set_peers(peers).await;
    publish();
}

/// The host's default network changed (Android reports it; iroh cannot see it there). Until
/// told, the endpoint keeps the old network's sockets and DNS servers and reaches no peer. A
/// no-op before handoff runs.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn network_changed() {
    let Some(h) = HANDOFF.get() else { return };
    hub().run(async move {
        h.net.network_change().await;
        log::info!("network changed: endpoint told");
    });
}

/// Moves the headphone to this host. The move shows in `Snapshot.handoff.last`.
pub(crate) async fn claim() -> Result<(), String> {
    let h = running()?;
    let address = lock(&h.saved)
        .headphone
        .as_ref()
        .map(|hp| hp.address.clone())
        .ok_or("no headphone yet: connect one on this device first")?;
    if h.claiming.swap(true, Ordering::SeqCst) {
        return Err("a handoff is already running on this device".to_owned());
    }
    publish();
    let result = h.node.claim(&address).await;
    h.claiming.store(false, Ordering::SeqCst);
    match result {
        // The audio link is here; the control session may not be.
        Ok(Claimed::AlreadyHere) => {
            follow_audio(&address);
            publish();
            Ok(())
        }
        // `Event::In` records it.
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

// ------------------------------------------------------------------ audio link

/// Starts the control session on `address`, the remembered headphone, without waiting.
fn follow_audio(address: &str) {
    let model = HANDOFF.get().and_then(|h| {
        let saved = lock(&h.saved);
        let hp = saved
            .headphone
            .as_ref()
            .filter(|hp| hp.address.eq_ignore_ascii_case(address))?;
        model_by_key(&hp.model)
    });
    let Some(model) = model else { return };
    let hub = hub();
    let address = address.to_owned();
    hub.run(async move {
        let _ = hub.connect_model(address, model).await;
    });
}

/// How long a release waits for a control connect in flight to come up and go down again.
const SETTLE: std::time::Duration = std::time::Duration::from_secs(5);

/// This host's audio link, through `rose-platform`, with the control session following it.
struct HubAudio;

impl AudioLink for HubAudio {
    async fn holding(&self, device: &str) -> Result<bool, String> {
        rose_platform::audio_connected(device)
            .await
            .map_err(|e| e.to_string())
    }

    async fn release(&self, device: &str) -> Result<(), String> {
        let started = Instant::now();
        // Before the link goes down, or the sound server moves the stream to the speakers. A
        // host without a media service still releases.
        let paused = rose_platform::pause_playback().await;
        let paused_at = started.elapsed();
        // The control session (LE) and the audio link (Classic) go down together: the claimer
        // pages the headphone only after both, and the LE teardown is the slower one.
        let hub = hub();
        let control = async {
            let ours = hub
                .snapshot()
                .address
                .is_some_and(|a| a.eq_ignore_ascii_case(device));
            if ours {
                hub.disconnect().await;
            }
            (ours, started.elapsed())
        };
        let audio = async {
            let down = rose_platform::disconnect_audio(device).await;
            (down, started.elapsed())
        };
        let ((control, control_at), (down, audio_at)) = tokio::join!(control, audio);
        // A control connect still in flight (the one acquiring started) cannot be cancelled:
        // BlueZ keeps an LE connect pending while the Classic link is up and completes it as
        // soon as that link is down, taking the headphone from the claimer. Its connect sees it
        // was superseded and takes the link down again; the claimer pages after that.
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
        down.map_err(|e| e.to_string())
    }

    async fn acquire(&self, device: &str) -> Result<(), String> {
        let started = Instant::now();
        if let Err(e) = rose_platform::connect_audio(device).await {
            log::warn!(
                "acquire {device}: failed after {} ms: {e}",
                started.elapsed().as_millis()
            );
            return Err(e.to_string());
        }
        let up_at = started.elapsed();
        // The link is up: a sink that never shows is the sound server's business.
        let routed = rose_platform::route_audio_output(device).await;
        log::info!(
            "acquire {device}: audio up at {} ms, output routed {routed:?} at {} ms",
            up_at.as_millis(),
            started.elapsed().as_millis(),
        );
        follow_audio(device);
        Ok(())
    }
}

// ------------------------------------------------------------------ QR decode

/// Decodes the first QR code in an 8-bit grayscale (`Y` plane) buffer of `width x height`
/// with `row_stride` bytes per row.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
pub(crate) fn decode_qr_luma(
    luma: &[u8],
    width: usize,
    height: usize,
    row_stride: usize,
) -> Option<String> {
    if width == 0 || height == 0 || row_stride < width {
        return None;
    }
    let needed = (height - 1).checked_mul(row_stride)?.checked_add(width)?;
    if luma.len() < needed {
        return None;
    }
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
        luma[y * row_stride + x]
    });
    for grid in img.detect_grids() {
        if let Ok((_, content)) = grid.decode() {
            return Some(content);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::decode_qr_luma;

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
        // Non-trivial row stride (with padding) mirrors Android ImageReader Y planes.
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
        let decoded = decode_qr_luma(&luma, side, side, row_stride);
        assert_eq!(decoded.as_deref(), Some(ticket.as_str()));
    }
}
