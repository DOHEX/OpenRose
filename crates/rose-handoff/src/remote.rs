//! Remote control (`docs/architecture.md` 7.4, `docs/adr/0010-remote-control.md`):
//! the commands a member may have the holder's session run, and how they went.
//!
//! [`RemoteCommand`] can only hold the commands open to other members, so the
//! holder cannot even read any other: the whitelist sits on the holder's side,
//! whatever the asking host's screen offers. Converting from
//! [`rose_proto::Command`] is an exhaustive match: a new command does not build
//! until it is put on one side.

use std::fmt;

use rose_proto::Command;
use rose_session::{CommandError, WriteOutcome};
use serde::{Deserialize, Serialize};

use crate::PeerId;
use crate::session_view::{FindTarget, NoiseMode, SpatialContent, SpatialMode};

/// A command another member may send to the holder: noise control, sound
/// effects and find device. Everything else needs the headphone here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RemoteCommand(Remote);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Remote {
    SetNoiseMode(NoiseMode),
    SetAncLevel(u8),
    SetTransparencyLevel(u8),
    SetEqPreset(u8),
    SetBassBoost(u8),
    SetGameMode(bool),
    SetSpatialAudio(bool),
    SetSpatialMode(SpatialMode),
    SetSpatialContent(SpatialContent),
    FindDevice(FindTarget),
}

impl RemoteCommand {
    /// `command`, when other members may send it.
    pub fn of(command: &Command) -> Option<Self> {
        use Command as C;
        let remote = match *command {
            C::SetNoiseMode(mode) => Remote::SetNoiseMode(mode.into()),
            C::SetAncLevel(level) => Remote::SetAncLevel(level),
            C::SetTransparencyLevel(level) => Remote::SetTransparencyLevel(level),
            C::SetEqPreset(preset) => Remote::SetEqPreset(preset),
            C::SetBassBoost(level) => Remote::SetBassBoost(level),
            C::SetGameMode(on) => Remote::SetGameMode(on),
            C::SetSpatialAudio(on) => Remote::SetSpatialAudio(on),
            C::SetSpatialMode(mode) => Remote::SetSpatialMode(mode.into()),
            C::SetSpatialContent(content) => Remote::SetSpatialContent(content.into()),
            C::FindDevice(target) => Remote::FindDevice(target.into()),
            C::SetAncCycle(_)
            | C::SetCustomEq(_)
            | C::SetMultipoint(_)
            | C::SetAudioMode(_)
            | C::SetTouchEnabled(_)
            | C::SetTouchAction { .. }
            | C::SetEarDetection(_)
            | C::SetPromptVolume(_)
            | C::SetPromptLanguage(_)
            | C::SetGainLevel(_)
            | C::SetHearingProtection(_)
            | C::SetHideSearch(_)
            | C::SetEarAdaptive(_)
            | C::SetTapEnabled(_)
            | C::SetTapAction { .. }
            | C::SetIndependentMicActive(_)
            | C::SetIndependentMicMode(_)
            | C::SyncTime(_) => return None,
        };
        Some(Self(remote))
    }

    /// The command for the holder's session.
    pub fn command(&self) -> Command {
        match self.0 {
            Remote::SetNoiseMode(mode) => Command::SetNoiseMode(mode.into()),
            Remote::SetAncLevel(level) => Command::SetAncLevel(level),
            Remote::SetTransparencyLevel(level) => Command::SetTransparencyLevel(level),
            Remote::SetEqPreset(preset) => Command::SetEqPreset(preset),
            Remote::SetBassBoost(level) => Command::SetBassBoost(level),
            Remote::SetGameMode(on) => Command::SetGameMode(on),
            Remote::SetSpatialAudio(on) => Command::SetSpatialAudio(on),
            Remote::SetSpatialMode(mode) => Command::SetSpatialMode(mode.into()),
            Remote::SetSpatialContent(content) => Command::SetSpatialContent(content.into()),
            Remote::FindDevice(target) => Command::FindDevice(target.into()),
        }
    }
}

/// How the holder's session ended a write, as `rose_session` says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Confirmed,
    Mismatch,
    Unconfirmed,
    Written,
    /// The model does not offer the control or the value.
    Invalid(String),
    Firmware {
        min_firmware: u32,
        current: Option<u32>,
    },
    Transport(String),
    Closed,
}

impl Outcome {
    pub fn of(result: Result<WriteOutcome, CommandError>) -> Self {
        match result {
            Ok(WriteOutcome::Confirmed) => Self::Confirmed,
            Ok(WriteOutcome::Mismatch) => Self::Mismatch,
            Ok(WriteOutcome::Unconfirmed) => Self::Unconfirmed,
            Ok(WriteOutcome::Written | WriteOutcome::Superseded) => Self::Written,
            Err(
                e @ (CommandError::NotOffered(_)
                | CommandError::NotAnOption(_)
                | CommandError::Encode(_)),
            ) => Self::Invalid(e.to_string()),
            Err(CommandError::Firmware { min_firmware, current }) => {
                Self::Firmware { min_firmware, current }
            }
            Err(CommandError::Transport(e)) => Self::Transport(e.to_string()),
            Err(CommandError::Closed) => Self::Closed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogKind {
    Tx,
    Rx,
    Undecoded,
}

/// One line of the holder's raw protocol log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRecord {
    pub kind: LogKind,
    /// Milliseconds since the holder's session started.
    pub at_ms: u32,
    /// The bytes, lowercase hex.
    pub hex: String,
    pub note: Option<String>,
}

/// What the holder did with a [`RemoteCommand`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Executed {
    pub outcome: Outcome,
    /// The lines the holder's session logged during the write, oldest first;
    /// at most [`Executed::LOG_LINES`], the latest kept.
    pub log: Vec<LogRecord>,
}

impl Executed {
    pub const LOG_LINES: usize = 40;
}

/// Why [`crate::Handle::command`] did not reach a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    /// This host holds the headphone: send to its own session.
    Here,
    /// No online member holds the headphone.
    NoHolder,
    Unreachable(PeerId),
    /// The holder is in a handoff.
    Busy(PeerId),
    /// The holder no longer holds the headphone.
    NotHolding(PeerId),
    /// The holder closed the conversation without an answer: a build without
    /// remote control.
    Outdated(PeerId),
    /// No answer in time; the write may still have happened.
    Timeout(PeerId),
    /// The node has stopped.
    Stopped,
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Here => f.write_str("the headphone is on this host"),
            Self::NoHolder => f.write_str("no online member holds the headphone"),
            Self::Unreachable(p) => write!(f, "{p} cannot be reached"),
            Self::Busy(p) => write!(f, "{p} is in a handoff"),
            Self::NotHolding(p) => write!(f, "{p} no longer holds the headphone"),
            Self::Outdated(p) => write!(f, "{p} runs a version without remote control"),
            Self::Timeout(p) => write!(f, "{p} did not answer in time"),
            Self::Stopped => f.write_str("handoff stopped"),
        }
    }
}

impl std::error::Error for RemoteError {}
