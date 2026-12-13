//! A simulated RS Common V2 headphone: the device side of [`super::wire`].
//!
//! The device holds one record value per field (`L T V` without the `L T`),
//! stored the way it is reported: `07`/`08` as the inverted wire byte, `2A` as
//! `[preset]` or `[05, level]`, `01`/`3C` as every `(slot, action)` pair, `49`
//! as `[activated, mode]`. A query `FA <field>…` is answered with one frame
//! holding a record per stored field in the order asked; a setter is answered
//! with one frame holding the record of the field it wrote.
//!
//! Evidence: there is no capture of a V2 device. The frame layout and the
//! report formats are RoseLink 3.8.7's `RsCommonV2Receiver` as the codec reads
//! it; the whole-frame checksum is the `dd 00 02 09 01 e9 aa` vector of
//! `test_i7_protocol.py`. Guessed, because nothing documents them: that every
//! accepted setter is followed by the report of the field it wrote (RoseLink
//! confirms writes from reports), that no setter has a separate empty
//! acknowledgement, that `2F` (find) is only reported after a find command and
//! never answers a query, that `35` (time sync) is not answered, and the
//! initial values.
//!
//! A write the model cannot take (a Capability it lacks, a value outside its
//! option lists, a bad length) is ignored.
//!
//! [`Behavior`] belongs to a record, and a record can carry several
//! Capabilities (`2A` is both the EQ preset and the bass-boost level). Its
//! Behavior is Silent if any Capability the model offers on its field is
//! Silent, else Ignored if any is Ignored, else Normal. Silent keeps applying
//! setters but drops the record from every reply; Ignored keeps the stored
//! value and reports it.

use std::collections::BTreeMap;

use super::wire::{self, Checksum, field};
use crate::sim::{Behavior, Behaviors};
use crate::{
    Capability, Gesture, ModelSpec, NoiseMode, PromptLanguage, Side, SpatialContent, SpatialMode,
    TouchSlot,
};

type Records = BTreeMap<u8, Vec<u8>>;

pub(crate) struct Device {
    model: &'static ModelSpec,
    records: Records,
}

impl Device {
    pub(crate) fn new(model: &'static ModelSpec) -> Self {
        let records = model.capabilities.iter().flat_map(|&c| initial(model, c)).collect();
        Self { model, records }
    }

    pub(crate) fn write(&mut self, frame: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let Some((_, body)) = wire::parse_tx(frame) else {
            return Vec::new();
        };
        match body {
            [wire::QUERY, ids @ ..] => self.report(ids, behaviors),
            [field::FIND_DEVICE, value @ ..] => self.find(value, behaviors),
            [tag, value @ ..] => self.set(*tag, value, behaviors),
            [] => Vec::new(),
        }
    }

    fn set(&mut self, tag: u8, value: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let Some(record) = self.accept(tag, value) else {
            return Vec::new();
        };
        if self.behavior(tag, behaviors) != Behavior::Ignored {
            self.records.insert(tag, record);
        }
        self.report(&[tag], behaviors)
    }

    fn find(&self, value: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let [byte] = *value else {
            return Vec::new();
        };
        let offered = self.model.find_targets.iter().any(|&t| wire::find_target_wire(t) == byte);
        let silenced = self.behavior(field::FIND_DEVICE, behaviors) != Behavior::Normal;
        if !offered || !self.model.has(Capability::FindDevice) || silenced {
            return Vec::new();
        }
        vec![wire::rx_frame(&wire::record(field::FIND_DEVICE, value), Checksum::Whole)]
    }

    fn report(&self, fields: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let records: Vec<u8> =
            fields.iter().filter_map(|&f| self.record(f, behaviors)).flatten().collect();
        if records.is_empty() {
            return Vec::new();
        }
        vec![wire::rx_frame(&records, Checksum::Whole)]
    }

    fn record(&self, tag: u8, behaviors: &Behaviors) -> Option<Vec<u8>> {
        let value = self.records.get(&tag)?;
        (self.behavior(tag, behaviors) != Behavior::Silent).then(|| wire::record(tag, value))
    }

    fn behavior(&self, tag: u8, behaviors: &Behaviors) -> Behavior {
        let of_field: Vec<Behavior> = self
            .model
            .capabilities
            .iter()
            .filter(|&&c| wire::query_ids(c).contains(&tag))
            .map(|&c| behaviors.of(c))
            .collect();
        if of_field.contains(&Behavior::Silent) {
            Behavior::Silent
        } else if of_field.contains(&Behavior::Ignored) {
            Behavior::Ignored
        } else {
            Behavior::Normal
        }
    }

    /// The record a setter leaves behind, or `None` when the model cannot take
    /// it.
    fn accept(&self, tag: u8, v: &[u8]) -> Option<Vec<u8>> {
        use Capability as C;
        let m = self.model;
        let (capability, record) = match tag {
            field::TOUCH_ENABLED => (C::TouchEnabled, flag(v)?),
            field::EAR_DETECTION => (C::EarDetection, flag(v)?),
            field::NOISE_MODE => {
                let byte = single(v)?;
                m.noise_modes.contains(&wire::noise_mode(byte)?).then_some(())?;
                (C::NoiseMode, vec![byte])
            }
            field::GAME_MODE => (C::GameMode, flag(v)?),
            field::MULTIPOINT => (C::Multipoint, flag(v)?),
            field::ANC_LEVEL => (C::AncLevel, listed(v, m.anc_levels)?),
            field::TRANSPARENCY_LEVEL => (C::TransparencyLevel, listed(v, m.transparency_levels)?),
            field::PROMPT_VOLUME => (C::PromptVolume, listed(v, m.prompt_volume_levels)?),
            field::PROMPT_LANGUAGE => {
                let byte = single(v)?;
                wire::prompt_language(byte)?;
                (C::PromptLanguage, vec![byte])
            }
            field::AUDIO_MODE => {
                let byte = single(v)?;
                m.audio_modes.iter().any(|o| o.value == byte).then_some(())?;
                (C::AudioMode, vec![byte])
            }
            field::ANC_CYCLE => (C::AncCycle, self.cycle(v)?),
            field::EQ => self.eq(v)?,
            field::CUSTOM_EQ => {
                (v.len() == 10 && v.iter().all(|&b| wire::eq_gain(b).abs() <= 6)).then_some(())?;
                (C::CustomEq, v.to_vec())
            }
            field::TOUCH_ACTIONS => {
                let [id, action] = *v else {
                    return None;
                };
                let slot = wire::touch_slot(id)?;
                m.touch_slots.contains(&slot).then_some(())?;
                (C::TouchActions, self.with_action(tag, id, action)?)
            }
            field::TAP_ACTIONS => {
                let [id, action] = *v else {
                    return None;
                };
                (C::TapControl, self.with_action(tag, id, action)?)
            }
            field::TAP_ENABLED => (C::TapControl, flag(v)?),
            field::GAIN_LEVEL => (C::GainLevel, at_most(v, 2)?),
            field::HEARING_PROTECTION => (C::HearingProtection, at_most(v, 6)?),
            field::SPATIAL_AUDIO => (C::SpatialAudio, flag(v)?),
            field::SPATIAL_MODE => {
                let byte = single(v)?;
                wire::spatial_mode(byte)?;
                (C::SpatialAudio, vec![byte])
            }
            field::SPATIAL_CONTENT => {
                let byte = single(v)?;
                wire::spatial_content(byte)?;
                (C::SpatialAudio, vec![byte])
            }
            field::EAR_ADAPTIVE => (C::EarAdaptive, flag(v)?),
            field::INDEPENDENT_MIC => (C::IndependentMic, self.mic(v)?),
            _ => return None,
        };
        m.has(capability).then_some(record)
    }

    /// `36`: four 0/1 flags, each set one for a mode the model offers.
    fn cycle(&self, v: &[u8]) -> Option<Vec<u8>> {
        if v.len() != wire::ANC_CYCLE_ORDER.len() || v.iter().any(|&f| f > 1) {
            return None;
        }
        let offered = wire::ANC_CYCLE_ORDER
            .iter()
            .zip(v)
            .all(|(mode, &flag)| flag == 0 || self.model.noise_modes.contains(mode));
        offered.then(|| v.to_vec())
    }

    /// `2A`: `[preset]`, or `[05, level]` for a level the model draws.
    fn eq(&self, v: &[u8]) -> Option<(Capability, Vec<u8>)> {
        match *v {
            [byte] => {
                let preset = wire::eq_preset(byte);
                let offered = self.model.eq_presets.iter().any(|o| o.value == preset);
                (offered && preset != wire::EQ_BASS_BOOST)
                    .then(|| (Capability::EqPreset, vec![byte]))
            }
            [wire::EQ_BASS_BOOST, level] => {
                let drawn = self.model.bass_boost_levels.contains(&level.checked_add(1)?);
                drawn.then(|| (Capability::BassBoost, v.to_vec()))
            }
            _ => None,
        }
    }

    /// `49`: `[kind, on]` sets one half of the stored `[activated, mode]`.
    fn mic(&self, v: &[u8]) -> Option<Vec<u8>> {
        let [kind, on @ (0 | 1)] = *v else {
            return None;
        };
        let index = match kind {
            wire::MIC_ACTIVE => 0,
            wire::MIC_MODE => 1,
            _ => return None,
        };
        let mut record = self.records.get(&field::INDEPENDENT_MIC)?.clone();
        record[index] = on;
        Some(record)
    }

    /// The stored `(slot, action)` pairs of `tag` with `action` set for `id`;
    /// `None` when the model does not bind that slot or offer that action.
    fn with_action(&self, tag: u8, id: u8, action: u8) -> Option<Vec<u8>> {
        self.model.touch_actions.iter().any(|o| o.value == action).then_some(())?;
        let mut record = self.records.get(&tag)?.clone();
        let pair = record.as_chunks_mut::<2>().0.iter_mut().find(|pair| pair[0] == id)?;
        pair[1] = action;
        Some(record)
    }
}

fn single(v: &[u8]) -> Option<u8> {
    match v {
        [byte] => Some(*byte),
        _ => None,
    }
}

fn flag(v: &[u8]) -> Option<Vec<u8>> {
    match v {
        [byte @ (0 | 1)] => Some(vec![*byte]),
        _ => None,
    }
}

fn listed(v: &[u8], offered: &[u8]) -> Option<Vec<u8>> {
    let byte = single(v)?;
    offered.contains(&byte).then(|| vec![byte])
}

fn at_most(v: &[u8], max: u8) -> Option<Vec<u8>> {
    let byte = single(v)?;
    (byte <= max).then(|| vec![byte])
}

fn middle(levels: &[u8]) -> Option<u8> {
    levels.get(levels.len() / 2).copied()
}

/// `(slot, action)` pairs for `slots`, in slot ID order, all bound to `action`.
fn pairs(slots: impl IntoIterator<Item = TouchSlot>, action: u8) -> Vec<u8> {
    let mut ids: Vec<u8> = slots.into_iter().map(wire::touch_slot_id).collect();
    ids.sort_unstable();
    ids.into_iter().flat_map(|id| [id, action]).collect()
}

/// RoseLink compares the firmware as the decimal digits of the three bytes;
/// the simulator reports the lowest number that satisfies every threshold of
/// the model (and at least 100, so it is three digits).
fn firmware(model: &ModelSpec) -> Vec<u8> {
    let number = model.thresholds.iter().map(|t| t.min_firmware).fold(100, u32::max);
    [number / 100, number / 10 % 10, number % 10].map(|digit| digit as u8).to_vec()
}

/// The records a Capability starts with: mid-range levels, every switch off
/// (touch and ear detection on), the first option of each list, a full
/// battery pair in the case.
fn initial(m: &ModelSpec, capability: Capability) -> Vec<(u8, Vec<u8>)> {
    use Capability as C;
    let one = |tag: u8, value: Option<u8>| -> Vec<(u8, Vec<u8>)> {
        value.map(|byte| (tag, vec![byte])).into_iter().collect()
    };
    let action = m.touch_actions.first().map_or(0, |o| o.value);
    match capability {
        C::Battery => {
            let value = if m.single_battery() { [0xff, 0xff, 0x50] } else { [0xe4, 0x32, 0x50] };
            vec![(field::BATTERY, value.to_vec())]
        }
        C::Firmware => vec![(field::FIRMWARE, firmware(m))],
        C::NoiseMode => {
            let mode = m.noise_modes.iter().find(|&&n| n == NoiseMode::Normal);
            one(
                field::NOISE_MODE,
                mode.or(m.noise_modes.first()).map(|&n| wire::noise_mode_wire(n)),
            )
        }
        C::AncLevel => one(field::ANC_LEVEL, middle(m.anc_levels)),
        C::TransparencyLevel => one(field::TRANSPARENCY_LEVEL, middle(m.transparency_levels)),
        C::AncCycle => {
            let flags = wire::ANC_CYCLE_ORDER.map(|mode| u8::from(m.noise_modes.contains(&mode)));
            vec![(field::ANC_CYCLE, flags.to_vec())]
        }
        C::EqPreset => initial_eq(m).map(|value| (field::EQ, value)).into_iter().collect(),
        C::BassBoost if m.has(C::EqPreset) => Vec::new(),
        C::BassBoost => vec![(field::EQ, vec![wire::EQ_BASS_BOOST, 0])],
        C::CustomEq => vec![(field::CUSTOM_EQ, vec![0; 10])],
        C::GameMode => one(field::GAME_MODE, Some(0)),
        C::Multipoint => one(field::MULTIPOINT, Some(0)),
        C::AudioMode => one(field::AUDIO_MODE, m.audio_modes.first().map(|o| o.value)),
        C::TouchEnabled => one(field::TOUCH_ENABLED, Some(0)),
        C::TouchActions => {
            vec![(field::TOUCH_ACTIONS, pairs(m.touch_slots.iter().copied(), action))]
        }
        C::EarDetection => one(field::EAR_DETECTION, Some(0)),
        C::PromptVolume => one(field::PROMPT_VOLUME, middle(m.prompt_volume_levels)),
        C::PromptLanguage => {
            one(field::PROMPT_LANGUAGE, Some(wire::prompt_language_wire(PromptLanguage::English)))
        }
        C::GainLevel => one(field::GAIN_LEVEL, Some(1)),
        C::HearingProtection => one(field::HEARING_PROTECTION, Some(0)),
        C::SpatialAudio => [
            one(field::SPATIAL_AUDIO, Some(0)),
            one(field::SPATIAL_MODE, Some(wire::spatial_mode_wire(SpatialMode::Off))),
            one(field::SPATIAL_CONTENT, Some(wire::spatial_content_wire(SpatialContent::Music))),
        ]
        .concat(),
        C::EarAdaptive => one(field::EAR_ADAPTIVE, Some(0)),
        C::TapControl => {
            let slots = [Side::Left, Side::Right].into_iter().flat_map(|side| {
                [Gesture::Double, Gesture::Triple].map(|gesture| TouchSlot { side, gesture })
            });
            vec![(field::TAP_ENABLED, vec![1]), (field::TAP_ACTIONS, pairs(slots, action))]
        }
        C::IndependentMic => vec![(field::INDEPENDENT_MIC, vec![0, 0])],
        C::FindDevice | C::HideSearch | C::TimeSync => Vec::new(),
    }
}

/// The first listed preset that is not the custom curve; bass boost starts at
/// its first level.
fn initial_eq(m: &ModelSpec) -> Option<Vec<u8>> {
    let preset = m.eq_presets.iter().map(|o| o.value).find(|&v| v != wire::EQ_CUSTOM)?;
    if preset == wire::EQ_BASS_BOOST {
        return Some(vec![wire::EQ_BASS_BOOST, 0]);
    }
    wire::eq_preset_wire(preset).map(|byte| vec![byte])
}
