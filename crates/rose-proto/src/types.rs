//! Semantic commands and events shared by every family.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoiseMode {
    Anc,
    /// RoseLink "normal": noise control off.
    Normal,
    Transparency,
    Wind,
    AutoAnc,
    DeepAnc,
    DynamicAnc,
}

/// A key group. For TWS it is the earbud; for headsets and speakers it is the
/// first / second key group RoseLink lists (e.g. Swift 2 "function −/+",
/// HeadFeel power key / ANC key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// RoseLink `TouchCtlType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gesture {
    Single,
    Double,
    Triple,
    Long,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TouchSlot {
    pub side: Side,
    pub gesture: Gesture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FindTarget {
    Left,
    Right,
    /// Whatever RoseLink's "both" button sends for the model (i5 sends the
    /// left command).
    Both,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PromptLanguage {
    Chinese,
    English,
}

/// Spatial-audio head tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpatialMode {
    Off,
    Fixed,
    HeadTracking,
}

/// Spatial-audio content profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpatialContent {
    Music,
    Movie,
    Game,
    Tv,
}

/// Wall-clock time in the host's time zone. The codec does not read clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// A request to change device state. Values follow the crate-level rules:
/// option-list values are RoseLink app values, levels are RoseLink UI values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    SetNoiseMode(NoiseMode),
    SetAncLevel(u8),
    SetTransparencyLevel(u8),
    /// Modes taking part in the touch-cycle; order irrelevant.
    SetAncCycle(Vec<NoiseMode>),
    SetEqPreset(u8),
    /// Per-band gains in dB, in the model's band order.
    SetCustomEq(Vec<i8>),
    SetBassBoost(u8),
    SetGameMode(bool),
    SetMultipoint(bool),
    SetAudioMode(u8),
    SetTouchEnabled(bool),
    SetTouchAction {
        slot: TouchSlot,
        action: u8,
    },
    SetEarDetection(bool),
    SetPromptVolume(u8),
    SetPromptLanguage(PromptLanguage),
    FindDevice(FindTarget),
    SetGainLevel(u8),
    SetHearingProtection(u8),
    SetHideSearch(bool),
    SetSpatialAudio(bool),
    SetSpatialMode(SpatialMode),
    SetSpatialContent(SpatialContent),
    SetEarAdaptive(bool),
    SetTapEnabled(bool),
    SetTapAction {
        slot: TouchSlot,
        action: u8,
    },
    SetIndependentMicActive(bool),
    SetIndependentMicMode(bool),
    /// Host local time, sent after the handshake to models with
    /// [`crate::Capability::TimeSync`].
    SyncTime(LocalTime),
}

/// One battery reading. `raw` is the wire byte; `percent` is `None` when the
/// device marked the slot as unavailable (e.g. `FF`) or the value is out of
/// range; `charging` / `in_case` are `None` when the family does not report
/// them (RS Common V2 bit 7 is "in case", not "charging").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryCell {
    pub raw: u8,
    pub percent: Option<u8>,
    pub charging: Option<bool>,
    pub in_case: Option<bool>,
}

/// State reported by the device. A decoded event means the device sent it;
/// it is never synthesized from a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Battery {
        left: Option<BatteryCell>,
        right: Option<BatteryCell>,
        case: Option<BatteryCell>,
    },
    /// `display` follows RoseLink's rendering (e.g. i5 `[1,2,5]` → "125").
    Firmware {
        raw: Vec<u8>,
        display: String,
    },
    NoiseMode(NoiseMode),
    AncLevel(u8),
    TransparencyLevel(u8),
    AncCycle(Vec<NoiseMode>),
    EqPreset(u8),
    CustomEq(Vec<i8>),
    BassBoost(u8),
    GameMode(bool),
    Multipoint(bool),
    AudioMode(u8),
    TouchEnabled(bool),
    TouchActions(Vec<(TouchSlot, u8)>),
    EarDetection(bool),
    PromptVolume(u8),
    PromptLanguage(PromptLanguage),
    /// Find-device ringing state; `None` means the report did not cover that
    /// side.
    FindStatus {
        left: Option<bool>,
        right: Option<bool>,
    },
    GainLevel(u8),
    HearingProtection(u8),
    HideSearch(bool),
    SpatialAudio(bool),
    SpatialMode(SpatialMode),
    SpatialContent(SpatialContent),
    EarAdaptive(bool),
    TapEnabled(bool),
    TapActions(Vec<(TouchSlot, u8)>),
    IndependentMicActive(bool),
    IndependentMicMode(bool),
    /// The device acknowledged a setter (`key` = the family's command key,
    /// e.g. ZT group/op `02 81`). It carries no state: the value still comes
    /// from the matching report.
    Acknowledged {
        key: Vec<u8>,
    },
    /// A well-formed record this codec does not interpret. `key` is the
    /// family's dispatch key (tag, group/op, …); `raw` is the full record.
    Unknown {
        key: Vec<u8>,
        raw: Vec<u8>,
    },
    /// Bytes that could not be framed or parsed; kept for diagnostics.
    Malformed {
        raw: Vec<u8>,
        reason: &'static str,
    },
}
