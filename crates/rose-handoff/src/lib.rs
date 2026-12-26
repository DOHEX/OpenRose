//! Handoff: the hosts of a paired group share a roster and what each holds,
//! and move a headphone's audio link between them (`docs/architecture.md`
//! 7.2, 7.4).
//!
//! Every member keeps a sync conversation with every other online member.
//! Over it flow the [`Roster`] (members and headphones, merged by Lamport
//! stamp, so members learn of each other through any member) and each host's
//! [`Held`] headphones. Online means that conversation is up.
//!
//! A host that wants a headphone (the claimer, B) asks the member that says
//! it holds it, then every other online member (what members say can be
//! stale), then connects. The holder (A) answers `Releasing`, pauses, takes
//! its link down and answers `Released`; B then connects. B reports `Done`,
//! or `Failed`, in which case A connects again and answers `Restored`. With
//! multipoint off the headphone refuses a second host
//! (`docs/hardware-log.md`), so B never connects before A has released.
//!
//! The node is an actor: [`start`] returns a [`Handle`] to follow the
//! [`GroupView`], change the roster, publish what this host holds and claim
//! headphones. It takes part in one handoff at a time, as claimer or as
//! holder; a claim that arrives meanwhile is answered `Busy`. The audio link
//! and the network are the two seams ([`Host`], [`Network`]); the network
//! adapter only hands the node conversations with group members
//! ([`net::Net`] is the iroh adapter, with pairing).
//!
//! A member that does not hold a headphone can still have the holder's
//! session run a [`RemoteCommand`] ([`Handle::command`]): the holder runs it
//! and answers with the outcome and the raw log of the write.

pub mod net;
mod node;
mod remote;
mod roster;
mod session_view;
mod wire;

use std::fmt;
use std::time::Duration;

use rose_proto::adv::{hex, unhex};
use rose_session::Mac;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

pub use node::{Handle, start};
pub use remote::{Executed, LogKind, LogRecord, Outcome, RemoteCommand, RemoteError};
pub use roster::{Headphone, Member, Roster};
pub use session_view::{ModelKey, SessionView};
pub use wire::Frame;

/// A host in the group: its ed25519 public key (the iroh node id). On the
/// wire and on disk: 64 lower-case hex digits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PeerId(pub [u8; 32]);

impl Serialize for PeerId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hex(&self.0))
    }
}

impl<'de> Deserialize<'de> for PeerId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let id = unhex(&text).filter(|_| text.len() == 64).and_then(|b| b.try_into().ok());
        id.map(Self).ok_or_else(|| serde::de::Error::custom("expected 64 hex digits"))
    }
}

impl fmt::Display for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex(&self.0[..4]))
    }
}

impl fmt::Debug for PeerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PeerId({self})")
    }
}

/// A headphone whose audio link this host holds, with its control session's
/// snapshot when one runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Held {
    #[serde(with = "wire::mac_text")]
    pub mac: Mac,
    pub session: Option<SessionView>,
}

/// One conversation with a member: an ordered, reliable frame pair. It ends
/// when either side drops its half.
pub struct Conversation {
    pub tx: mpsc::Sender<Frame>,
    pub rx: mpsc::Receiver<Frame>,
}

impl Conversation {
    /// Two connected halves.
    pub fn pair() -> (Self, Self) {
        let (a_tx, b_rx) = mpsc::channel(8);
        let (b_tx, a_rx) = mpsc::channel(8);
        (Self { tx: a_tx, rx: a_rx }, Self { tx: b_tx, rx: b_rx })
    }
}

/// This host's audio link to a headphone.
pub trait Host: Send + Sync + 'static {
    /// Whether this host holds the audio link to `mac`.
    fn holding(&self, mac: Mac) -> impl Future<Output = Result<bool, String>> + Send;
    /// Pauses playback, ends this host's control session and takes the
    /// audio link down.
    fn release(&self, mac: Mac) -> impl Future<Output = Result<(), String>> + Send;
    /// Brings the audio link up and makes it this host's output. Fails while
    /// another host holds the headphone. Dropping the future may leave a
    /// connection attempt running; the node calls `release` after a failure.
    fn acquire(&self, mac: Mac) -> impl Future<Output = Result<(), String>> + Send;
    /// Runs `command`, sent by `from`, in this host's control session of
    /// `mac`; `None` when no session of `mac` runs here.
    fn execute(
        &self,
        from: PeerId,
        mac: Mac,
        command: RemoteCommand,
    ) -> impl Future<Output = Option<Executed>> + Send;
}

/// Reaches group members.
pub trait Network: Send + Sync + 'static {
    /// Opens a conversation with `peer`; fails when it cannot be reached.
    fn open(&self, peer: PeerId) -> impl Future<Output = Result<Conversation, String>> + Send;
    /// The hosts whose conversations to accept: the roster's members. The
    /// node calls it whenever they change.
    fn set_members(&self, members: Vec<PeerId>);
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Wait for a member to open and give its first answer.
    pub answer: Duration,
    /// Wait for the holder to release (pause and disconnect).
    pub release: Duration,
    /// Wait for this host to connect. The holder waits this, `release` and
    /// `answer` for `Done` / `Failed`: a claimer that failed to connect
    /// releases before it says so.
    pub acquire: Duration,
    /// Wait for the holder to connect again after `Failed`.
    pub restore: Duration,
    /// Between attempts to reach an offline member.
    pub redial: Duration,
    /// Wait for the holder to answer a remote command, from opening the
    /// conversation on.
    pub command: Duration,
    /// How long published held headphones gather before they go out; a
    /// change of the headphones or of a write in flight goes out at once.
    pub coalesce: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            answer: Duration::from_secs(5),
            release: Duration::from_secs(12),
            acquire: Duration::from_secs(8),
            restore: Duration::from_secs(15),
            redial: Duration::from_secs(30),
            command: Duration::from_secs(10),
            coalesce: Duration::from_millis(200),
        }
    }
}

/// The group as this host sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupView {
    pub me: PeerId,
    /// Every member, this host included, ordered by peer.
    pub members: Vec<MemberView>,
    /// The roster's headphones, ordered by address.
    pub headphones: Vec<HeadphoneView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberView {
    pub peer: PeerId,
    pub name: String,
    /// This host, or a member with a live sync conversation.
    pub online: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeadphoneView {
    pub mac: Mac,
    pub headphone: Headphone,
    /// The member (possibly this host) that says it holds the audio link.
    pub holder: Option<PeerId>,
    /// The holder's control session, when it runs one.
    pub session: Option<SessionView>,
}

/// A completed move of the audio link to this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switched {
    pub mac: Mac,
    /// The previous holder; `None` when no member held the headphone.
    pub from: Option<PeerId>,
    /// From the claim to `Released` (or to finding no holder).
    pub release: Duration,
    /// This host's connect.
    pub connect: Duration,
}

/// What [`Handle::claim`] achieved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claimed {
    /// This host already held the headphone; nothing was sent.
    AlreadyHere,
    Switched(Switched),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    /// In another handoff: this host (`None`) or that member.
    Busy(Option<PeerId>),
    /// The holder kept the headphone.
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

/// A change of who holds a headphone, as seen by this host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The headphone moved here.
    In(Switched),
    /// This host released the headphone and `to` connected.
    Out { mac: Mac, to: PeerId },
    /// This host released the headphone for `peer`, which could not connect;
    /// `ok` is this host's attempt to connect again.
    Restored { mac: Mac, peer: PeerId, ok: bool },
}
