//! The boundary between the session and a platform's Bluetooth stack.
//!
//! A platform crate discovers the device, connects, binds the model's control
//! characteristics (or SPP socket), subscribes to notifications, and hands the
//! session a [`Link`]. Reconnecting is the platform's job: when the link
//! drops it closes `notifications`, and a new session is started on the new
//! link.

use std::fmt;
use std::pin::Pin;

use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The link is gone; the session ends.
    Disconnected,
    /// This write failed; the link may still be usable.
    Write(String),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disconnected => f.write_str("link disconnected"),
            Self::Write(e) => write!(f, "write failed: {e}"),
        }
    }
}

impl std::error::Error for TransportError {}

pub type WriteFuture<'a> = Pin<Box<dyn Future<Output = Result<(), TransportError>> + Send + 'a>>;

/// Writes one complete frame. Resolves when the platform reports the write
/// done (GATT write response, or queued for write-without-response). That is
/// "write complete", never "device applied". It resolves within a bound the
/// writer sets (5 s on every platform), with `TransportError::Write` past it:
/// the session keeps no deadline of its own while a write is in flight.
pub trait FrameWriter: Send + 'static {
    fn write<'a>(&'a mut self, frame: &'a [u8]) -> WriteFuture<'a>;
}

/// A connected, subscribed control channel.
pub struct Link {
    pub writer: Box<dyn FrameWriter>,
    /// One item per notification (or socket read). Closed when the link drops.
    pub notifications: mpsc::Receiver<Vec<u8>>,
}
