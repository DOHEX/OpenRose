//! The device state the session publishes. Every value comes from a decoded
//! device report; writes never set a value directly.

use std::time::Instant;

use rose_proto::{BatteryCell, Capability, TouchSlot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Link up, handshake being sent.
    Handshaking,
    /// At least one frame decoded to a known event.
    Responding,
    /// Every capability the model offers has a value, or re-query rounds ran out.
    Loaded,
    /// The link closed; the state is the last known snapshot.
    Closed,
}

/// The last reported value of one capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reported<T> {
    pub value: T,
    pub at: Instant,
}

/// One battery report. Each cell carries when the device reported it: a case
/// cell kept from an earlier report or session (`ModelSpec::keeps_case_battery`)
/// keeps that report's `at`, older than the snapshot's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Battery {
    pub left: Option<Reported<BatteryCell>>,
    pub right: Option<Reported<BatteryCell>>,
    pub case: Option<Reported<BatteryCell>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Firmware {
    pub raw: Vec<u8>,
    pub display: String,
    /// `display` as RoseLink's integer for threshold comparison, if it parses.
    pub number: Option<u32>,
}

pub use crate::setting::Values;

/// `TouchSlot` as an ordered map key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TouchSlotKey {
    /// 0 = left / first key group, 1 = right / second.
    pub side: u8,
    /// 0 single, 1 double, 2 triple, 3 long.
    pub gesture: u8,
}

impl From<TouchSlot> for TouchSlotKey {
    fn from(s: TouchSlot) -> Self {
        use rose_proto::{Gesture, Side};
        Self {
            side: match s.side {
                Side::Left => 0,
                Side::Right => 1,
            },
            gesture: match s.gesture {
                Gesture::Single => 0,
                Gesture::Double => 1,
                Gesture::Triple => 2,
                Gesture::Long => 3,
            },
        }
    }
}

/// What happened to a write, as far as the device told us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The device reported the requested value afterwards.
    Confirmed,
    /// The device reported a different value afterwards.
    Mismatch,
    /// Written, but no report for the capability arrived, even after the
    /// session re-queried it.
    Unconfirmed,
    /// Written; the device never reports what this command sets (find
    /// device, time sync), so writing it is the whole outcome.
    Written,
    /// A newer write to the same setting replaced this one before it settled.
    Superseded,
}

/// One entry of the raw protocol log (diagnostics page, bug reports).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEntry {
    Tx {
        at: Instant,
        frame: Vec<u8>,
        /// Compact protocol summary of why this frame was sent, when known.
        summary: Option<String>,
    },
    Rx {
        at: Instant,
        chunk: Vec<u8>,
        /// Compact summary of the events decoded from this chunk, when any.
        summary: Option<String>,
    },
    /// A decoded record the codec kept as `Unknown` / `Malformed`.
    Undecoded { at: Instant, event: rose_proto::Event },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    pub model: &'static rose_proto::ModelSpec,
    pub phase: Phase,
    pub values: Values,
    /// Capabilities with a write in flight (sent, outcome not yet known).
    pub pending: Vec<Capability>,
}
