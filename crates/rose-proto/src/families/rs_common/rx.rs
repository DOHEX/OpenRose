//! RX side of the RS Common codec.
//!
//! RoseLink hex-encodes each notification and slices fixed character ranges.
//! With two characters per byte the ranges are: tag = byte 3, first value
//! nibble = low nibble of byte 4, battery = bytes 4..7, firmware = low nibbles
//! of bytes 4..7, key actions = low nibbles of bytes 5, 7, 9, 15, 17, 19
//! (characters 11, 15, 19, 31, 35, 39).
//!
//! RoseLink checks nothing else: no head byte (SportFeel sends `DD`, the TX
//! side uses `FF`), sequence, length or trailing `AA`. This module still splits
//! a byte stream into `?? SS LL TAG VALUE.. AA` frames, so SPP chunks and
//! coalesced notifications work, but only `LL` and the `AA` it points at
//! delimit a frame. Bytes that do not form such a frame are read at RoseLink's
//! offsets once the next frame arrives, like RoseLink reads any notification.
//! Value nibbles are masked like RoseLink's single-character reads.

use crate::{BatteryCell, Event, Gesture, ModelSpec, NoiseMode, Side, TouchSlot};

use super::END;

/// `?? SS LL`: the smallest unframed segment that still has a tag at byte 3.
const HEADER_LEN: usize = 3;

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
    pub const GAIN_LEVEL: u8 = super::super::cmd::GAIN_LEVEL;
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

/// Upper bound for an unfinished frame. Real frames are at most ~259 bytes.
const MAX_BUFFER: usize = 4096;

#[derive(Default)]
pub(super) struct Reassembler {
    buf: Vec<u8>,
}

impl Reassembler {
    pub(super) fn clear(&mut self) {
        self.buf.clear();
    }

    pub(super) fn feed(&mut self, model: &ModelSpec, chunk: &[u8]) -> Vec<Event> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        loop {
            if let Some(len) = frame_len(&self.buf) {
                let raw: Vec<u8> = self.buf.drain(..len).collect();
                decode_record(model, &raw[HEADER_LEN..len - 1], &raw, &mut events);
                continue;
            }
            // No frame at the start (wrong `LL`, no `AA`, junk): it ends where
            // the next complete frame begins.
            if let Some(p) = (1..self.buf.len()).find(|&p| frame_len(&self.buf[p..]).is_some()) {
                let raw: Vec<u8> = self.buf.drain(..p).collect();
                unframed(model, &raw, &mut events);
                continue;
            }
            if self.buf.len() > MAX_BUFFER {
                events.push(Event::Malformed {
                    raw: std::mem::take(&mut self.buf),
                    reason: "unterminated frame exceeds buffer limit",
                });
            }
            return events;
        }
    }
}

/// Length of the complete `?? SS LL BODY AA` frame at the start of `buf`.
fn frame_len(buf: &[u8]) -> Option<usize> {
    let len = HEADER_LEN + usize::from(*buf.get(2)?) + 1;
    (buf.get(len - 1) == Some(&END)).then_some(len)
}

/// Bytes between frames, read the way RoseLink reads a whole notification:
/// tag at byte 3, value after it, a trailing `AA` is not part of the value.
fn unframed(model: &ModelSpec, raw: &[u8], out: &mut Vec<Event>) {
    if raw.len() <= HEADER_LEN {
        out.push(Event::Malformed {
            raw: raw.to_vec(),
            reason: "discarded bytes before a valid frame",
        });
        return;
    }
    let end = if raw.len() > HEADER_LEN + 1 && raw.last() == Some(&END) {
        raw.len() - 1
    } else {
        raw.len()
    };
    decode_record(model, &raw[HEADER_LEN..end], raw, out);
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
            let display =
                format!("{} {} {}", payload[0] & 0x0F, payload[1] & 0x0F, payload[2] & 0x0F);
            out.push(Event::Firmware { raw: raw_version, display });
        }
        tag::TOUCH
        | tag::EAR_DETECTION
        | tag::GAME
        | tag::NOISE_MODE
        | tag::EQ
        | tag::AUDIO
        | tag::ANC_LEVEL
        | tag::TRANS_LEVEL
        | tag::PROMPT_VOLUME
        | tag::SPATIAL_AUDIO
        | tag::GAIN_LEVEL => {
            let Some(nibble) = value_nibble(payload) else {
                return malformed(out, "record without a value byte");
            };
            if !decode_value(model, tag, nibble, out) {
                unknown(out);
            }
        }
        // Everything else (12, 31, 5E, FE, ...) has no semantic event.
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
            let Some(&app) = decimal(nibble).and_then(|w| super::EQ_SWAP.get(usize::from(w)))
            else {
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
        // OpenLink (3.8.7 `OpenlinkDeviceConfig`): decimal 0..=2, the three
        // boxes RoseLink draws; it stores 3..=9 unchecked, we keep them Unknown.
        tag::GAIN_LEVEL => match decimal(nibble) {
            Some(v @ 0..=2) => out.push(Event::GainLevel(v)),
            _ => return false,
        },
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
    let app =
        if wire == super::AUDIO_MULTIPOINT_WIRE { super::AUDIO_MULTI_DEVICE_APP } else { wire };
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
