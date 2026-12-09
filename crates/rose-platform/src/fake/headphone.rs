//! A simulated headphone's control endpoint: the device side of the ZT wire
//! format that [`rose_proto`] speaks as the host. Pure and synchronous.
//!
//! Covered: EarFeel-i5, EarFree-i3 and HeadFeel. Other families are not
//! simulated yet.
//!
//! Host frames are `08 EE 00 00 00 | group | op | total length LE16 | payload |
//! sum8`; frames with another prefix, a wrong length or checksum, or a value
//! the simulator cannot report back are ignored. Notifications are
//! `09 FF 00 00 01 | group | op | total length LE16 | payload | sum8`, as
//! captured from an i5 (firmware 125). Find-device has no query: it is only
//! reported after a find command.
//!
//! How much is known about the answers to setters:
//!
//! * i5, seen live (2026-11-30): an empty acknowledgement carrying the
//!   setter's group/op (EQ `02 81`, game mode `06 83`), and after a noise-mode
//!   change also an empty `06 02` next to the full one.
//! * Guessed: the same acknowledgement for every other setter whose op has bit
//!   7 set (on all three models), and that every setter is followed by the
//!   report of the new value, so the session can confirm the write. The order
//!   of the empty and the full `06 02` is a guess too.
//! * Guessed: find-stop is reported as "both sides off" (`02 00`). HeadFeel
//!   find commands (`0E 02`, start and stop) are not answered: the host codec
//!   reads no find report for it.
//!
//! HeadFeel reports both levels in one `06 07` record (ANC, then transparency,
//! in a 12-byte frame) and the prompt volume on `0E 06`, as RoseLink 3.8.7's
//! receiver reads them.
//!
//! Without any capture: the i3's noise report (assumed to have the i5 layout,
//! the only one the codec reads) and every HeadFeel report.

use std::collections::BTreeMap;

use rose_proto::{Capability, Family, ModelSpec};

/// Group and operation of a report, which is also those of its query.
type Key = (u8, u8);

const BATTERY: Key = (0x01, 0x01);
const BATTERY_SINGLE: Key = (0x01, 0x03);
const EQ: Key = (0x02, 0x01);
const CUSTOM_EQ: Key = (0x02, 0x02);
const GAIN: Key = (0x02, 0x03);
const TOUCH_ACTIONS: Key = (0x04, 0x01);
const NOISE: Key = (0x06, 0x02);
const GAME_MODE: Key = (0x06, 0x03);
const TRANSPARENCY_LEVEL: Key = (0x06, 0x04);
const ANC_CYCLE: Key = (0x06, 0x05);
const ANC_LEVEL: Key = (0x06, 0x07);
/// On i3/i5 this byte is multipoint as well (`0` = on).
const AUDIO: Key = (0x08, 0x01);
const MULTIPOINT: Key = (0x08, 0x02);
const TOUCH_ENABLED: Key = (0x0A, 0x01);
const HIDE_SEARCH: Key = (0x0B, 0x01);
const EAR_DETECTION: Key = (0x0C, 0x01);
const FIRMWARE: Key = (0x0D, 0x01);
const FIND: Key = (0x0E, 0x02);
const PROMPT_VOLUME: Key = (0x0E, 0x03);
const PROMPT_VOLUME_HEADFEEL: Key = (0x0E, 0x06);

/// The header-only `06 02` an i5 sends on a noise-mode change, byte for byte
/// (its length field says 14).
const I5_EMPTY_NOISE: [u8; 10] = [0x09, 0xFF, 0x00, 0x00, 0x01, 0x06, 0x02, 0x0E, 0x00, 0x1F];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant {
    I3,
    I5,
    HeadFeel,
}

/// A headphone's control endpoint: takes the frames the host writes, answers
/// with the notifications the real model sends.
pub(crate) struct SimHeadphone {
    model: &'static ModelSpec,
    variant: Variant,
    /// Report payload per key, for the capabilities the model lists only.
    records: BTreeMap<Key, Vec<u8>>,
}

impl SimHeadphone {
    /// A headphone of `model` with plausible initial state (battery, firmware,
    /// noise mode, every value the model reports). `None` for a family the
    /// simulator does not speak yet.
    pub(crate) fn new(model: &'static ModelSpec) -> Option<Self> {
        if model.family != Family::Zt {
            return None;
        }
        let variant = match model.id {
            "EARFREE_I3" => Variant::I3,
            "EARFREE_I5" => Variant::I5,
            "HEADFREE" => Variant::HeadFeel,
            _ => return None,
        };
        let records = model
            .capabilities
            .iter()
            .filter_map(|&capability| initial_record(variant, capability))
            .collect();
        Some(Self { model, variant, records })
    }

    /// One complete frame the host wrote; returns the notifications the
    /// headphone sends back, in order (possibly none). Unknown or malformed
    /// frames are ignored (empty), never panic.
    pub(crate) fn write(&mut self, frame: &[u8]) -> Vec<Vec<u8>> {
        let Some((group, op, payload)) = parse(frame) else {
            return Vec::new();
        };
        if payload.is_empty() {
            return self
                .records
                .get(&(group, op))
                .map(|record| notification((group, op), record))
                .into_iter()
                .collect();
        }
        if (group, op) == (0x0E, 0x82) {
            return self.find(payload);
        }
        let Some(key) = self.set(group, op, payload) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(3);
        // HeadFeel's prompt volume setter (`0E 03`) has no bit 7: no acknowledgement.
        if op & 0x80 != 0 {
            out.push(notification((group, op), &[]));
        }
        if key == NOISE && self.variant == Variant::I5 {
            out.push(I5_EMPTY_NOISE.to_vec());
        }
        out.push(notification(key, &self.records[&key]));
        out
    }

    /// Applies a setter and returns the key of the record it changed; `None`
    /// when the model does not take it.
    fn set(&mut self, group: u8, op: u8, payload: &[u8]) -> Option<Key> {
        let headfeel = self.variant == Variant::HeadFeel;
        let (key, value) = match (group, op, payload) {
            (0x06, 0x82, _) => (NOISE, self.noise_record(payload)?),
            (0x06, 0x87 | 0x84, &[wire]) if headfeel => {
                let slot = usize::from(op == 0x84);
                self.records.get_mut(&ANC_LEVEL)?[slot] = self.level_index(wire)?;
                return Some(ANC_LEVEL);
            }
            (0x06, 0x87, &[wire]) => (ANC_LEVEL, vec![self.level_index(wire)?]),
            (0x06, 0x84, &[wire]) => (TRANSPARENCY_LEVEL, vec![self.level_index(wire)?]),
            (0x06, 0x85, &[0..=1, 0..=1, 0..=1, 0..=1]) => (ANC_CYCLE, payload.to_vec()),
            (0x02, 0x81, &[0..=3]) => (EQ, payload.to_vec()),
            (0x02, 0x82, _) if payload.len() == 10 => (CUSTOM_EQ, payload.to_vec()),
            (0x02, 0x83, &[1..=3]) => (GAIN, payload.to_vec()),
            (0x06, 0x83, &[0..=1]) => (GAME_MODE, payload.to_vec()),
            (0x08, 0x81, &[wire]) if wire <= if headfeel { 3 } else { 1 } => {
                (AUDIO, payload.to_vec())
            }
            (0x08, 0x82, &[0..=1]) => (MULTIPOINT, payload.to_vec()),
            (0x0A, 0x81, &[0..=1]) => (TOUCH_ENABLED, payload.to_vec()),
            (0x04, 0x81, &[side @ 0..=1, gesture @ 0..=3, action @ 0..=7]) => {
                self.records.get_mut(&TOUCH_ACTIONS)?[usize::from(side * 4 + gesture)] = action;
                return Some(TOUCH_ACTIONS);
            }
            (0x0C, 0x81, &[0..=1]) => (EAR_DETECTION, payload.to_vec()),
            (0x0E, 0x83, &[0..=4]) if !headfeel => (PROMPT_VOLUME, payload.to_vec()),
            (0x0E, 0x03, &[1..=5]) if headfeel => (PROMPT_VOLUME_HEADFEEL, payload.to_vec()),
            // The setter sends `01` for on, the report reads `00` as on.
            (0x0B, 0x81, &[wire @ 0..=1]) => (HIDE_SEARCH, vec![1 - wire]),
            _ => return None,
        };
        *self.records.get_mut(&key)? = value;
        Some(key)
    }

    /// The `0602` payload (ANC, normal, wind, transparency) for a noise-mode
    /// setter, which must select exactly one mode.
    fn noise_record(&self, payload: &[u8]) -> Option<Vec<u8>> {
        if payload.iter().any(|&flag| flag > 1)
            || payload.iter().filter(|&&flag| flag == 1).count() != 1
        {
            return None;
        }
        match (self.variant, payload) {
            // i3 writes (ANC, transparency, normal).
            (Variant::I3, &[anc, transparency, normal]) => Some(vec![anc, normal, 0, transparency]),
            (Variant::I5 | Variant::HeadFeel, [_, _, _, _]) => Some(payload.to_vec()),
            _ => None,
        }
    }

    /// Level setters are `00..=02` on i5 and `01..=03` on HeadFeel; reports are
    /// `00..=02` on both.
    fn level_index(&self, wire: u8) -> Option<u8> {
        let index = match self.variant {
            Variant::HeadFeel => wire.checked_sub(1)?,
            Variant::I3 | Variant::I5 => wire,
        };
        (index <= 2).then_some(index)
    }

    fn find(&self, payload: &[u8]) -> Vec<Vec<u8>> {
        if !self.model.has(Capability::FindDevice) {
            return Vec::new();
        }
        let status = match *payload {
            [side @ 0..=1, 1] => [side, 1],
            [3, 0] if self.variant != Variant::HeadFeel => [2, 0],
            _ => return Vec::new(),
        };
        let mut out = vec![notification((0x0E, 0x82), &[])];
        if self.variant != Variant::HeadFeel {
            out.push(notification(FIND, &status));
        }
        out
    }
}

/// The record a capability is reported in and its value at power-on. i5 values
/// other than battery and noise mode are the ones read from a real unit.
/// `None` for capabilities without a query.
fn initial_record(variant: Variant, capability: Capability) -> Option<(Key, Vec<u8>)> {
    let headfeel = variant == Variant::HeadFeel;
    let (key, value): (Key, &[u8]) = match capability {
        // HeadFeel: one cell, 80 %.
        Capability::Battery if headfeel => (BATTERY_SINGLE, &[80]),
        // Left 80 %, right 75 %, not charging, case 60 %.
        Capability::Battery => (BATTERY, &[0, 1, 80, 75, 0, 0, 60]),
        // HeadFeel offers custom EQ and gain from firmware 130.
        Capability::Firmware if headfeel => (FIRMWARE, &[1, 3, 0, 0]),
        Capability::Firmware => (FIRMWARE, &[1, 2, 5, 0]),
        Capability::NoiseMode => (NOISE, &[1, 0, 0, 0]),
        // HeadFeel: one `06 07` record, ANC level 5 and transparency level 1.
        Capability::AncLevel | Capability::TransparencyLevel if headfeel => (ANC_LEVEL, &[2, 0]),
        Capability::AncLevel => (ANC_LEVEL, &[2]),
        Capability::TransparencyLevel => (TRANSPARENCY_LEVEL, &[0]),
        Capability::AncCycle => (ANC_CYCLE, &[1, 1, 1, 1]),
        Capability::EqPreset => (EQ, &[1]),
        Capability::CustomEq => (CUSTOM_EQ, &[0; 10]),
        Capability::GameMode => (GAME_MODE, &[1]),
        Capability::AudioMode => (AUDIO, &[1]),
        // Off in both encodings: HeadFeel `00`, i3/i5 audio byte `01` (LDAC).
        Capability::Multipoint if headfeel => (MULTIPOINT, &[0]),
        Capability::Multipoint => (AUDIO, &[1]),
        Capability::TouchEnabled => (TOUCH_ENABLED, &[0]),
        // Left single/double/triple/long, then right.
        Capability::TouchActions => match variant {
            Variant::I5 => (TOUCH_ACTIONS, &[6, 5, 2, 4, 6, 5, 3, 7]),
            Variant::I3 => (TOUCH_ACTIONS, &[6, 5, 2, 6, 6, 5, 3, 6]),
            Variant::HeadFeel => (TOUCH_ACTIONS, &[5, 3, 2, 6, 6, 7, 4, 6]),
        },
        Capability::EarDetection => (EAR_DETECTION, &[1]),
        // Level 2: i3/i5 report it minus one.
        Capability::PromptVolume if headfeel => (PROMPT_VOLUME_HEADFEEL, &[2]),
        Capability::PromptVolume => (PROMPT_VOLUME, &[1]),
        Capability::GainLevel => (GAIN, &[2]),
        Capability::HideSearch => (HIDE_SEARCH, &[1]),
        _ => return None,
    };
    Some((key, value.to_vec()))
}

fn sum8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, byte| sum.wrapping_add(*byte))
}

/// Group, operation and payload of a well-formed host frame.
fn parse(frame: &[u8]) -> Option<(u8, u8, &[u8])> {
    let (&sum, body) = frame.split_last()?;
    let &[0x08, 0xEE, 0x00, 0x00, 0x00, group, op, low, high, ref payload @ ..] = body else {
        return None;
    };
    (usize::from(u16::from_le_bytes([low, high])) == frame.len() && sum == sum8(body))
        .then_some((group, op, payload))
}

/// One notification; with an empty payload it is an acknowledgement.
fn notification((group, op): Key, payload: &[u8]) -> Vec<u8> {
    // Payloads are at most ten bytes, so the length fits the low byte.
    let total = 10 + payload.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&[0x09, 0xFF, 0x00, 0x00, 0x01, group, op, total as u8, 0x00]);
    out.extend_from_slice(payload);
    out.push(sum8(&out));
    out
}

#[cfg(test)]
mod tests {
    use rose_proto::{
        BatteryCell, Codec, Command, Event, FindTarget, NoiseMode, TouchSlot, codec_for,
    };
    use rose_registry::{MODELS, by_id};

    use super::*;

    const ZT_IDS: [&str; 3] = ["EARFREE_I5", "EARFREE_I3", "HEADFREE"];

    fn rig(id: &str) -> (SimHeadphone, Box<dyn Codec>) {
        let model = &by_id(id)[0];
        (SimHeadphone::new(model).expect("ZT model is simulated"), codec_for(model))
    }

    fn exchange(sim: &mut SimHeadphone, codec: &mut dyn Codec, frames: &[Vec<u8>]) -> Vec<Event> {
        let replies: Vec<Vec<u8>> = frames.iter().flat_map(|frame| sim.write(frame)).collect();
        replies.iter().flat_map(|reply| codec.feed(reply)).collect()
    }

    fn handshake(sim: &mut SimHeadphone, codec: &mut dyn Codec) -> Vec<Event> {
        let frames: Vec<Vec<u8>> =
            codec.init_sequence().into_iter().map(|step| step.frame).collect();
        exchange(sim, codec, &frames)
    }

    fn reports(event: &Event, capability: Capability) -> bool {
        use Capability as C;
        matches!(
            (capability, event),
            (C::Battery, Event::Battery { .. })
                | (C::Firmware, Event::Firmware { .. })
                | (C::NoiseMode, Event::NoiseMode(_))
                | (C::AncLevel, Event::AncLevel(_))
                | (C::TransparencyLevel, Event::TransparencyLevel(_))
                | (C::AncCycle, Event::AncCycle(_))
                | (C::EqPreset, Event::EqPreset(_))
                | (C::CustomEq, Event::CustomEq(_))
                | (C::GameMode, Event::GameMode(_))
                | (C::Multipoint, Event::Multipoint(_))
                | (C::AudioMode, Event::AudioMode(_))
                | (C::TouchEnabled, Event::TouchEnabled(_))
                | (C::TouchActions, Event::TouchActions(_))
                | (C::EarDetection, Event::EarDetection(_))
                | (C::PromptVolume, Event::PromptVolume(_))
                | (C::GainLevel, Event::GainLevel(_))
                | (C::HideSearch, Event::HideSearch(_))
        )
    }

    #[test]
    fn only_zt_models_are_simulated() {
        for model in MODELS {
            assert_eq!(
                SimHeadphone::new(model).is_some(),
                model.family == Family::Zt,
                "{}",
                model.id
            );
        }
    }

    #[test]
    fn handshake_reports_every_capability_that_has_a_query() {
        for id in ZT_IDS {
            let (mut sim, mut codec) = rig(id);
            let events = handshake(&mut sim, codec.as_mut());
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, Event::Unknown { .. } | Event::Malformed { .. })),
                "{id}: {events:?}"
            );
            for &capability in codec.model().capabilities {
                let reported = events.iter().any(|e| reports(e, capability));
                // Find-device has no query.
                let unasked = capability == Capability::FindDevice;
                assert_eq!(reported, !unasked, "{id}: {capability:?}");
            }
            if id == "HEADFREE" {
                let query = codec.query(&[Capability::AncLevel]).unwrap();
                assert_eq!(
                    exchange(&mut sim, codec.as_mut(), &query),
                    [Event::AncLevel(5), Event::TransparencyLevel(1)]
                );
            }
        }
    }

    #[test]
    fn i5_starts_with_the_documented_battery_firmware_and_noise_mode() {
        let (mut sim, mut codec) = rig("EARFREE_I5");
        let events = handshake(&mut sim, codec.as_mut());
        let cell = |percent, charging| {
            Some(BatteryCell { raw: percent, percent: Some(percent), charging, in_case: None })
        };
        for expected in [
            Event::Battery {
                left: cell(80, Some(false)),
                right: cell(75, Some(false)),
                case: cell(60, None),
            },
            Event::Firmware { raw: vec![1, 2, 5], display: "125".into() },
            Event::NoiseMode(NoiseMode::Anc),
        ] {
            assert!(events.contains(&expected), "{expected:?} not in {events:?}");
        }
    }

    /// The notifications of rose_reverse `i5_live_read_2026-10-18.jsonl` for
    /// the values the simulator starts with unchanged.
    #[test]
    fn i5_reports_are_byte_for_byte_those_of_a_real_unit() {
        let (mut sim, mut codec) = rig("EARFREE_I5");
        let replies: Vec<String> = codec
            .init_sequence()
            .iter()
            .flat_map(|step| sim.write(&step.frame))
            .map(|reply| reply.iter().map(|b| format!("{b:02x}")).collect())
            .collect();
        for live in [
            "09ff00000102010b000118",
            "09ff00000106030b00011e",
            "09ff00000108010b00011e",
            "09ff0000010d010e00010205002d",
            "09ff00000104011200060502040605030746",
            "09ff0000010a010b00001f",
            "09ff00000106050e000101010126",
            "09ff0000010c010b000122",
            "09ff00000106070b000223",
            "09ff00000106040b00001e",
            "09ff0000010e030b000126",
        ] {
            assert!(replies.iter().any(|reply| reply == live), "{live} not in {replies:?}");
        }
    }

    #[test]
    fn i5_answers_a_noise_change_like_the_real_unit() {
        let (mut sim, mut codec) = rig("EARFREE_I5");
        let frames = codec.encode(&Command::SetNoiseMode(NoiseMode::Normal)).unwrap();
        let events = exchange(&mut sim, codec.as_mut(), &frames);
        assert!(
            matches!(
                &events[..],
                [Event::Acknowledged { key }, Event::Unknown { .. }, Event::NoiseMode(NoiseMode::Normal)]
                    if key == &[0x06, 0x82]
            ),
            "{events:?}"
        );
    }

    /// Every command the family could take, with every value the model offers;
    /// the codec's `encode` decides which ones the model accepts.
    fn commands(model: &'static ModelSpec) -> Vec<Command> {
        let mut commands = Vec::new();
        commands.extend(model.noise_modes.iter().map(|&m| Command::SetNoiseMode(m)));
        commands.extend(model.anc_levels.iter().rev().map(|&l| Command::SetAncLevel(l)));
        commands.extend(
            model.transparency_levels.iter().rev().map(|&l| Command::SetTransparencyLevel(l)),
        );
        commands.extend([
            Command::SetAncCycle(vec![NoiseMode::Anc, NoiseMode::Transparency]),
            Command::SetAncCycle(vec![NoiseMode::Normal, NoiseMode::Wind]),
            Command::SetCustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1]),
        ]);
        commands.extend(model.eq_presets.iter().map(|o| Command::SetEqPreset(o.value)));
        commands.extend(model.audio_modes.iter().map(|o| Command::SetAudioMode(o.value)));
        for on in [true, false, true] {
            commands.extend([
                Command::SetGameMode(on),
                Command::SetMultipoint(on),
                Command::SetTouchEnabled(on),
                Command::SetEarDetection(on),
                Command::SetHideSearch(on),
            ]);
        }
        for &slot in model.touch_slots {
            commands.extend(
                model
                    .touch_actions
                    .iter()
                    .map(|o| Command::SetTouchAction { slot, action: o.value }),
            );
        }
        commands.extend(model.prompt_volume_levels.iter().map(|&l| Command::SetPromptVolume(l)));
        commands.extend((0..=2).map(Command::SetGainLevel));
        commands.extend(
            [FindTarget::Left, FindTarget::Right, FindTarget::Both, FindTarget::Stop]
                .map(Command::FindDevice),
        );
        commands
    }

    /// The capability a command changes and whether `event` shows its value.
    fn expectation(command: &Command, event: &Event) -> (Capability, bool) {
        use Capability as C;
        let action_of = |items: &[(TouchSlot, u8)], slot| {
            items.iter().find(|(s, _)| *s == slot).map(|(_, a)| *a)
        };
        match command {
            Command::SetNoiseMode(v) => (C::NoiseMode, *event == Event::NoiseMode(*v)),
            Command::SetAncLevel(v) => (C::AncLevel, *event == Event::AncLevel(*v)),
            Command::SetTransparencyLevel(v) => {
                (C::TransparencyLevel, *event == Event::TransparencyLevel(*v))
            }
            Command::SetAncCycle(v) => (
                C::AncCycle,
                matches!(event, Event::AncCycle(got) if got.len() == v.len() && v.iter().all(|m| got.contains(m))),
            ),
            Command::SetCustomEq(v) => (C::CustomEq, *event == Event::CustomEq(v.clone())),
            Command::SetEqPreset(v) => (C::EqPreset, *event == Event::EqPreset(*v)),
            Command::SetAudioMode(v) => (C::AudioMode, *event == Event::AudioMode(*v)),
            Command::SetGameMode(v) => (C::GameMode, *event == Event::GameMode(*v)),
            Command::SetMultipoint(v) => (C::Multipoint, *event == Event::Multipoint(*v)),
            Command::SetTouchEnabled(v) => (C::TouchEnabled, *event == Event::TouchEnabled(*v)),
            Command::SetEarDetection(v) => (C::EarDetection, *event == Event::EarDetection(*v)),
            Command::SetHideSearch(v) => (C::HideSearch, *event == Event::HideSearch(*v)),
            Command::SetTouchAction { slot, action } => (
                C::TouchActions,
                matches!(event, Event::TouchActions(items) if action_of(items, *slot) == Some(*action)),
            ),
            Command::SetPromptVolume(v) => (C::PromptVolume, *event == Event::PromptVolume(*v)),
            Command::SetGainLevel(v) => (C::GainLevel, *event == Event::GainLevel(*v)),
            Command::FindDevice(target) => {
                let (left, right) = match target {
                    FindTarget::Left | FindTarget::Both => (true, false),
                    FindTarget::Right => (false, true),
                    FindTarget::Stop => (false, false),
                };
                (
                    C::FindDevice,
                    *event == Event::FindStatus { left: Some(left), right: Some(right) },
                )
            }
            other => panic!("not generated: {other:?}"),
        }
    }

    #[test]
    fn every_accepted_setter_is_reported_and_kept() {
        for id in ZT_IDS {
            let (mut sim, mut codec) = rig(id);
            let model = codec.model();
            let mut covered = Vec::new();
            for command in commands(model) {
                let Ok(frames) = codec.encode(&command) else { continue };
                let events = exchange(&mut sim, codec.as_mut(), &frames);
                let capability = expectation(&command, &Event::GameMode(false)).0;
                covered.push(capability);
                if capability == Capability::FindDevice && id == "HEADFREE" {
                    assert!(
                        events.iter().all(|e| matches!(e, Event::Acknowledged { .. })),
                        "{events:?}"
                    );
                    continue;
                }
                let shown = |events: &[Event]| events.iter().any(|e| expectation(&command, e).1);
                assert!(shown(&events), "{id}: {command:?} answered with {events:?}");
                if capability != Capability::FindDevice {
                    let query = codec.query(&[capability]).unwrap();
                    let events = exchange(&mut sim, codec.as_mut(), &query);
                    assert!(shown(&events), "{id}: {command:?} queried as {events:?}");
                }
            }
            for &capability in model.capabilities {
                let read_only = matches!(capability, Capability::Battery | Capability::Firmware);
                assert_eq!(covered.contains(&capability), !read_only, "{id}: {capability:?}");
            }
        }
    }

    /// A correctly framed host write, for values `encode` refuses to produce.
    fn host_frame(group: u8, op: u8, payload: &[u8]) -> Vec<u8> {
        let mut frame = vec![0x08, 0xEE, 0, 0, 0, group, op, (10 + payload.len()) as u8, 0];
        frame.extend_from_slice(payload);
        frame.push(sum8(&frame));
        frame
    }

    #[test]
    fn broken_frames_are_ignored() {
        for id in ZT_IDS {
            let (mut sim, mut codec) = rig(id);
            let mut valid: Vec<Vec<u8>> =
                codec.init_sequence().into_iter().map(|s| s.frame).collect();
            for command in commands(codec.model()) {
                valid.extend(codec.encode(&command).unwrap_or_default());
            }
            let before = handshake(&mut sim, codec.as_mut());
            for frame in &valid {
                for end in 0..frame.len() {
                    assert!(sim.write(&frame[..end]).is_empty(), "{id}: {:02x?}", &frame[..end]);
                }
                // Prefix, length field, checksum.
                for at in [0, 7, frame.len() - 1] {
                    let mut broken = frame.clone();
                    broken[at] ^= 0x01;
                    assert!(sim.write(&broken).is_empty(), "{id}: {broken:02x?}");
                }
                let mut long = frame.clone();
                long.push(0);
                assert!(sim.write(&long).is_empty(), "{id}: {long:02x?}");
            }
            assert!(sim.write(&[0xFF; 64]).is_empty());
            assert_eq!(handshake(&mut sim, codec.as_mut()), before, "{id}");
        }
    }

    #[test]
    fn unknown_commands_and_impossible_values_never_corrupt_the_state() {
        for id in ZT_IDS {
            let (mut sim, mut codec) = rig(id);
            let before = handshake(&mut sim, codec.as_mut());
            for group in 0..=0x10 {
                for op in 0..=0xFF {
                    for len in 1..=11 {
                        for fill in [0x04, 0x7F, 0xFF] {
                            // Ten-byte gain data is the one record without a value range.
                            if (group, op, len) == (0x02, 0x82, 10) {
                                continue;
                            }
                            let mut payload = vec![fill; len];
                            if fill == 0x04 {
                                // In range as a first byte, out of range after it.
                                payload[0] = 0;
                                if len == 1 {
                                    payload[0] = 9;
                                }
                            }
                            let replies = sim.write(&host_frame(group, op, &payload));
                            assert!(
                                replies.is_empty(),
                                "{id}: {group:02x} {op:02x} {payload:02x?}"
                            );
                        }
                    }
                }
            }
            assert_eq!(handshake(&mut sim, codec.as_mut()), before, "{id}");
        }
    }

    #[test]
    fn setters_of_capabilities_the_model_lacks_are_ignored() {
        let (mut i5, _) = rig("EARFREE_I5");
        // Custom EQ data, gain, HeadFeel multipoint, hide search.
        for (group, op, payload) in [
            (0x02, 0x82, &[0u8; 10][..]),
            (0x02, 0x83, &[1]),
            (0x08, 0x82, &[1]),
            (0x0B, 0x81, &[1]),
        ] {
            assert!(i5.write(&host_frame(group, op, payload)).is_empty(), "{group:02x} {op:02x}");
        }
        let (mut i3, _) = rig("EARFREE_I3");
        // Find, ear detection, prompt volume, firmware query.
        for frame in [
            host_frame(0x0E, 0x82, &[0, 1]),
            host_frame(0x0C, 0x81, &[0]),
            host_frame(0x0E, 0x83, &[0]),
            host_frame(0x0D, 0x01, &[]),
        ] {
            assert!(i3.write(&frame).is_empty(), "{frame:02x?}");
        }
    }

    #[test]
    fn simulator_is_send() {
        fn send<T: Send>() {}
        send::<SimHeadphone>();
    }
}
