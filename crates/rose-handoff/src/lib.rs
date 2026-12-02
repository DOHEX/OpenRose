//! Handoff: moves a headphone's audio link between the hosts of a paired
//! group (`docs/architecture.md` 7.2).
//!
//! A host that wants the headphone (the claimer, B) asks every group peer at
//! once. The peer that holds the audio link (A) answers `Releasing`, pauses,
//! takes its link down and answers `Released`; B then connects. B reports
//! `Done`, or `Failed`, in which case A connects again and answers
//! `Restored`. With multipoint off the headphone refuses a second host
//! (12.6), so B never connects before A has released.
//!
//! The node is an actor: [`start`] returns a [`Handle`] to claim the
//! headphone and to follow [`Event`]s. It takes part in one handoff at a
//! time, as claimer or as holder; a claim that arrives meanwhile is answered
//! `Busy`. The audio link and the network are the two seams ([`AudioLink`],
//! [`Network`]); the network adapter only hands the node conversations with
//! group members ([`net::Net`] is the iroh adapter, with pairing).

pub mod net;
mod node;

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

pub use node::{Handle, start};

/// A host in the group: its ed25519 public key (the iroh node id).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PeerId(pub [u8; 32]);

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0[..4].iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerId({self})")
    }
}

/// One message of a handoff conversation. B sends `Claim`, then `Done` or
/// `Failed`; A answers the rest, in this order: `Releasing` (or `NotHolding`
/// / `Busy` / `Refused`), `Released` (or `Refused`), and `Restored` after
/// `Failed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Msg {
    /// B wants `device` (its Bluetooth address).
    Claim { device: String },
    /// A holds the device and is releasing it.
    Releasing,
    /// A has taken its audio link down; B may connect.
    Released,
    /// This peer does not hold the device.
    NotHolding,
    /// This peer is in another handoff.
    Busy,
    /// A could not check or release its link and keeps the device.
    Refused { reason: String },
    /// B has connected.
    Done,
    /// B could not connect; A should connect again.
    Failed { reason: String },
    /// A's attempt to connect again after `Failed`.
    Restored { ok: bool },
}

/// One handoff conversation with a peer: an ordered, reliable message pair.
/// The conversation ends when either side drops its half.
pub struct Conversation {
    pub tx: mpsc::Sender<Msg>,
    pub rx: mpsc::Receiver<Msg>,
}

impl Conversation {
    /// Two connected halves.
    pub fn pair() -> (Self, Self) {
        let (a_tx, b_rx) = mpsc::channel(4);
        let (b_tx, a_rx) = mpsc::channel(4);
        (Self { tx: a_tx, rx: a_rx }, Self { tx: b_tx, rx: b_rx })
    }
}

/// This host's audio link to a headphone.
pub trait AudioLink: Send + Sync + 'static {
    /// Whether this host holds the audio link to `device`.
    fn holding(&self, device: &str) -> impl Future<Output = Result<bool, String>> + Send;
    /// Pauses playback, ends this host's control session and takes the
    /// audio link down.
    fn release(&self, device: &str) -> impl Future<Output = Result<(), String>> + Send;
    /// Brings the audio link up and makes it this host's output. Fails while
    /// another host holds the device. Dropping the future may leave a
    /// connection attempt running; the node calls `release` after a failure.
    fn acquire(&self, device: &str) -> impl Future<Output = Result<(), String>> + Send;
}

/// Reaches group peers.
pub trait Network: Send + Sync + 'static {
    /// Opens a conversation with `peer`; fails when it cannot be reached.
    fn open(&self, peer: PeerId) -> impl Future<Output = Result<Conversation, String>> + Send;
}

#[derive(Debug, Clone)]
pub struct Config {
    /// The group's other hosts.
    pub peers: Vec<PeerId>,
    /// Wait for a peer to open and give its first answer to a claim.
    pub answer: Duration,
    /// Wait for the holder to release (pause and disconnect).
    pub release: Duration,
    /// Wait for this host to connect. The holder waits this plus `answer`
    /// for `Done` / `Failed`.
    pub acquire: Duration,
    /// Wait for the holder to connect again after `Failed`.
    pub restore: Duration,
}

impl Config {
    pub fn new(peers: Vec<PeerId>) -> Self {
        Self {
            peers,
            answer: Duration::from_secs(5),
            release: Duration::from_secs(12),
            acquire: Duration::from_secs(8),
            restore: Duration::from_secs(15),
        }
    }
}

/// A completed move of the audio link to this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    pub device: String,
    /// The previous holder; `None` when no peer held the device.
    pub from: Option<PeerId>,
    /// From the claim to `Released` (or to finding no holder).
    pub release: Duration,
    /// This host's connect.
    pub connect: Duration,
}

/// What [`Handle::claim`] achieved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claimed {
    /// This host already held the device; nothing was sent.
    AlreadyHere,
    Switched(Switched),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    /// In another handoff: this host (`None`) or that peer.
    Busy(Option<PeerId>),
    /// The holder kept the device.
    Refused { peer: PeerId, reason: String },
    /// This host could not connect. `restored` is the holder's attempt to
    /// connect again (`None`: no holder, or it did not answer).
    Connect { from: Option<PeerId>, reason: String, restored: Option<bool> },
    /// Checking this host's own link failed.
    Audio(String),
    /// The node has stopped.
    Stopped,
}

impl fmt::Display for ClaimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy(None) => f.write_str("a handoff is already running on this host"),
            Self::Busy(Some(p)) => write!(f, "{p} is in another handoff"),
            Self::Refused { peer, reason } => write!(f, "{peer} kept the headphone: {reason}"),
            Self::Connect { reason, restored, .. } => {
                write!(f, "could not connect: {reason}")?;
                match restored {
                    Some(true) => f.write_str("; the previous host has it again"),
                    Some(false) => f.write_str("; the previous host could not connect again"),
                    None => Ok(()),
                }
            }
            Self::Audio(e) => write!(f, "audio link: {e}"),
            Self::Stopped => f.write_str("handoff stopped"),
        }
    }
}

impl std::error::Error for ClaimError {}

/// A change of who holds a device, as seen by this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The device moved here.
    In(Switched),
    /// This host released the device and `to` connected.
    Out { device: String, to: PeerId },
    /// This host released the device for `peer`, which could not connect;
    /// `ok` is this host's attempt to connect again.
    Restored { device: String, peer: PeerId, ok: bool },
}
