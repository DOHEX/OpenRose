//! A simulated ZT headphone: the device side of the wire format the host codec
//! speaks, for EarFeel-i5, EarFree-i3 and HeadFeel. It reads the frame format
//! and key table of [`super::wire`]; how a value is stored in a record, when
//! an empty acknowledgement goes out and in which order replies arrive live
//! here.
//!
//! Frames with another prefix, a wrong length or checksum, or a value the
//! simulator cannot report back are ignored. Find-device has no query: it is
//! only reported after a find command.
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
//!
//! [`Behavior`]: a record is reported once per frame, so a record shared by
//! several Capabilities (HeadFeel's `06 07` levels, the i3/i5 audio mode and
//! multipoint on `08 01`) is Silent when any Capability the model lists on it
//! is Silent, else Ignored when any is Ignored, else Normal. Silent also drops
//! the i5's empty `06 02`; Ignored keeps it. Find-device has no value: Silent
//! and Ignored both leave the acknowledgement only.

use std::collections::BTreeMap;

use super::wire::{self, Key};
use crate::sim::{Behavior, Behaviors};
use crate::{Capability, ModelSpec, ZtSender};

/// A headphone's control endpoint: takes the frames the host writes, answers
/// with the notifications the real model sends.
pub(crate) struct Device {
    model: &'static ModelSpec,
    sender: ZtSender,
    /// Report payload per key, for the capabilities the model lists only.
    records: BTreeMap<Key, Vec<u8>>,
}

impl Device {
    /// A headphone of `model` with plausible initial state (battery, firmware,
    /// noise mode, every value the model reports).
    pub(crate) fn new(model: &'static ModelSpec, sender: ZtSender) -> Self {
        let records = model
            .capabilities
            .iter()
            .filter_map(|&capability| {
                let key = wire::report_key(sender, capability)?;
                Some((key, initial_value(sender, capability)?.to_vec()))
            })
            .collect();
        Self { model, sender, records }
    }

    /// One complete frame the host wrote; returns the notifications the
    /// headphone sends back, in order (possibly none). Unknown or malformed
    /// frames are ignored (empty), never panic.
    pub(crate) fn write(&mut self, frame: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let Some((key, payload)) = wire::parse_host_frame(frame) else {
            return Vec::new();
        };
        if payload.is_empty() {
            return self.query(key, behaviors);
        }
        if self.sender != ZtSender::Zt231 && key == wire::set_find(self.sender, true) {
            return self.find(key, payload, behaviors);
        }
        let Some((report, record)) = self.set(key, payload) else {
            return Vec::new();
        };
        let behavior = self.behavior_of(report, behaviors);
        let mut out = Vec::with_capacity(3);
        if wire::is_setter(key) {
            out.push(wire::device_frame(key, &[]));
        }
        if report == wire::NOISE_MODE
            && self.sender == ZtSender::Zt229
            && behavior != Behavior::Silent
        {
            out.push(wire::i5_empty_noise_report());
        }
        if behavior != Behavior::Ignored {
            self.records.insert(report, record);
        }
        if behavior != Behavior::Silent {
            out.push(wire::device_frame(report, &self.records[&report]));
        }
        out
    }

    fn query(&self, key: Key, behaviors: &Behaviors) -> Vec<Vec<u8>> {
        if self.behavior_of(key, behaviors) == Behavior::Silent {
            return Vec::new();
        }
        self.records.get(&key).map(|record| wire::device_frame(key, record)).into_iter().collect()
    }

    /// How the record of `key` behaves: Silent if any Capability the model
    /// lists on it is Silent, else Ignored if any is Ignored, else Normal.
    fn behavior_of(&self, key: Key, behaviors: &Behaviors) -> Behavior {
        let sharing: Vec<Behavior> = self
            .model
            .capabilities
            .iter()
            .filter(|&&capability| wire::report_key(self.sender, capability) == Some(key))
            .map(|&capability| behaviors.of(capability))
            .collect();
        [Behavior::Silent, Behavior::Ignored]
            .into_iter()
            .find(|wanted| sharing.contains(wanted))
            .unwrap_or(Behavior::Normal)
    }

    /// The record a setter would write, as its report key and full payload;
    /// `None` when the model does not take it.
    fn set(&self, key: Key, payload: &[u8]) -> Option<(Key, Vec<u8>)> {
        let headfeel = self.sender == ZtSender::Zt231;
        let (report, value) = match (key, payload) {
            (wire::SET_NOISE_MODE, _) => (wire::NOISE_MODE, self.noise_record(payload)?),
            (wire::SET_ANC_LEVEL | wire::SET_TRANSPARENCY_LEVEL, &[level]) if headfeel => {
                let mut record = self.records.get(&wire::ANC_LEVELS)?.clone();
                record[usize::from(key == wire::SET_TRANSPARENCY_LEVEL)] =
                    self.level_index(level)?;
                (wire::ANC_LEVELS, record)
            }
            (wire::SET_ANC_LEVEL, &[level]) => (wire::ANC_LEVELS, vec![self.level_index(level)?]),
            (wire::SET_TRANSPARENCY_LEVEL, &[level]) => {
                (wire::TRANSPARENCY_LEVEL, vec![self.level_index(level)?])
            }
            (wire::SET_ANC_CYCLE, &[0..=1, 0..=1, 0..=1, 0..=1]) => {
                (wire::ANC_CYCLE, payload.to_vec())
            }
            (wire::SET_EQ_PRESET, &[0..=3]) => (wire::EQ_PRESET, payload.to_vec()),
            (wire::SET_CUSTOM_EQ, _) if payload.len() == 10 => (wire::CUSTOM_EQ, payload.to_vec()),
            (wire::SET_GAIN_LEVEL, &[1..=3]) => (wire::GAIN_LEVEL, payload.to_vec()),
            (wire::SET_GAME_MODE, &[0..=1]) => (wire::GAME_MODE, payload.to_vec()),
            (wire::SET_AUDIO_MODE, &[mode]) if mode <= if headfeel { 3 } else { 1 } => {
                (wire::AUDIO_MODE, payload.to_vec())
            }
            (setter, &[on])
                if headfeel && setter == wire::set_multipoint(self.sender) && on <= 1 =>
            {
                (wire::MULTIPOINT, payload.to_vec())
            }
            (wire::SET_TOUCH_ENABLED, &[0..=1]) => (wire::TOUCH_ENABLED, payload.to_vec()),
            (wire::SET_TOUCH_ACTION, &[side @ 0..=1, gesture @ 0..=3, action @ 0..=7]) => {
                let mut record = self.records.get(&wire::TOUCH_ACTIONS)?.clone();
                record[usize::from(side * 4 + gesture)] = action;
                (wire::TOUCH_ACTIONS, record)
            }
            (wire::SET_EAR_DETECTION, &[0..=1]) => (wire::EAR_DETECTION, payload.to_vec()),
            (setter, &[level]) if setter == wire::set_prompt_volume(self.sender) => {
                match (headfeel, level) {
                    (false, 0..=4) => (wire::PROMPT_VOLUME, payload.to_vec()),
                    (true, 1..=5) => (wire::PROMPT_VOLUME_HEADFEEL, payload.to_vec()),
                    _ => return None,
                }
            }
            (wire::SET_HIDE_SEARCH, &[on @ 0..=1]) => (wire::HIDE_SEARCH, vec![1 - on]),
            _ => return None,
        };
        self.records.contains_key(&report).then_some((report, value))
    }

    /// The `0602` payload (ANC, normal, wind, transparency) for a noise-mode
    /// setter, which must select exactly one mode.
    fn noise_record(&self, payload: &[u8]) -> Option<Vec<u8>> {
        if payload.iter().any(|&flag| flag > 1)
            || payload.iter().filter(|&&flag| flag == 1).count() != 1
        {
            return None;
        }
        match (self.sender, payload) {
            (ZtSender::Zt219, &[anc, transparency, normal]) => {
                Some(vec![anc, normal, 0, transparency])
            }
            (ZtSender::Zt229 | ZtSender::Zt231, [_, _, _, _]) => Some(payload.to_vec()),
            _ => None,
        }
    }

    /// Level setters are `00..=02` on i5 and `01..=03` on HeadFeel; reports are
    /// `00..=02` on both.
    fn level_index(&self, level: u8) -> Option<u8> {
        let index = match self.sender {
            ZtSender::Zt231 => level.checked_sub(1)?,
            ZtSender::Zt219 | ZtSender::Zt229 => level,
        };
        (index <= 2).then_some(index)
    }

    fn find(&self, key: Key, payload: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        if !self.model.has(Capability::FindDevice) {
            return Vec::new();
        }
        let status = match *payload {
            [side @ 0..=1, 1] => [side, 1],
            [3, 0] => [2, 0],
            _ => return Vec::new(),
        };
        let mut out = vec![wire::device_frame(key, &[])];
        if behaviors.of(Capability::FindDevice) == Behavior::Normal {
            out.push(wire::device_frame(wire::FIND_STATUS, &status));
        }
        out
    }
}

/// The payload a capability is reported with at power-on. i5 values other than
/// battery and noise mode are the ones read from a real unit. `None` for
/// capabilities without a query.
fn initial_value(sender: ZtSender, capability: Capability) -> Option<&'static [u8]> {
    let headfeel = sender == ZtSender::Zt231;
    Some(match capability {
        Capability::Battery if headfeel => &[80],
        Capability::Battery => &[0, 1, 80, 75, 0, 0, 60],
        Capability::Firmware if headfeel => &[1, 3, 0, 0],
        Capability::Firmware => &[1, 2, 5, 0],
        Capability::NoiseMode => &[1, 0, 0, 0],
        Capability::AncLevel | Capability::TransparencyLevel if headfeel => &[2, 0],
        Capability::AncLevel => &[2],
        Capability::TransparencyLevel => &[0],
        Capability::AncCycle => &[1, 1, 1, 1],
        Capability::EqPreset => &[1],
        Capability::CustomEq => &[0; 10],
        Capability::GameMode => &[1],
        Capability::AudioMode => &[1],
        Capability::Multipoint if headfeel => &[0],
        Capability::Multipoint => &[1],
        Capability::TouchEnabled => &[0],
        Capability::TouchActions => match sender {
            ZtSender::Zt229 => &[6, 5, 2, 4, 6, 5, 3, 7],
            ZtSender::Zt219 => &[6, 5, 2, 6, 6, 5, 3, 6],
            ZtSender::Zt231 => &[5, 3, 2, 6, 6, 7, 4, 6],
        },
        Capability::EarDetection => &[1],
        Capability::PromptVolume if headfeel => &[2],
        Capability::PromptVolume => &[1],
        Capability::GainLevel => &[2],
        Capability::HideSearch => &[1],
        _ => return None,
    })
}
