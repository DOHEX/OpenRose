//! RS Common V2 receive path: stream reassembly and record decoding. The frame
//! layout itself (`DD HH [L T V…]… CS AA`) is in [`super::wire`].
//!
//! * Stream recovery is stricter than RoseLink's prefix/`AA` heuristic: the
//!   buffer is searched from the first `DD` for a candidate that walks exactly
//!   to its checksum; bytes in front of a later valid frame are reported as
//!   [`Event::Malformed`]. The buffer is capped at [`MAX_BUFFER`].
//!
//! A record that is framed correctly but whose value RoseLink would not apply
//! (e.g. `07 02`) is reported as [`Event::Unknown`] with the full `L T V`
//! record; a record too short or misaligned for its tag is
//! [`Event::Malformed`].

use super::wire::{self, field};
use crate::{
    BatteryCell, BatterySlot, Event, Family, Gesture, ModelSpec, RsCommonV2Handler, TouchSlot,
};

/// Upper bound for an unfinished frame. Real frames are a few dozen bytes.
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
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        loop {
            match self.buf.iter().position(|&b| b == wire::RX_HEAD) {
                None => {
                    if !self.buf.is_empty() {
                        events.push(Event::Malformed {
                            raw: std::mem::take(&mut self.buf),
                            reason: "no DD frame start",
                        });
                    }
                    return events;
                }
                Some(0) => {}
                Some(p) => {
                    events.push(Event::Malformed {
                        raw: self.buf.drain(..p).collect(),
                        reason: "bytes before DD frame start",
                    });
                }
            }
            if let Some((len, records)) = wire::frame_at(&self.buf) {
                for (start, end) in records {
                    decode_record(model, &self.buf[start..end], &mut events);
                }
                self.buf.drain(..len);
                continue;
            }
            let later = (1..self.buf.len())
                .filter(|&p| self.buf[p] == wire::RX_HEAD)
                .find(|&p| wire::frame_at(&self.buf[p..]).is_some());
            if let Some(p) = later {
                events.push(Event::Malformed {
                    raw: self.buf.drain(..p).collect(),
                    reason: "discarded bytes before a valid frame",
                });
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

/// RoseLink parses `2B..2E`/`31` by `int.parse` of the hex text, so a byte
/// whose hex digits are not both decimal (e.g. `0A`) fails and `12` reads 12.
fn bcd(byte: u8) -> Option<u8> {
    let (hi, lo) = (byte >> 4, byte & 0x0f);
    (hi <= 9 && lo <= 9).then_some(hi * 10 + lo)
}

/// Decodes one `L T V` record, appending zero or more events.
fn decode_record(model: &ModelSpec, rec: &[u8], out: &mut Vec<Event>) {
    let t = rec[1];
    let v = &rec[2..];
    let unknown = || Event::Unknown { key: vec![t], raw: rec.to_vec() };
    let malformed = |reason| Event::Malformed { raw: rec.to_vec(), reason };
    let single = || (v.len() == 1).then(|| v[0]);

    match t {
        field::TOUCH_ACTIONS => {
            if v.is_empty() || !v.len().is_multiple_of(2) {
                out.push(malformed("touch bindings are not (id, action) pairs"));
                return;
            }
            let mut actions: Vec<(u8, u8)> = Vec::new();
            for &[id, action] in v.as_chunks::<2>().0 {
                match actions.iter_mut().find(|(seen, _)| *seen == id) {
                    Some(entry) => entry.1 = action,
                    None => actions.push((id, action)),
                }
            }
            let mut known: Vec<(TouchSlot, u8, u8)> = Vec::new();
            for &(id, action) in &actions {
                match wire::touch_slot(id) {
                    Some(slot) => known.push((slot, id, action)),
                    None => out.push(Event::Unknown { key: vec![t, id], raw: vec![id, action] }),
                }
            }
            known.sort_by_key(|&(_, id, _)| id);
            if !known.is_empty() {
                out.push(Event::TouchActions(known.into_iter().map(|(s, _, a)| (s, a)).collect()));
            }
        }
        field::TOUCH_ENABLED | field::EAR_DETECTION => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 0;
                out.push(if t == field::TOUCH_ENABLED {
                    Event::TouchEnabled(on)
                } else {
                    Event::EarDetection(on)
                });
            }
            Some(_) => out.push(unknown()),
        },
        field::NOISE_MODE => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) => out.push(wire::noise_mode(b).map_or_else(unknown, Event::NoiseMode)),
        },
        field::BATTERY => {
            if v.len() < 3 {
                out.push(malformed("battery needs 3 bytes"));
                return;
            }
            out.push(battery(model, v[0], v[1], v[2]));
            if v.len() > 3 {
                out.push(unknown());
            }
        }
        field::FIRMWARE => {
            if v.len() < 3 {
                out.push(malformed("firmware needs 3 bytes"));
                return;
            }
            let digits: Option<Vec<u8>> = v[..3].iter().map(|&b| bcd(b)).collect();
            match digits {
                Some(d) => out.push(Event::Firmware {
                    raw: v.to_vec(),
                    display: d.iter().map(|n| n.to_string()).collect(),
                }),
                None => out.push(malformed("firmware byte is not decimal-digit hex")),
            }
        }
        field::GAME_MODE | field::MULTIPOINT => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 1;
                out.push(if t == field::GAME_MODE {
                    Event::GameMode(on)
                } else {
                    Event::Multipoint(on)
                });
            }
            Some(_) => out.push(unknown()),
        },
        field::EQ => eq(model, rec, out),
        field::AUDIO_MODE
        | field::ANC_LEVEL
        | field::TRANSPARENCY_LEVEL
        | field::PROMPT_VOLUME
        | field::PROMPT_LANGUAGE => {
            let Some(byte) = single() else {
                out.push(malformed("expected 1 byte"));
                return;
            };
            let Some(n) = bcd(byte) else {
                out.push(unknown());
                return;
            };
            out.push(match t {
                field::AUDIO_MODE
                    if matches!(model.family, Family::RsCommonV2(RsCommonV2Handler::SpeakFeel))
                        && !model.audio_modes.iter().any(|o| o.value == n) =>
                {
                    unknown()
                }
                field::AUDIO_MODE => Event::AudioMode(n),
                field::ANC_LEVEL => Event::AncLevel(n),
                field::TRANSPARENCY_LEVEL => Event::TransparencyLevel(n),
                field::PROMPT_VOLUME => Event::PromptVolume(n),
                _ => wire::prompt_language(n).map_or_else(unknown, Event::PromptLanguage),
            });
        }
        field::FIND_DEVICE => {
            let Some(b) = single() else {
                out.push(malformed("expected 1 byte"));
                return;
            };
            let (left, right) = match b {
                1 => (Some(true), None),
                2 => (None, Some(true)),
                3 => (Some(true), Some(true)),
                4 => (Some(false), Some(false)),
                5 => (Some(false), None),
                6 => (None, Some(false)),
                _ => {
                    out.push(unknown());
                    return;
                }
            };
            out.push(Event::FindStatus { left, right });
        }
        field::ANC_CYCLE => {
            if v.len() < 4 {
                out.push(malformed("ANC cycle needs 4 flags"));
                return;
            }
            if v[..4].iter().any(|&f| f > 1) {
                out.push(unknown());
                return;
            }
            out.push(Event::AncCycle(
                wire::ANC_CYCLE_ORDER
                    .iter()
                    .zip(&v[..4])
                    .filter(|(_, f)| **f == 1)
                    .map(|(m, _)| *m)
                    .collect(),
            ));
            if v.len() > 4 {
                out.push(unknown());
            }
        }
        field::CUSTOM_EQ => {
            if v.is_empty() {
                out.push(malformed("custom EQ has no gains"));
            } else {
                out.push(Event::CustomEq(v.iter().map(|&b| wire::eq_gain(b)).collect()));
            }
        }
        field::GAIN_LEVEL | field::HEARING_PROTECTION => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) if b <= if t == field::GAIN_LEVEL { 2 } else { 6 } => {
                out.push(if t == field::GAIN_LEVEL {
                    Event::GainLevel(b)
                } else {
                    Event::HearingProtection(b)
                });
            }
            Some(_) => out.push(unknown()),
        },
        field::TAP_ENABLED => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => out.push(Event::TapEnabled(b == 1)),
            Some(_) => out.push(unknown()),
        },
        field::TAP_ACTIONS => {
            if v.is_empty() || !v.len().is_multiple_of(2) {
                out.push(malformed("tap bindings are not (id, action) pairs"));
                return;
            }
            let mut actions: Vec<(u8, u8)> = Vec::new();
            for &[id, action] in v.as_chunks::<2>().0 {
                match actions.iter_mut().find(|(seen, _)| *seen == id) {
                    Some(entry) => entry.1 = action,
                    None => actions.push((id, action)),
                }
            }
            actions.sort_by_key(|&(id, _)| id);
            let mut known = Vec::new();
            for (id, action) in actions {
                match wire::touch_slot(id)
                    .filter(|s| matches!(s.gesture, Gesture::Double | Gesture::Triple))
                {
                    Some(slot) => known.push((slot, action)),
                    None => out.push(Event::Unknown { key: vec![t, id], raw: vec![id, action] }),
                }
            }
            if !known.is_empty() {
                out.push(Event::TapActions(known));
            }
        }
        field::INDEPENDENT_MIC => match *v {
            [active @ (0 | 1), mode @ (0 | 1)] => {
                out.push(Event::IndependentMicActive(active == 1));
                out.push(Event::IndependentMicMode(active == 1 && mode == 1));
            }
            [_, _] | [_, _, _, _] | [_, _, _, _, _, _] => out.push(unknown()),
            _ => out.push(malformed("independent mic expects 2, 4 or 6 bytes")),
        },
        field::SPATIAL_AUDIO | field::EAR_ADAPTIVE => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 1;
                out.push(if t == field::SPATIAL_AUDIO {
                    Event::SpatialAudio(on)
                } else {
                    Event::EarAdaptive(on)
                });
            }
            Some(_) => out.push(unknown()),
        },
        field::SPATIAL_MODE => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) => out.push(wire::spatial_mode(b).map_or_else(unknown, Event::SpatialMode)),
        },
        field::SPATIAL_CONTENT => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) => {
                out.push(wire::spatial_content(b).map_or_else(unknown, Event::SpatialContent));
            }
        },
        field::ACK => match v {
            [] => out.push(Event::Acknowledged { key: vec![t] }),
            _ => out.push(unknown()),
        },
        _ => out.push(unknown()),
    }
}

/// `0C`: left, right, case. Slots the model does not display are omitted.
fn battery(model: &ModelSpec, left: u8, right: u8, case: u8) -> Event {
    let shown = |slot| model.battery_slots.is_empty() || model.battery_slots.contains(&slot);
    let percent = |raw: u8| {
        let p = raw & 0x7f;
        (raw != 0xff && p <= 100).then_some(p)
    };
    let cell = |raw: u8, percent: Option<u8>, in_case: Option<bool>| BatteryCell {
        raw,
        percent,
        charging: None,
        in_case,
    };
    let earbud_in_case = |raw: u8| (raw != 0xff).then_some(raw & 0x80 != 0);

    let case_percent = if model.single_battery() {
        percent(case)
    } else {
        let in_case_with_reading = |raw: u8| raw & 0x80 != 0 && percent(raw).is_some();
        (in_case_with_reading(left) || in_case_with_reading(right))
            .then(|| percent(case).filter(|p| *p >= 1))
            .flatten()
    };
    Event::Battery {
        left: shown(BatterySlot::Left).then(|| {
            cell(left, percent(left), earbud_in_case(left).filter(|_| !model.single_battery()))
        }),
        right: shown(BatterySlot::Right).then(|| {
            cell(right, percent(right), earbud_in_case(right).filter(|_| !model.single_battery()))
        }),
        case: shown(BatterySlot::Case).then(|| cell(case, case_percent, None)),
    }
}

/// `2A`: one byte is the preset (RoseLink swaps 00/01 on display); two bytes
/// are `(preset, extra)` with no swap, where preset 05 carries the bass-boost
/// level in `extra`.
fn eq(model: &ModelSpec, rec: &[u8], out: &mut Vec<Event>) {
    let v = &rec[2..];
    match *v {
        [byte] => out.push(Event::EqPreset(wire::eq_preset(byte))),
        [wire::EQ_BASS_BOOST, level] if level <= 4 => {
            if model.eq_presets.iter().any(|o| o.value == 5) {
                out.push(Event::EqPreset(5));
            }
            out.push(Event::BassBoost(level + 1));
        }
        [preset, _] => {
            out.push(Event::EqPreset(preset));
            out.push(Event::Unknown { key: vec![field::EQ], raw: rec.to_vec() });
        }
        _ => out.push(Event::Malformed { raw: rec.to_vec(), reason: "EQ expects 1 or 2 bytes" }),
    }
}
