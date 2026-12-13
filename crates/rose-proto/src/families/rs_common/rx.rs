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

use crate::{BatteryCell, Event, ModelSpec, TouchSlot};

use super::wire::{self, END, HEADER_LEN, KEY_ACTIONS, KEYS_ALL_LEN, KEYS_LEFT_LEN, key};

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
            if let Some(len) = wire::frame_len(&self.buf) {
                let raw: Vec<u8> = self.buf.drain(..len).collect();
                decode_record(model, wire::body(&raw, len), &raw, &mut events);
                continue;
            }
            if let Some(p) =
                (1..self.buf.len()).find(|&p| wire::frame_len(&self.buf[p..]).is_some())
            {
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
        key::KEYS => decode_keys(payload, raw, out),
        key::BATTERY => {
            if payload.len() < 3 {
                return malformed(out, "battery record shorter than 3 bytes");
            }
            out.push(battery(model, payload));
        }
        key::FIRMWARE => {
            if payload.len() < 3 {
                return malformed(out, "firmware record shorter than 3 bytes");
            }
            let raw_version = payload[..3].to_vec();
            let display =
                format!("{} {} {}", payload[0] & 0x0F, payload[1] & 0x0F, payload[2] & 0x0F);
            out.push(Event::Firmware { raw: raw_version, display });
        }
        key::TOUCH
        | key::EAR_DETECTION
        | key::GAME
        | key::NOISE_MODE
        | key::EQ
        | key::AUDIO
        | key::ANC_LEVEL
        | key::TRANS_LEVEL
        | key::PROMPT_VOLUME
        | key::SPATIAL_AUDIO
        | key::GAIN_LEVEL => {
            let Some(nibble) = value_nibble(payload) else {
                return malformed(out, "record without a value byte");
            };
            if !decode_value(model, tag, nibble, out) {
                unknown(out);
            }
        }
        _ => unknown(out),
    }
}

/// Decodes a one-nibble record; returns false when it carries no event.
fn decode_value(model: &ModelSpec, tag: u8, nibble: u8, out: &mut Vec<Event>) -> bool {
    match tag {
        key::TOUCH => out.push(Event::TouchEnabled(wire::switch_is_on(tag, nibble))),
        key::EAR_DETECTION => out.push(Event::EarDetection(wire::switch_is_on(tag, nibble))),
        key::GAME => out.push(Event::GameMode(wire::switch_is_on(tag, nibble))),
        key::SPATIAL_AUDIO => out.push(Event::SpatialAudio(wire::switch_is_on(tag, nibble))),
        key::NOISE_MODE => {
            let Some(mode) = decimal(nibble).and_then(wire::noise_mode) else {
                return false;
            };
            out.push(Event::NoiseMode(mode));
        }
        key::EQ => {
            let Some(app) = decimal(nibble).and_then(wire::eq_app) else {
                return false;
            };
            if !model.eq_presets.iter().any(|o| o.value == app) {
                return false;
            }
            out.push(Event::EqPreset(app));
        }
        key::AUDIO => return audio(model, nibble, out),
        key::ANC_LEVEL => return level(nibble, Event::AncLevel, out),
        key::TRANS_LEVEL => return level(nibble, Event::TransparencyLevel, out),
        key::PROMPT_VOLUME => return level(nibble, Event::PromptVolume, out),
        key::GAIN_LEVEL => match decimal(nibble) {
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
    let Some(value) = decimal(nibble) else {
        return false;
    };
    let app = wire::audio_app(value);
    let offered = model.audio_modes.iter().any(|o| o.value == app);
    let before = out.len();
    if offered {
        out.push(Event::AudioMode(app));
    }
    if value == wire::AUDIO_MULTIPOINT_WIRE {
        out.push(Event::Multipoint(true));
    } else if value == 0 || offered {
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
            debug_assert!(payload.len() < KEYS_ALL_LEN);
            continue;
        };
        let Some(action) = decimal(byte & 0x0F) else {
            out.push(Event::Unknown { key: vec![key::KEYS], raw: raw.to_vec() });
            return;
        };
        actions.push((TouchSlot { side, gesture }, action));
    }
    out.push(Event::TouchActions(actions));
}

/// `0C`: left, right, case bytes. Left/right carry the in-case flag in bit 7 and the percentage in the low 7 bits; the case
/// byte is the percentage itself. RoseLink accepts 1..=100 and shows `-`
/// otherwise. A two-earbud model reports the case slot only when it is current:
/// not `FF` (no case data) and an earbud is in the case.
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
    if model.single_battery() {
        return Event::Battery { left: None, right: None, case: Some(case(payload[2])) };
    }
    let (left, right) = (side(payload[0]), side(payload[1]));
    let case_current =
        payload[2] != 0xFF && (left.in_case == Some(true) || right.in_case == Some(true));
    Event::Battery {
        left: Some(left),
        right: Some(right),
        case: case_current.then(|| case(payload[2])),
    }
}
