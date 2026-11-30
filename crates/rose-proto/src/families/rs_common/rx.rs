//! RX side of the RS Common codec.
//!
//! RoseLink hex-encodes each notification and slices fixed character ranges.
//! With two characters per byte the ranges are: tag = byte 3, first value
//! nibble = low nibble of byte 4, battery = bytes 4..7, firmware = low nibbles
//! of bytes 4..7, key actions = low nibbles of bytes 5, 7, 9, 15, 17, 19
//! (characters 11, 15, 19, 31, 35, 39). This module splits notifications into
//! `FF SS LL TAG VALUE.. [AA]` records and reads the same fields from the byte
//! positions; value nibbles are masked like RoseLink's single-character reads.

use crate::{
    BatteryCell, Event, Gesture, ModelSpec, NoiseMode, Side, TouchSlot,
};

use super::{END, START};

mod tag {
    pub const KEYS: u8 = 0x01;
    pub const TOUCH: u8 = 0x07;
    pub const EAR_DETECTION: u8 = 0x08;
    pub const NOISE_MODE: u8 = 0x09;
    pub const BATTERY: u8 = 0x0C;
    pub const FIRMWARE: u8 = 0x0D;
    pub const GAME: u8 = 0x0E;
    pub const EQ: u8 = 0x2A;
    pub const AUDIO: u8 = 0x2B;
    pub const ANC_LEVEL: u8 = 0x2C;
    pub const TRANS_LEVEL: u8 = 0x2D;
    pub const PROMPT_VOLUME: u8 = 0x2E;
    pub const SPATIAL_AUDIO: u8 = 0x33;
}

/// Payload byte indices (BODY byte 0 is the tag) of the key action nibbles, in
/// RoseLink order: left single/double/triple, right single/double/triple.
const KEY_ACTIONS: [(Side, Gesture, usize); 6] = [
    (Side::Left, Gesture::Single, 1),
    (Side::Left, Gesture::Double, 3),
    (Side::Left, Gesture::Triple, 5),
    (Side::Right, Gesture::Single, 11),
    (Side::Right, Gesture::Double, 13),
    (Side::Right, Gesture::Triple, 15),
];
/// Payload length that covers the left key group / all six actions.
const KEYS_LEFT_LEN: usize = 6;
const KEYS_ALL_LEN: usize = 16;

enum Split<'a> {
    /// A record: bytes consumed from the chunk and its BODY (`TAG VALUE..`).
    Record { consumed: usize, body: &'a [u8] },
    Bad { consumed: usize, reason: &'static str },
}

/// Cuts the first frame off `rest`, which starts with `FF`.
///
/// `LL` is trusted when it lands on an `AA` or on the next `FF` (or on the end
/// of the chunk). Otherwise the rest of the notification is one frame, as in
/// RoseLink, which never looks at `LL`.
fn split(rest: &[u8]) -> Split<'_> {
    if rest.len() < 3 {
        return Split::Bad { consumed: rest.len(), reason: "truncated frame header" };
    }
    let body_len = usize::from(rest[2]);
    let body_end = 3 + body_len;
    if body_len == 0 {
        let consumed = if rest.get(3) == Some(&END) { 4 } else { 3 };
        return Split::Bad { consumed, reason: "frame with empty body" };
    }
    match rest.get(body_end) {
        Some(&END) => Split::Record { consumed: body_end + 1, body: &rest[3..body_end] },
        Some(&START) => Split::Record { consumed: body_end, body: &rest[3..body_end] },
        None if rest.len() == body_end => Split::Record { consumed: body_end, body: &rest[3..] },
        _ => {
            // Length byte disagrees with the data: one frame to the end of the chunk.
            let end = if rest.last() == Some(&END) { rest.len() - 1 } else { rest.len() };
            Split::Record { consumed: rest.len(), body: &rest[3..end.max(3)] }
        }
    }
}

pub(super) fn decode(model: &ModelSpec, chunk: &[u8]) -> Vec<Event> {
    let mut events = Vec::new();
    let mut pos = 0;
    while pos < chunk.len() {
        let rest = &chunk[pos..];
        if rest[0] != START {
            let skip = rest.iter().position(|&b| b == START).unwrap_or(rest.len());
            events.push(Event::Malformed {
                raw: rest[..skip].to_vec(),
                reason: "data before frame start (0xFF)",
            });
            pos += skip;
            continue;
        }
        match split(rest) {
            Split::Record { consumed, body } => {
                decode_record(model, body, &rest[..consumed], &mut events);
                pos += consumed;
            }
            Split::Bad { consumed, reason } => {
                events.push(Event::Malformed { raw: rest[..consumed].to_vec(), reason });
                pos += consumed;
            }
        }
    }
    events
}

/// The low nibble RoseLink reads as `input[9,10)`.
fn value_nibble(payload: &[u8]) -> Option<u8> {
    payload.first().map(|b| b & 0x0F)
}

/// A value RoseLink reads with `int.parse` (base 10): hex letters make it throw.
fn decimal(nibble: u8) -> Option<u8> {
    (nibble <= 9).then_some(nibble)
}

fn decode_record(model: &ModelSpec, body: &[u8], raw: &[u8], out: &mut Vec<Event>) {
    let Some((&tag, payload)) = body.split_first() else {
        out.push(Event::Malformed { raw: raw.to_vec(), reason: "frame with empty body" });
        return;
    };
    let unknown = |out: &mut Vec<Event>| {
        out.push(Event::Unknown { key: vec![tag], raw: raw.to_vec() });
    };
    let malformed = |out: &mut Vec<Event>, reason: &'static str| {
        out.push(Event::Malformed { raw: raw.to_vec(), reason });
    };

    match tag {
        tag::KEYS => decode_keys(payload, raw, out),
        tag::BATTERY => {
            if payload.len() < 3 {
                return malformed(out, "battery record shorter than 3 bytes");
            }
            out.push(battery(model, payload));
        }
        tag::FIRMWARE => {
            if payload.len() < 3 {
                return malformed(out, "firmware record shorter than 3 bytes");
            }
            let raw_version = payload[..3].to_vec();
            // RoseLink keeps one hex digit per component and joins them with spaces.
            let display = format!(
                "{} {} {}",
                payload[0] & 0x0F,
                payload[1] & 0x0F,
                payload[2] & 0x0F
            );
            out.push(Event::Firmware { raw: raw_version, display });
        }
        tag::TOUCH | tag::EAR_DETECTION | tag::GAME | tag::NOISE_MODE | tag::EQ | tag::AUDIO
        | tag::ANC_LEVEL | tag::TRANS_LEVEL | tag::PROMPT_VOLUME | tag::SPATIAL_AUDIO => {
            let Some(nibble) = value_nibble(payload) else {
                return malformed(out, "record without a value byte");
            };
            if !decode_value(model, tag, nibble, out) {
                unknown(out);
            }
        }
        // Everything else (12, 31, 5E, ...) has no semantic event.
        _ => unknown(out),
    }
}

/// Decodes a one-nibble record; returns false when it carries no event.
fn decode_value(model: &ModelSpec, tag: u8, nibble: u8, out: &mut Vec<Event>) -> bool {
    match tag {
        // `0` = on for both switches, matching the setters (`0E 00`, `10 00`):
        // RoseLink passes `value == '0'` to its handlers.
        tag::TOUCH => out.push(Event::TouchEnabled(nibble == 0)),
        tag::EAR_DETECTION => out.push(Event::EarDetection(nibble == 0)),
        // Game mode and spatial audio are the other way round: `value == '1'`.
        tag::GAME => out.push(Event::GameMode(nibble == 1)),
        tag::SPATIAL_AUDIO => out.push(Event::SpatialAudio(nibble == 1)),
        tag::NOISE_MODE => {
            let mode = match decimal(nibble) {
                Some(1) => NoiseMode::Anc,
                Some(2) => NoiseMode::Normal,
                Some(3) => NoiseMode::Transparency,
                Some(4) => NoiseMode::Wind,
                _ => return false,
            };
            out.push(Event::NoiseMode(mode));
        }
        tag::EQ => {
            let Some(&app) = decimal(nibble).and_then(|w| super::EQ_SWAP.get(usize::from(w))) else {
                return false;
            };
            if !model.eq_presets.iter().any(|o| o.value == app) {
                return false;
            }
            out.push(Event::EqPreset(app));
        }
        tag::AUDIO => return audio(model, nibble, out),
        tag::ANC_LEVEL => return level(nibble, Event::AncLevel, out),
        tag::TRANS_LEVEL => return level(nibble, Event::TransparencyLevel, out),
        tag::PROMPT_VOLUME => return level(nibble, Event::PromptVolume, out),
        _ => return false,
    }
    true
}

fn level(nibble: u8, event: fn(u8) -> Event, out: &mut Vec<Event>) -> bool {
    match decimal(nibble) {
        Some(v @ 1..=5) => {
            out.push(event(v));
            true
        }
        _ => false,
    }
}

/// `2B`: audio codec and multipoint share the byte. `4` is multipoint (OpenFeel
/// also lists it as audio value 7); `0` is AAC/SBC with multipoint off; a codec
/// the model offers (1..=3) implies multipoint off.
fn audio(model: &ModelSpec, nibble: u8, out: &mut Vec<Event>) -> bool {
    let Some(wire) = decimal(nibble) else {
        return false;
    };
    let app = if wire == super::AUDIO_MULTIPOINT_WIRE { super::AUDIO_MULTI_DEVICE_APP } else { wire };
    let offered = model.audio_modes.iter().any(|o| o.value == app);
    let before = out.len();
    if offered {
        out.push(Event::AudioMode(app));
    }
    if wire == super::AUDIO_MULTIPOINT_WIRE {
        out.push(Event::Multipoint(true));
    } else if wire == 0 || offered {
        out.push(Event::Multipoint(false));
    }
    out.len() > before
}

fn decode_keys(payload: &[u8], raw: &[u8], out: &mut Vec<Event>) {
    if payload.len() < KEYS_LEFT_LEN {
        out.push(Event::Malformed { raw: raw.to_vec(), reason: "key record shorter than 6 bytes" });
        return;
    }
    let mut actions = Vec::with_capacity(KEY_ACTIONS.len());
    for &(side, gesture, index) in &KEY_ACTIONS {
        let Some(byte) = payload.get(index) else {
            // Only the left group fits; RoseLink would report the rest as -2.
            debug_assert!(payload.len() < KEYS_ALL_LEN);
            continue;
        };
        let Some(action) = decimal(byte & 0x0F) else {
            out.push(Event::Unknown { key: vec![tag::KEYS], raw: raw.to_vec() });
            return;
        };
        actions.push((TouchSlot { side, gesture }, action));
    }
    out.push(Event::TouchActions(actions));
}

/// `0C`: left, right, case bytes. Left/right carry the in-case flag in bit 7 and the percentage in the low 7 bits; the case
/// byte is the percentage itself. RoseLink accepts 1..=100 and shows `-`
/// otherwise (`FF` = no case data).
fn battery(model: &ModelSpec, payload: &[u8]) -> Event {
    let side = |raw: u8| {
        let percent = raw & 0x7F;
        BatteryCell {
            raw,
            percent: (1..=100).contains(&percent).then_some(percent),
            charging: None,
            in_case: Some(raw & 0x80 != 0),
        }
    };
    let case = |raw: u8| BatteryCell {
        raw,
        percent: (1..=100).contains(&raw).then_some(raw),
        charging: None,
        in_case: None,
    };
    if model.single_battery {
        // Cambrian, SWIFT: one battery, reported in the case byte.
        Event::Battery { left: None, right: None, case: Some(case(payload[2])) }
    } else {
        Event::Battery {
            left: Some(side(payload[0])),
            right: Some(side(payload[1])),
            case: Some(case(payload[2])),
        }
    }
}
