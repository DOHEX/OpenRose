//! The device state the session publishes. Every value comes from a decoded
//! device report; writes never set a value directly.

use std::collections::BTreeMap;
use std::time::Instant;

use rose_proto::{
    BatteryCell, Capability, NoiseMode, PromptLanguage, SpatialContent, SpatialMode, TouchSlot,
};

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

/// One battery report. Each cell carries when the device reported it: an RS
/// Common V2 case cell kept from an earlier report keeps that report's `at`,
/// older than the snapshot's.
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

/// Values as reported. `None` = not reported in this session yet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    pub battery: Option<Reported<Battery>>,
    pub firmware: Option<Reported<Firmware>>,
    pub noise_mode: Option<Reported<NoiseMode>>,
    pub anc_level: Option<Reported<u8>>,
    pub transparency_level: Option<Reported<u8>>,
    pub anc_cycle: Option<Reported<Vec<NoiseMode>>>,
    pub eq_preset: Option<Reported<u8>>,
    pub custom_eq: Option<Reported<Vec<i8>>>,
    pub bass_boost: Option<Reported<u8>>,
    pub game_mode: Option<Reported<bool>>,
    pub multipoint: Option<Reported<bool>>,
    pub audio_mode: Option<Reported<u8>>,
    pub touch_enabled: Option<Reported<bool>>,
    /// Merged across reports: a partial report updates only its slots.
    pub touch_actions: Option<Reported<BTreeMap<TouchSlotKey, u8>>>,
    pub ear_detection: Option<Reported<bool>>,
    pub prompt_volume: Option<Reported<u8>>,
    pub prompt_language: Option<Reported<PromptLanguage>>,
    pub find_left: Option<Reported<bool>>,
    pub find_right: Option<Reported<bool>>,
    pub gain_level: Option<Reported<u8>>,
    pub hearing_protection: Option<Reported<u8>>,
    pub hide_search: Option<Reported<bool>>,
    pub spatial_audio: Option<Reported<bool>>,
    pub spatial_mode: Option<Reported<SpatialMode>>,
    pub spatial_content: Option<Reported<SpatialContent>>,
    pub ear_adaptive: Option<Reported<bool>>,
    pub tap_enabled: Option<Reported<bool>>,
    pub tap_actions: Option<Reported<BTreeMap<TouchSlotKey, u8>>>,
    pub independent_mic_active: Option<Reported<bool>>,
    pub independent_mic_mode: Option<Reported<bool>>,
}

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
    /// session re-queried it (or the family has no read-back).
    Unconfirmed,
}

/// One entry of the raw protocol log (diagnostics page, bug reports).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEntry {
    Tx {
        at: Instant,
        frame: Vec<u8>,
    },
    Rx {
        at: Instant,
        chunk: Vec<u8>,
    },
    /// A decoded record the codec kept as `Unknown` / `Malformed`.
    Undecoded {
        at: Instant,
        event: rose_proto::Event,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    pub model: &'static rose_proto::ModelSpec,
    pub phase: Phase,
    pub values: Values,
    /// Capabilities with a write in flight (sent, outcome not yet known).
    pub pending: Vec<Capability>,
}
