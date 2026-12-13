//! One control session per connected headphone.
//!
//! [`start`] spawns the session task on the current Tokio runtime. The task
//! owns the link and drives the sans-I/O session core, which owns the codec:
//! it sends the model's handshake, paces writes (`Transport::write_gap_ms`
//! after each write completes, plus each `InitStep::delay_ms`), feeds
//! notifications to the codec, folds events into [`DeviceState`], re-queries
//! capabilities still missing every 1800 ms for at most 4 rounds, and
//! confirms writes against later reports.
//!
//! The session never resends a setter on its own, and never shows a written
//! value as the device's state.

mod engine;
pub mod link;
mod mac;
mod session;
mod setting;
pub mod state;

use std::fmt;

use rose_proto::{BatteryCell, Capability, Command, EncodeError, ModelSpec};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

pub use link::{FrameWriter, Link, TransportError, WriteFuture};
pub use mac::{Mac, ParseMacError};
pub use setting::{admit, capability_of};
pub use state::{
    Battery, DeviceState, Firmware, LogEntry, Phase, Reported, TouchSlotKey, Values, WriteOutcome,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    /// The model's configuration does not expose this capability.
    NotOffered(Capability),
    /// The written value is not one the model lists for this capability.
    NotAnOption(Capability),
    Encode(EncodeError),
    /// The model needs firmware `min_firmware` or newer for this; `current`
    /// is `None` while the firmware version has not been reported.
    Firmware {
        min_firmware: u32,
        current: Option<u32>,
    },
    Transport(TransportError),
    /// The session has ended.
    Closed,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOffered(c) => write!(f, "model does not offer {c:?}"),
            Self::NotAnOption(c) => write!(f, "value is not one the model offers for {c:?}"),
            Self::Encode(e) => e.fmt(f),
            Self::Firmware { min_firmware, current } => match current {
                Some(c) => write!(f, "needs firmware {min_firmware}, device has {c}"),
                None => write!(f, "needs firmware {min_firmware}, version not read yet"),
            },
            Self::Transport(e) => e.fmt(f),
            Self::Closed => f.write_str("session closed"),
        }
    }
}

impl std::error::Error for CommandError {}

pub(crate) enum Request {
    Send(Command, oneshot::Sender<Result<WriteOutcome, CommandError>>),
    Refresh(oneshot::Sender<Result<(), CommandError>>),
    Close,
}

/// Cheap to clone; all clones talk to the same session task.
#[derive(Clone)]
pub struct SessionHandle {
    requests: mpsc::Sender<Request>,
    state: watch::Receiver<DeviceState>,
}

impl SessionHandle {
    pub fn model(&self) -> &'static ModelSpec {
        self.state.borrow().model
    }

    /// The latest state; `changed()` on the receiver waits for the next.
    pub fn state(&self) -> watch::Receiver<DeviceState> {
        self.state.clone()
    }

    /// Admits the command (capability offered, value from the model's
    /// lists), gates on firmware threshold, encodes, queues the frames, and
    /// resolves once the outcome is known (bounded wait: write complete + up
    /// to ~2 s for a report, one re-query included).
    pub async fn send(&self, command: Command) -> Result<WriteOutcome, CommandError> {
        let (tx, rx) = oneshot::channel();
        self.requests.send(Request::Send(command, tx)).await.map_err(|_| CommandError::Closed)?;
        rx.await.map_err(|_| CommandError::Closed)?
    }

    /// Asks the device to report again every capability it reports on
    /// request; resolves when the queries are written (not answered).
    pub async fn refresh(&self) -> Result<(), CommandError> {
        let (tx, rx) = oneshot::channel();
        self.requests.send(Request::Refresh(tx)).await.map_err(|_| CommandError::Closed)?;
        rx.await.map_err(|_| CommandError::Closed)?
    }

    /// Ends the session; pending queue entries fail with `Closed`. The
    /// platform still owns disconnecting the link.
    pub async fn close(&self) {
        let _ = self.requests.send(Request::Close).await;
    }
}

/// Starts a session for `model` on `link`. Must be called inside a Tokio
/// runtime.
///
/// `saved_case` is the case cell an earlier session of this device left
/// (see [`ModelSpec::keeps_case_battery`]); a battery report without a current
/// case level shows it until the device reports one.
///
/// The returned receiver is the session's raw protocol log, subscribed before
/// the task started, so it holds every entry from the first handshake frame
/// on. It closes when the session ends.
pub fn start(
    model: &'static ModelSpec,
    link: Link,
    saved_case: Option<Reported<BatteryCell>>,
) -> (SessionHandle, broadcast::Receiver<LogEntry>) {
    engine::spawn(model, link, saved_case)
}
