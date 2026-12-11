//! RS Common V2 receive path: `DD HH [L T V…]… CS AA`.
//!
//! * `L = 1 + len(V)`; a record is `L + 1` bytes. `AA` may occur inside `V`, so
//!   frame ends are found by LTV walking plus checksum, never by splitting on
//!   `AA`.
//! * `CS` is either `sum(frame[0..n-2])` (whole frame) or `sum(frame[2..n-2])`
//!   (LTV area only), both `& 0xFF`.
//! * `L = 00` is RoseLink's compatibility case: the record's `V` extends to the
//!   checksum. Unlike RoseLink we still verify `CS` for it.
//! * Stream recovery is stricter than RoseLink's prefix/`AA` heuristic: the
//!   buffer is searched from the first `DD` for a candidate that walks exactly
//!   to its checksum; bytes in front of a later valid frame are reported as
//!   [`Event::Malformed`]. The buffer is capped at [`MAX_BUFFER`].
//!
//! A record that is framed correctly but whose value RoseLink would not apply
//! (e.g. `07 02`) is reported as [`Event::Unknown`] with the full `L T V`
//! record; a record too short or misaligned for its tag is
//! [`Event::Malformed`].

use crate::{
    BatteryCell, BatterySlot, Event, Gesture, ModelSpec, NoiseMode, PromptLanguage, Side,
    SpatialContent, SpatialMode, TouchSlot,
};

const HEAD: u8 = 0xdd;
const TAIL: u8 = 0xaa;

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
            match self.buf.iter().position(|&b| b == HEAD) {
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
            if let Some((len, records)) = frame_at(&self.buf) {
                for (start, end) in records {
                    decode_record(model, &self.buf[start..end], &mut events);
                }
                self.buf.drain(..len);
                continue;
            }
            // The leading DD does not start a valid frame. If a later one does,
            // what precedes it is a lost or corrupt frame.
            let later = (1..self.buf.len())
                .filter(|&p| self.buf[p] == HEAD)
                .find(|&p| frame_at(&self.buf[p..]).is_some());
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

/// Finds the shortest prefix of `buf` (which starts with `DD`) that is a valid
/// frame. Returns its length and the `(start, end)` range of each record
/// (`L T V`, relative to `buf`).
fn frame_at(buf: &[u8]) -> Option<(usize, Vec<(usize, usize)>)> {
    (5..buf.len()).filter(|&i| buf[i] == TAIL).find_map(|i| {
        let records = walk(&buf[..=i])?;
        Some((i + 1, records))
    })
}

/// Validates one complete candidate `DD HH … CS AA` and splits it into records.
fn walk(frame: &[u8]) -> Option<Vec<(usize, usize)>> {
    let n = frame.len();
    if n < 6 || frame[0] != HEAD || frame[n - 1] != TAIL {
        return None;
    }
    let cs = frame[n - 2];
    let sum = |bytes: &[u8]| bytes.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    if sum(&frame[..n - 2]) != cs && sum(&frame[2..n - 2]) != cs {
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

/// RoseLink parses `2B..2E`/`31` by `int.parse` of the hex text, so a byte
/// whose hex digits are not both decimal (e.g. `0A`) fails and `12` reads 12.
fn bcd(byte: u8) -> Option<u8> {
    let (hi, lo) = (byte >> 4, byte & 0x0f);
    (hi <= 9 && lo <= 9).then_some(hi * 10 + lo)
}

fn noise_mode(wire: u8) -> Option<NoiseMode> {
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

fn touch_slot(id: u8) -> Option<TouchSlot> {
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

/// Sign-magnitude: bit 7 is the sign, the low 7 bits the magnitude.
fn sign_magnitude(byte: u8) -> i8 {
    let magnitude = (byte & 0x7f) as i8;
    if byte & 0x80 != 0 { -magnitude } else { magnitude }
}

/// Decodes one `L T V` record, appending zero or more events.
fn decode_record(model: &ModelSpec, rec: &[u8], out: &mut Vec<Event>) {
    let t = rec[1];
    let v = &rec[2..];
    let unknown = || Event::Unknown { key: vec![t], raw: rec.to_vec() };
    let malformed = |reason| Event::Malformed { raw: rec.to_vec(), reason };
    // A field whose V must be exactly one byte.
    let single = || (v.len() == 1).then(|| v[0]);

    match t {
        // Touch key bindings: (slot id, action) pairs.
        0x01 => {
            if v.is_empty() || !v.len().is_multiple_of(2) {
                out.push(malformed("touch bindings are not (id, action) pairs"));
                return;
            }
            // Later pairs override earlier ones, as RoseLink's map does.
            let mut actions: Vec<(u8, u8)> = Vec::new();
            for &[id, action] in v.as_chunks::<2>().0 {
                match actions.iter_mut().find(|(seen, _)| *seen == id) {
                    Some(entry) => entry.1 = action,
                    None => actions.push((id, action)),
                }
            }
            let mut known: Vec<(TouchSlot, u8, u8)> = Vec::new();
            for &(id, action) in &actions {
                match touch_slot(id) {
                    Some(slot) => known.push((slot, id, action)),
                    None => out.push(Event::Unknown { key: vec![t, id], raw: vec![id, action] }),
                }
            }
            known.sort_by_key(|&(_, id, _)| id);
            if !known.is_empty() {
                out.push(Event::TouchActions(known.into_iter().map(|(s, _, a)| (s, a)).collect()));
            }
        }
        // 00 = on.
        0x07 | 0x08 => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 0;
                out.push(if t == 0x07 { Event::TouchEnabled(on) } else { Event::EarDetection(on) });
            }
            Some(_) => out.push(unknown()),
        },
        0x09 => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) => out.push(noise_mode(b).map_or_else(unknown, Event::NoiseMode)),
        },
        0x0c => {
            if v.len() < 3 {
                out.push(malformed("battery needs 3 bytes"));
                return;
            }
            out.push(battery(model, v[0], v[1], v[2]));
            if v.len() > 3 {
                out.push(unknown());
            }
        }
        0x0d => {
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
        // 01 = on.
        0x0e | 0x32 => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 1;
                out.push(if t == 0x0e { Event::GameMode(on) } else { Event::Multipoint(on) });
            }
            Some(_) => out.push(unknown()),
        },
        0x2a => eq(model, rec, out),
        0x2b | 0x2c | 0x2d | 0x2e | 0x31 => {
            let Some(byte) = single() else {
                out.push(malformed("expected 1 byte"));
                return;
            };
            let Some(n) = bcd(byte) else {
                out.push(unknown());
                return;
            };
            out.push(match t {
                // SpeakFeel [speakfree]: RoseLink accepts only 0, 1, 4, 5, 6.
                0x2b if model.id == "SPEAKFREE" && !matches!(n, 0 | 1 | 4 | 5 | 6) => unknown(),
                0x2b => Event::AudioMode(n),
                0x2c => Event::AncLevel(n),
                0x2d => Event::TransparencyLevel(n),
                0x2e => Event::PromptVolume(n),
                _ => match n {
                    0 => Event::PromptLanguage(PromptLanguage::Chinese),
                    1 => Event::PromptLanguage(PromptLanguage::English),
                    _ => unknown(),
                },
            });
        }
        // Find: partial updates. 1/2 start left/right, 3 both, 4 stop both,
        // 5/6 stop left/right.
        0x2f => {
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
        // ANC cycle: ANC, wind, normal, transparency.
        0x36 => {
            if v.len() < 4 {
                out.push(malformed("ANC cycle needs 4 flags"));
                return;
            }
            if v[..4].iter().any(|&f| f > 1) {
                out.push(unknown());
                return;
            }
            let order =
                [NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency];
            out.push(Event::AncCycle(
                order.iter().zip(&v[..4]).filter(|(_, f)| **f == 1).map(|(m, _)| *m).collect(),
            ));
            if v.len() > 4 {
                out.push(unknown());
            }
        }
        0x3e => {
            if v.is_empty() {
                out.push(malformed("custom EQ has no gains"));
            } else {
                out.push(Event::CustomEq(v.iter().map(|&b| sign_magnitude(b)).collect()));
            }
        }
        0x45 | 0x46 => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b) if b <= if t == 0x45 { 2 } else { 6 } => {
                out.push(if t == 0x45 { Event::GainLevel(b) } else { Event::HearingProtection(b) });
            }
            Some(_) => out.push(unknown()),
        },
        // 3B tap switch: 00 off, 01 on.
        0x3b => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => out.push(Event::TapEnabled(b == 1)),
            Some(_) => out.push(unknown()),
        },
        // 3C tap bindings: (slot, action) pairs; slots 02/03 left, 12/13 right.
        0x3c => {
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
                match touch_slot(id)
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
        // 49: two bytes are the full (activated, mode) snapshot; RoseLink reports
        // the mode as off while not activated. Four or six bytes are extended
        // firmware data.
        0x49 => match *v {
            [active @ (0 | 1), mode @ (0 | 1)] => {
                out.push(Event::IndependentMicActive(active == 1));
                out.push(Event::IndependentMicMode(active == 1 && mode == 1));
            }
            [_, _] | [_, _, _, _] | [_, _, _, _, _, _] => out.push(unknown()),
            _ => out.push(malformed("independent mic expects 2, 4 or 6 bytes")),
        },
        // RoseLink 3.8.7 `RsCommonV2Receiver`: `_handleSpatialAudio` (33) and
        // `_handleEarAdaptiveMode` (3A) take 00/01 with 01 = on;
        // `_handleSpatialAudioMode` (38) 00 off, 01 head tracking, 02 fixed;
        // `_handleSpatialAudioMusicMode` (3D) 00 TV, 01 music, 02 movie, 03 game.
        // Other values are logged and skipped, as the TX bytes mirror.
        0x33 | 0x3a => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(b @ (0 | 1)) => {
                let on = b == 1;
                out.push(if t == 0x33 { Event::SpatialAudio(on) } else { Event::EarAdaptive(on) });
            }
            Some(_) => out.push(unknown()),
        },
        0x38 => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(0) => out.push(Event::SpatialMode(SpatialMode::Off)),
            Some(1) => out.push(Event::SpatialMode(SpatialMode::HeadTracking)),
            Some(2) => out.push(Event::SpatialMode(SpatialMode::Fixed)),
            Some(_) => out.push(unknown()),
        },
        0x3d => match single() {
            None => out.push(malformed("expected 1 byte")),
            Some(0) => out.push(Event::SpatialContent(SpatialContent::Tv)),
            Some(1) => out.push(Event::SpatialContent(SpatialContent::Music)),
            Some(2) => out.push(Event::SpatialContent(SpatialContent::Movie)),
            Some(3) => out.push(Event::SpatialContent(SpatialContent::Game)),
            Some(_) => out.push(unknown()),
        },
        // 34 MAC pair, 35 time sync, FE and the SDK tags.
        _ => out.push(unknown()),
    }
}

/// `0C`: left, right, case. Slots the model does not display are omitted.
fn battery(model: &ModelSpec, left: u8, right: u8, case: u8) -> Event {
    let shown = |slot| model.battery_slots.is_empty() || model.battery_slots.contains(&slot);
    // Percent is the low 7 bits; FF and values above 100 are "unavailable".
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
    // Bit 7 of an earbud byte is "in case" (FF is the invalid marker). The case
    // byte's bit 7 has no known meaning.
    let earbud_in_case = |raw: u8| (raw != 0xff).then_some(raw & 0x80 != 0);

    // Bit 7 of the earbud bytes is "in case". A case reading counts as current
    // only if it is 1..=100 and at least one in-case earbud has a real reading;
    // otherwise RoseLink shows its cached value, and so does the session.
    let case_percent = if model.single_battery {
        percent(case)
    } else {
        let in_case_with_reading = |raw: u8| raw & 0x80 != 0 && raw != 0xff;
        (in_case_with_reading(left) || in_case_with_reading(right))
            .then(|| percent(case).filter(|p| *p >= 1))
            .flatten()
    };
    Event::Battery {
        left: shown(BatterySlot::Left).then(|| {
            cell(left, percent(left), earbud_in_case(left).filter(|_| !model.single_battery))
        }),
        right: shown(BatterySlot::Right).then(|| {
            cell(right, percent(right), earbud_in_case(right).filter(|_| !model.single_battery))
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
        [wire] => out.push(Event::EqPreset(match wire {
            0 => 1,
            1 => 0,
            other => other,
        })),
        [5, level] if level <= 4 => {
            if model.eq_presets.iter().any(|o| o.value == 5) {
                out.push(Event::EqPreset(5));
            }
            out.push(Event::BassBoost(level + 1));
        }
        [preset, _] => {
            out.push(Event::EqPreset(preset));
            out.push(Event::Unknown { key: vec![0x2a], raw: rec.to_vec() });
        }
        _ => out.push(Event::Malformed { raw: rec.to_vec(), reason: "EQ expects 1 or 2 bytes" }),
    }
}
