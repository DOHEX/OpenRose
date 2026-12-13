//! RS Common V2 wire format: frame layouts in both directions, the field ID
//! table and the value tables both directions share. The codec and the
//! simulated headphone read this module and nothing else for these facts.
//!
//! * TX frame: `FF SS LL BODY CC AA`. `SS` starts at 0 and advances by one per
//!   frame, wrapping at 256; `LL = len(BODY)`; `CC = sum8(FF SS LL BODY)`.
//!   `BODY` is `<field> <value…>` for a setter and `FA <field>…` for a query.
//! * RX frame: `DD HH [L T V…]… CS AA`. `L = 1 + len(V)`, so a record is
//!   `L + 1` bytes; `HH` is carried but never read. `AA` may occur inside `V`,
//!   so frame ends are found by LTV walking plus checksum, never by splitting
//!   on `AA`.
//! * `CS` is either `sum8(frame[0..n-2])` (whole frame) or `sum8(frame[2..n-2])`
//!   (LTV area only).
//! * `L = 00` is RoseLink's compatibility case: the record's `V` extends to the
//!   checksum. Unlike RoseLink the codec still verifies `CS` for it.
//!
//! A report carries the same field ID the setter and the query use.

use crate::families::sum8;
use crate::{
    Capability, FindTarget, Frame, Gesture, ModelSpec, NoiseMode, PromptLanguage, Side,
    SpatialContent, SpatialMode, TouchSlot,
};

pub(super) const TX_HEAD: u8 = 0xff;
pub(super) const RX_HEAD: u8 = 0xdd;
pub(super) const TAIL: u8 = 0xaa;

/// First BODY byte of a query: `FA <field>…`. The headphone answers with one
/// record per field.
pub(super) const QUERY: u8 = 0xfa;

/// Field IDs. The same ID names a field in setters, queries and reports.
pub(super) mod field {
    pub(in super::super) const TOUCH_ACTIONS: u8 = 0x01;
    pub(in super::super) const TOUCH_ENABLED: u8 = 0x07;
    pub(in super::super) const EAR_DETECTION: u8 = 0x08;
    pub(in super::super) const NOISE_MODE: u8 = 0x09;
    pub(in super::super) const BATTERY: u8 = 0x0c;
    pub(in super::super) const FIRMWARE: u8 = 0x0d;
    pub(in super::super) const GAME_MODE: u8 = 0x0e;
    pub(in super::super) const EQ: u8 = 0x2a;
    pub(in super::super) const AUDIO_MODE: u8 = 0x2b;
    pub(in super::super) const ANC_LEVEL: u8 = 0x2c;
    pub(in super::super) const TRANSPARENCY_LEVEL: u8 = 0x2d;
    pub(in super::super) const PROMPT_VOLUME: u8 = 0x2e;
    pub(in super::super) const FIND_DEVICE: u8 = 0x2f;
    pub(in super::super) const PROMPT_LANGUAGE: u8 = 0x31;
    pub(in super::super) const MULTIPOINT: u8 = 0x32;
    pub(in super::super) const SPATIAL_AUDIO: u8 = 0x33;
    pub(in super::super) const TIME_SYNC: u8 = 0x35;
    pub(in super::super) const ANC_CYCLE: u8 = 0x36;
    pub(in super::super) const SPATIAL_MODE: u8 = 0x38;
    pub(in super::super) const EAR_ADAPTIVE: u8 = 0x3a;
    pub(in super::super) const TAP_ENABLED: u8 = 0x3b;
    pub(in super::super) const TAP_ACTIONS: u8 = 0x3c;
    pub(in super::super) const SPATIAL_CONTENT: u8 = 0x3d;
    pub(in super::super) const CUSTOM_EQ: u8 = 0x3e;
    pub(in super::super) const GAIN_LEVEL: u8 = 0x45;
    pub(in super::super) const HEARING_PROTECTION: u8 = 0x46;
    pub(in super::super) const INDEPENDENT_MIC: u8 = 0x49;
}

/// `2A` presets that carry a second value byte: custom EQ selected, and bass
/// boost followed by its level.
pub(super) const EQ_CUSTOM: u8 = 0x04;
pub(super) const EQ_BASS_BOOST: u8 = 0x05;

/// First value byte of `49`: which independent-mic flag the next byte sets.
pub(super) const MIC_ACTIVE: u8 = 0x00;
pub(super) const MIC_MODE: u8 = 0x01;

/// `getInfo` of RoseLink 3.8.0: used when the model has no per-panel list.
const LEGACY_INFO_IDS: [u8; 29] = [
    0x01, 0x07, 0x08, 0x09, 0x0c, 0x0d, 0x0e, 0x12, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x31, 0x32,
    0x33, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3f, 0x45, 0x46, 0x49,
];

/// The field IDs the handshake `FA` query lists for `model`.
pub(super) fn info_ids(model: &ModelSpec) -> &[u8] {
    if model.init_query_ids.is_empty() { &LEGACY_INFO_IDS } else { model.init_query_ids }
}

/// `FA` field IDs RoseLink's panels read for a capability
/// (`3.8.6-model-delta.md`, `widget_model.dart` queryCommands). Empty when the
/// capability has no queryable field.
pub(super) fn query_ids(capability: Capability) -> &'static [u8] {
    use field::*;
    match capability {
        Capability::Battery => &[BATTERY],
        Capability::Firmware => &[FIRMWARE],
        Capability::NoiseMode => &[NOISE_MODE],
        Capability::AncLevel => &[ANC_LEVEL],
        Capability::TransparencyLevel => &[TRANSPARENCY_LEVEL],
        Capability::AncCycle => &[ANC_CYCLE],
        Capability::EqPreset | Capability::BassBoost => &[EQ],
        Capability::CustomEq => &[CUSTOM_EQ],
        Capability::GameMode => &[GAME_MODE],
        Capability::Multipoint => &[MULTIPOINT],
        Capability::AudioMode => &[AUDIO_MODE],
        Capability::TouchEnabled => &[TOUCH_ENABLED],
        Capability::TouchActions => &[TOUCH_ACTIONS],
        Capability::EarDetection => &[EAR_DETECTION],
        Capability::PromptVolume => &[PROMPT_VOLUME],
        Capability::PromptLanguage => &[PROMPT_LANGUAGE],
        Capability::FindDevice => &[FIND_DEVICE],
        Capability::GainLevel => &[GAIN_LEVEL],
        Capability::HearingProtection => &[HEARING_PROTECTION],
        Capability::SpatialAudio => &[SPATIAL_AUDIO, SPATIAL_MODE, SPATIAL_CONTENT],
        Capability::EarAdaptive => &[EAR_ADAPTIVE],
        Capability::TapControl => &[TAP_ENABLED, TAP_ACTIONS],
        Capability::IndependentMic => &[INDEPENDENT_MIC],
        Capability::HideSearch | Capability::TimeSync => &[],
    }
}

/// The BODY of an `FA` query for `ids`.
pub(super) fn query_body(ids: &[u8]) -> Vec<u8> {
    [&[QUERY][..], ids].concat()
}

/// `FF SS LL BODY CC AA`. `body` must be 1..=255 bytes.
pub(super) fn tx_frame(seq: u8, body: &[u8]) -> Frame {
    debug_assert!((1..=255).contains(&body.len()));
    let mut frame = Vec::with_capacity(body.len() + 5);
    frame.extend_from_slice(&[TX_HEAD, seq, body.len() as u8]);
    frame.extend_from_slice(body);
    frame.push(sum8(&frame));
    frame.push(TAIL);
    frame
}

/// Splits a host frame into its sequence number and BODY; `None` when `frame`
/// is not exactly one valid TX frame.
#[cfg(any(test, feature = "sim"))]
pub(super) fn parse_tx(frame: &[u8]) -> Option<(u8, &[u8])> {
    let [TX_HEAD, seq, len, rest @ ..] = frame else {
        return None;
    };
    let len = usize::from(*len);
    let [body @ .., cc, TAIL] = rest else {
        return None;
    };
    let checked = &frame[..frame.len() - 2];
    (body.len() == len && sum8(checked) == *cc).then_some((*seq, body))
}

/// Which bytes of an RX frame its `CS` covers.
#[cfg(any(test, feature = "sim"))]
#[derive(Clone, Copy)]
pub(super) enum Checksum {
    Whole,
    #[cfg(test)]
    Records,
}

/// One `L T V…` record.
#[cfg(any(test, feature = "sim"))]
pub(super) fn record(tag: u8, value: &[u8]) -> Vec<u8> {
    debug_assert!(value.len() < 255);
    [&[value.len() as u8 + 1, tag][..], value].concat()
}

/// `DD 00 <records> CS AA` around already built records (see [`record`]).
#[cfg(any(test, feature = "sim"))]
pub(super) fn rx_frame(records: &[u8], checksum: Checksum) -> Vec<u8> {
    let mut frame = vec![RX_HEAD, 0x00];
    frame.extend_from_slice(records);
    frame.push(match checksum {
        Checksum::Whole => sum8(&frame),
        #[cfg(test)]
        Checksum::Records => sum8(records),
    });
    frame.push(TAIL);
    frame
}

/// Finds the shortest prefix of `buf` (which starts with `DD`) that is a valid
/// frame. Returns its length and the `(start, end)` range of each record
/// (`L T V`, relative to `buf`).
pub(super) fn frame_at(buf: &[u8]) -> Option<(usize, Vec<(usize, usize)>)> {
    (5..buf.len()).filter(|&i| buf[i] == TAIL).find_map(|i| {
        let records = walk(&buf[..=i])?;
        Some((i + 1, records))
    })
}

/// Validates one complete candidate `DD HH … CS AA` and splits it into records.
fn walk(frame: &[u8]) -> Option<Vec<(usize, usize)>> {
    let n = frame.len();
    if n < 6 || frame[0] != RX_HEAD || frame[n - 1] != TAIL {
        return None;
    }
    let cs = frame[n - 2];
    if sum8(&frame[..n - 2]) != cs && sum8(&frame[2..n - 2]) != cs {
        return None;
    }
    let stop = n - 2;
    let mut records = Vec::new();
    let mut pos = 2;
    while pos < stop {
        if stop - pos < 2 {
            return None;
        }
        let len = frame[pos] as usize;
        let end = if len == 0 { stop } else { pos + 1 + len };
        if end > stop {
            return None;
        }
        records.push((pos, end));
        pos = end;
    }
    Some(records)
}

pub(super) fn noise_mode_wire(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Anc => 1,
        NoiseMode::Normal => 2,
        NoiseMode::Transparency => 3,
        NoiseMode::Wind => 4,
        NoiseMode::AutoAnc => 5,
        NoiseMode::DeepAnc => 6,
        NoiseMode::DynamicAnc => 7,
    }
}

pub(super) fn noise_mode(wire: u8) -> Option<NoiseMode> {
    Some(match wire {
        1 => NoiseMode::Anc,
        2 => NoiseMode::Normal,
        3 => NoiseMode::Transparency,
        4 => NoiseMode::Wind,
        5 => NoiseMode::AutoAnc,
        6 => NoiseMode::DeepAnc,
        7 => NoiseMode::DynamicAnc,
        _ => return None,
    })
}

/// The modes `36` carries a flag for, in flag order.
pub(super) const ANC_CYCLE_ORDER: [NoiseMode; 4] =
    [NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency];

/// Slot ID of a touch or tap binding: `00` left / `10` right, plus 1 single,
/// 2 double, 3 triple, 4 long.
pub(super) fn touch_slot_id(slot: TouchSlot) -> u8 {
    let base = match slot.side {
        Side::Left => 0x00,
        Side::Right => 0x10,
    };
    let gesture = match slot.gesture {
        Gesture::Single => 1,
        Gesture::Double => 2,
        Gesture::Triple => 3,
        Gesture::Long => 4,
    };
    base + gesture
}

pub(super) fn touch_slot(id: u8) -> Option<TouchSlot> {
    let side = match id >> 4 {
        0 => Side::Left,
        1 => Side::Right,
        _ => return None,
    };
    let gesture = match id & 0x0f {
        1 => Gesture::Single,
        2 => Gesture::Double,
        3 => Gesture::Triple,
        4 => Gesture::Long,
        _ => return None,
    };
    Some(TouchSlot { side, gesture })
}

pub(super) fn spatial_mode_wire(mode: SpatialMode) -> u8 {
    match mode {
        SpatialMode::Off => 0,
        SpatialMode::HeadTracking => 1,
        SpatialMode::Fixed => 2,
    }
}

pub(super) fn spatial_mode(wire: u8) -> Option<SpatialMode> {
    Some(match wire {
        0 => SpatialMode::Off,
        1 => SpatialMode::HeadTracking,
        2 => SpatialMode::Fixed,
        _ => return None,
    })
}

pub(super) fn spatial_content_wire(content: SpatialContent) -> u8 {
    match content {
        SpatialContent::Tv => 0,
        SpatialContent::Music => 1,
        SpatialContent::Movie => 2,
        SpatialContent::Game => 3,
    }
}

pub(super) fn spatial_content(wire: u8) -> Option<SpatialContent> {
    Some(match wire {
        0 => SpatialContent::Tv,
        1 => SpatialContent::Music,
        2 => SpatialContent::Movie,
        3 => SpatialContent::Game,
        _ => return None,
    })
}

/// App EQ value → `2A` wire value. The two lists agree except that 0 (POP) and
/// 1 (HIFI) are swapped. 5 (bass boost) has no standalone wire value.
pub(super) fn eq_preset_wire(value: u8) -> Option<u8> {
    match value {
        0 => Some(1),
        1 => Some(0),
        2 | 3 | 4 | 6 | 0xa0..=0xa4 => Some(value),
        _ => None,
    }
}

/// One-byte `2A` wire value → app EQ value: the 00/01 swap RoseLink applies on
/// display; every other value is kept.
pub(super) fn eq_preset(wire: u8) -> u8 {
    match wire {
        0 => 1,
        1 => 0,
        other => other,
    }
}

/// Custom EQ band byte: bit 7 is the sign, the low 7 bits the magnitude.
pub(super) fn eq_gain_wire(gain: i8) -> u8 {
    gain.unsigned_abs() | if gain < 0 { 0x80 } else { 0 }
}

pub(super) fn eq_gain(byte: u8) -> i8 {
    let magnitude = (byte & 0x7f) as i8;
    if byte & 0x80 != 0 { -magnitude } else { magnitude }
}

pub(super) fn find_target_wire(target: FindTarget) -> u8 {
    match target {
        FindTarget::Left => 1,
        FindTarget::Right => 2,
        FindTarget::Both => 3,
        FindTarget::Stop => 4,
    }
}

pub(super) fn prompt_language_wire(language: PromptLanguage) -> u8 {
    match language {
        PromptLanguage::Chinese => 0,
        PromptLanguage::English => 1,
    }
}

pub(super) fn prompt_language(wire: u8) -> Option<PromptLanguage> {
    Some(match wire {
        0 => PromptLanguage::Chinese,
        1 => PromptLanguage::English,
        _ => return None,
    })
}
