//! F8 notification → semantic events.
//!
//! RoseLink's `F8Receiver` turns each notification into a lowercase hex string
//! and slices it by character index; byte N below is character 2N..2N+2. The
//! app parses most two-character fields as *decimal* (`0A`..`0F` throw); this
//! decoder reads them as hex bytes instead and reports unknown values as
//! [`Event::Unknown`] rather than failing.

use super::F8Handler;
use super::encode::{audio_wire, eq_wire};
use super::wire::{self, RX_TAG_AT, tag};
use crate::{BatteryCell, Event, ModelSpec, NoiseMode, PromptLanguage, TouchSlot};

/// Upper bound for an unfinished F8 frame. Real frames are a few dozen bytes.
const MAX_BUFFER: usize = 4096;

#[derive(Default)]
pub(super) struct Reassembler {
    buf: Vec<u8>,
}

impl Reassembler {
    pub(super) fn clear(&mut self) {
        self.buf.clear();
    }

    pub(super) fn feed(
        &mut self,
        model: &ModelSpec,
        handler: F8Handler,
        chunk: &[u8],
    ) -> Vec<Event> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        loop {
            let Some(pos) = wire::find_frame_start(&self.buf) else {
                let keep = wire::trailing_prefix(&self.buf);
                let discard = self.buf.len() - keep;
                if discard > 0 {
                    events.push(malformed(
                        &self.buf.drain(..discard).collect::<Vec<_>>(),
                        "no F8 frame start",
                    ));
                }
                return events;
            };
            if pos > 0 {
                events.push(malformed(
                    &self.buf.drain(..pos).collect::<Vec<_>>(),
                    "bytes before F8 frame start",
                ));
            }
            if self.buf.len() < wire::HEADER_LEN {
                return events;
            }
            let body_len = wire::rx_body_len(&self.buf);
            if body_len == 0 || wire::HEADER_LEN + body_len > MAX_BUFFER {
                let drop_len =
                    wire::find_frame_start(&self.buf[1..]).map_or(wire::HEADER_LEN, |p| p + 1);
                events.push(malformed(
                    &self.buf.drain(..drop_len).collect::<Vec<_>>(),
                    "invalid F8 frame length",
                ));
                continue;
            }
            let total = wire::HEADER_LEN + body_len;
            if self.buf.len() < total {
                if self.buf.len() > MAX_BUFFER {
                    events.push(malformed(
                        &std::mem::take(&mut self.buf),
                        "unterminated frame exceeds buffer limit",
                    ));
                }
                return events;
            }
            events.extend(decode_one(model, handler, &self.buf[..total]));
            self.buf.drain(..total);
        }
    }
}

fn decode_one(model: &ModelSpec, handler: F8Handler, raw: &[u8]) -> Vec<Event> {
    if raw.len() <= RX_TAG_AT {
        return vec![malformed(raw, "no notification type byte")];
    }
    let event = dispatch(model, handler, raw);
    if model.audio_multipoint_coupled
        && let Event::AudioMode(app) = event
    {
        return vec![event, Event::Multipoint(app == 7)];
    }
    vec![event]
}

fn malformed(raw: &[u8], reason: &'static str) -> Event {
    Event::Malformed { raw: raw.to_vec(), reason }
}

fn too_short(raw: &[u8]) -> Event {
    malformed(raw, "frame too short for its notification type")
}

fn unknown(raw: &[u8]) -> Event {
    Event::Unknown { key: vec![raw[RX_TAG_AT]], raw: raw.to_vec() }
}

fn dispatch(model: &ModelSpec, handler: F8Handler, raw: &[u8]) -> Event {
    if handler.leaves_unhandled(raw[RX_TAG_AT]) {
        return unknown(raw);
    }
    match raw[RX_TAG_AT] {
        tag::BATTERY => battery(handler, raw),
        tag::FIRMWARE => firmware(raw),
        tag::EQ => eq(model, raw),
        tag::KEYS => keys(handler, raw),
        tag::GAME_MODE => bool_byte7(raw, Event::GameMode),
        tag::EAR_DETECTION => bool_byte7(raw, Event::EarDetection),
        tag::EAR_LANGUAGE => language(raw),
        tag::AUDIO_MODE => audio_mode(raw),
        tag::NOISE_MODE => noise_mode(handler, raw),
        tag::ANC_LEVEL => level(raw, Event::AncLevel),
        tag::TRANSPARENCY_LEVEL => level(raw, Event::TransparencyLevel),
        tag::PROMPT_VOLUME => match raw.get(7) {
            Some(&v) => Event::PromptVolume(v),
            None => too_short(raw),
        },
        tag::TOUCH_SWITCH => bool_byte7(raw, Event::TouchEnabled),
        _ => unknown(raw),
    }
}

/// Bytes 7/8/9 are left/right/case. Bit 7 of left/right is the charging flag;
/// the low 7 bits are taken as the percentage ([INFERENCE]: unverified on
/// hardware). The app never reads a case charging bit. `FF` marks "no case
/// data" (the app logs 没有充电仓数据). AGATE-group handlers only show two slots.
fn battery(handler: F8Handler, raw: &[u8]) -> Event {
    if raw.len() < 10 {
        return too_short(raw);
    }
    let earbud = |b: u8| {
        if b == 0xFF {
            return BatteryCell { raw: b, percent: None, charging: None, in_case: None };
        }
        let percent = b & 0x7F;
        BatteryCell {
            raw: b,
            percent: (percent <= 100).then_some(percent),
            charging: Some(b & 0x80 != 0),
            in_case: None,
        }
    };
    let case = (handler != F8Handler::Agate).then(|| BatteryCell {
        raw: raw[9],
        percent: (raw[9] <= 100).then_some(raw[9]),
        charging: None,
        in_case: None,
    });
    Event::Battery { left: Some(earbud(raw[7])), right: Some(earbud(raw[8])), case }
}

/// Bytes 9–10 as a big-endian integer, rendered in decimal as RoseLink does
/// (`int.parse(hex, radix: 16).toString()`).
fn firmware(raw: &[u8]) -> Event {
    if raw.len() < 11 {
        return too_short(raw);
    }
    let version = u16::from_be_bytes([raw[9], raw[10]]);
    Event::Firmware { raw: vec![raw[9], raw[10]], display: version.to_string() }
}

/// EQ value is byte8. RoseLink's receiver has two branches: LEN (byte4) = 4
/// takes `substring(17)` (byte8's low nibble through the end of the frame),
/// otherwise byte8 whole. In the LEN = 4 branch trailing bytes turn the value
/// into a multi-digit decimal string RoseLink cannot match, so such frames are
/// kept as unknown.
///
/// Wire → app is the inverse of the transmit table (0 → 1, 1 → 0, 2 → 2),
/// which is also `CeramicsXReceiveHandler`'s mapping. `AgateReceiveHandler`
/// additionally folds wire 2 into app 0; that would turn a CERAMICS ROCK
/// read-back into POP, so it is not reproduced. A value the model's option
/// list lacks (wire 2 on AGATE / AGATE X) stays unknown.
fn eq(model: &ModelSpec, raw: &[u8]) -> Event {
    if raw.len() < 9 {
        return too_short(raw);
    }
    if raw[4] == 0x04 && raw.len() > 9 {
        return unknown(raw);
    }
    let app = (0..=2u8).find(|&app| eq_wire(app) == Some(raw[8]));
    match app {
        Some(app) if model.eq_presets.iter().any(|o| o.value == app) => Event::EqPreset(app),
        _ => unknown(raw),
    }
}

/// Key bindings at the positions of [`F8Handler::keys_layout`]. An action
/// above 9 (RoseLink parses a decimal digit) is not a known code.
fn keys(handler: F8Handler, raw: &[u8]) -> Event {
    let (need, layout) = handler.keys_layout();
    if raw.len() < need {
        return too_short(raw);
    }
    if layout.iter().any(|&(_, _, at)| raw[at] > 9) {
        return unknown(raw);
    }
    Event::TouchActions(
        layout.iter().map(|&(side, gesture, at)| (TouchSlot { side, gesture }, raw[at])).collect(),
    )
}

/// `01` → true, `00` → false; RoseLink treats every other byte as false, which
/// would invent a state, so those stay unknown.
fn bool_byte7(raw: &[u8], make: fn(bool) -> Event) -> Event {
    match raw.get(7) {
        None => too_short(raw),
        Some(0x01) => make(true),
        Some(0x00) => make(false),
        Some(_) => unknown(raw),
    }
}

/// Mirrors the transmit side: Chinese = 00, English = 01.
fn language(raw: &[u8]) -> Event {
    match raw.get(7) {
        None => too_short(raw),
        Some(0x00) => Event::PromptLanguage(PromptLanguage::Chinese),
        Some(0x01) => Event::PromptLanguage(PromptLanguage::English),
        Some(_) => unknown(raw),
    }
}

/// Wire 0/1/2 → app 7 (multipoint) / 1 (LDAC) / 0 (AAC/SBC), the inverse of
/// the transmit table (`CeramicsXReceiveHandler.audioModeReceived`). The AGATE
/// group would store the raw value, but its models have no audio panel.
fn audio_mode(raw: &[u8]) -> Event {
    let Some(&wire) = raw.get(7) else { return too_short(raw) };
    match [0u8, 1, 7].into_iter().find(|&app| audio_wire(app) == Some(wire)) {
        Some(app) => Event::AudioMode(app),
        None => unknown(raw),
    }
}

/// Noise mode wire values are the same bytes the setters send, except that
/// EXPLORER's wire 0 is "normal" (its `setNoiseModeNormal` sends the wind
/// frame) and it does not handle wire 3.
fn noise_mode(handler: F8Handler, raw: &[u8]) -> Event {
    let Some(&wire) = raw.get(7) else { return too_short(raw) };
    let mode = match (handler, wire) {
        (F8Handler::Explorer, 0) => Some(NoiseMode::Normal),
        (F8Handler::Explorer, 3) => None,
        (_, 0) => Some(NoiseMode::Wind),
        (_, 1) => Some(NoiseMode::Anc),
        (_, 2) => Some(NoiseMode::Transparency),
        (_, 3) => Some(NoiseMode::Normal),
        _ => None,
    };
    match mode {
        Some(mode) => Event::NoiseMode(mode),
        None => unknown(raw),
    }
}

/// Wire 0/1/2 → UI 5/3/1, the inverse of the transmit mapping.
fn level(raw: &[u8], make: fn(u8) -> Event) -> Event {
    match raw.get(7) {
        None => too_short(raw),
        Some(0) => make(5),
        Some(1) => make(3),
        Some(2) => make(1),
        Some(_) => unknown(raw),
    }
}
