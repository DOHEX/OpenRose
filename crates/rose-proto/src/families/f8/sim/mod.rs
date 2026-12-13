//! Simulated F8 headphone: the device side of [`super::wire`].
//!
//! No F8 headset has been captured, so every reply shape here is a guess
//! built from the receive layouts RoseLink 3.8.7's `F8Receiver` slices (see
//! [`super::decode`]): a query is answered with the notification of the same
//! type, a setter that applies is answered with the notification of the
//! setting it changed (the key-binding record for a touch action), and
//! `findDevice` is not answered. Nothing is sent for a Capability the model
//! does not offer, since RoseLink's configuration for that model never asks
//! for it.

use super::encode::{audio_wire, eq_wire, level_wire, noise_wire};
use super::wire::{self, TxFrame, cmd, tag};
use crate::sim::{Behavior, Behaviors};
use crate::{BatterySlot, F8Handler, Gesture, ModelSpec, NoiseMode, TouchSlot};

#[cfg(test)]
mod tests;

const FIRMWARE: u16 = 300;
const BATTERY_LEFT: u8 = 0x5A;
const BATTERY_RIGHT_CHARGING: u8 = 0xD2;
const BATTERY_CASE: u8 = 0x32;
const NO_CASE: u8 = 0xFF;
const LANGUAGE_ENGLISH: u8 = 0x01;

/// One validated setter.
enum Change {
    Eq(u8),
    GameMode(bool),
    EarDetection(bool),
    TouchEnabled(bool),
    Language(u8),
    Audio(u8),
    Noise(u8),
    AncLevel(u8),
    TransparencyLevel(u8),
    PromptVolume(u8),
    Key(TouchSlot, u8),
}

pub(crate) struct Device {
    model: &'static ModelSpec,
    handler: F8Handler,
    eq: u8,
    game_mode: bool,
    ear_detection: bool,
    touch_enabled: bool,
    language: u8,
    audio: u8,
    noise: u8,
    anc: u8,
    transparency: u8,
    prompt_volume: u8,
    keys: Vec<(TouchSlot, u8)>,
}

fn flag(byte: u8) -> Option<bool> {
    match byte {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn middle_level(levels: &[u8]) -> Option<u8> {
    levels.get(levels.len() / 2).copied()
}

fn initial_action(gesture: Gesture) -> u8 {
    match gesture {
        Gesture::Single => 7,
        Gesture::Double => 4,
        Gesture::Triple => 3,
        Gesture::Long => 2,
    }
}

impl Device {
    pub(crate) fn new(model: &'static ModelSpec, handler: F8Handler) -> Self {
        let noise_mode = model
            .noise_modes
            .iter()
            .copied()
            .find(|&mode| mode == NoiseMode::Normal)
            .or(model.noise_modes.first().copied());
        let level = |levels: &[u8]| {
            middle_level(levels).and_then(|ui| level_wire(ui).ok()).unwrap_or_default()
        };
        Self {
            model,
            handler,
            eq: model.eq_presets.first().and_then(|o| eq_wire(o.value)).unwrap_or_default(),
            game_mode: false,
            ear_detection: true,
            touch_enabled: true,
            language: LANGUAGE_ENGLISH,
            audio: model.audio_modes.first().and_then(|o| audio_wire(o.value)).unwrap_or_default(),
            noise: noise_mode.and_then(|mode| noise_wire(handler, mode)).unwrap_or_default(),
            anc: level(model.anc_levels),
            transparency: level(model.transparency_levels),
            prompt_volume: middle_level(model.prompt_volume_levels).unwrap_or_default(),
            keys: handler
                .keys_layout()
                .1
                .iter()
                .map(|&(side, gesture, _)| (TouchSlot { side, gesture }, initial_action(gesture)))
                .collect(),
        }
    }

    pub(crate) fn write(&mut self, frame: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        self.answer(frame, behaviors).unwrap_or_default()
    }

    fn answer(&mut self, frame: &[u8], behaviors: &Behaviors) -> Option<Vec<Vec<u8>>> {
        let request = wire::parse_tx(frame)?;
        let kind = if request.command == cmd::QUERY {
            Self::queried(frame, &request)?
        } else {
            self.set(&request, behaviors)?
        };
        Some(self.report(kind, behaviors))
    }

    /// The type a query frame asks for, if the frame is exactly the one the
    /// host codec builds for it.
    fn queried(frame: &[u8], request: &TxFrame) -> Option<u8> {
        let &[kind] = request.data else { return None };
        (frame == wire::query_frame(kind)).then_some(kind)
    }

    fn behavior(&self, kind: u8, behaviors: &Behaviors) -> Option<Behavior> {
        let offered: Vec<Behavior> = wire::reported_capabilities(kind)
            .filter(|&capability| self.model.has(capability))
            .map(|capability| behaviors.of(capability))
            .collect();
        if offered.is_empty() {
            None
        } else if offered.contains(&Behavior::Silent) {
            Some(Behavior::Silent)
        } else if offered.contains(&Behavior::Ignored) {
            Some(Behavior::Ignored)
        } else {
            Some(Behavior::Normal)
        }
    }

    fn report(&self, kind: u8, behaviors: &Behaviors) -> Vec<Vec<u8>> {
        match self.behavior(kind, behaviors) {
            Some(Behavior::Normal | Behavior::Ignored) => {
                self.notification(kind).into_iter().collect()
            }
            Some(Behavior::Silent) | None => Vec::new(),
        }
    }

    /// Applies a setter the model accepts; returns the type of the
    /// notification that reports it.
    fn set(&mut self, request: &TxFrame, behaviors: &Behaviors) -> Option<u8> {
        if request.hdr != wire::HDR {
            return None;
        }
        let kind = wire::query_tag(wire::setter_capability(request.command)?)?;
        let behavior = self.behavior(kind, behaviors)?;
        let change = self.parse(request)?;
        if behavior != Behavior::Ignored {
            self.apply(change);
        }
        Some(kind)
    }

    fn parse(&self, request: &TxFrame) -> Option<Change> {
        let model = self.model;
        let wire_level = |levels: &[u8], wire: u8| {
            levels.iter().any(|&ui| level_wire(ui).ok() == Some(wire)).then_some(wire)
        };
        match (request.command, request.data) {
            (cmd::EQ, &[0x00, eq]) => (0..=2u8)
                .any(|app| {
                    eq_wire(app) == Some(eq) && model.eq_presets.iter().any(|o| o.value == app)
                })
                .then_some(Change::Eq(eq)),
            (cmd::GAME_MODE, &[on]) => flag(on).map(Change::GameMode),
            (cmd::EAR_DETECTION, &[on]) => flag(on).map(Change::EarDetection),
            (cmd::TOUCH_SWITCH, &[on]) => flag(on).map(Change::TouchEnabled),
            (cmd::EAR_LANGUAGE, &[language @ (0 | 1)]) => Some(Change::Language(language)),
            (cmd::AUDIO_MODE, &[audio]) => [0, 1, 7]
                .into_iter()
                .any(|app| {
                    audio_wire(app) == Some(audio)
                        && model.audio_modes.iter().any(|o| o.value == app)
                })
                .then_some(Change::Audio(audio)),
            (cmd::NOISE_MODE, &[noise]) => model
                .noise_modes
                .iter()
                .any(|&mode| noise_wire(self.handler, mode) == Some(noise))
                .then_some(Change::Noise(noise)),
            (cmd::ANC_LEVEL, &[level]) => wire_level(model.anc_levels, level).map(Change::AncLevel),
            (cmd::TRANSPARENCY_LEVEL, &[level]) => {
                wire_level(model.transparency_levels, level).map(Change::TransparencyLevel)
            }
            (cmd::PROMPT_VOLUME, &[volume]) => {
                model.prompt_volume_levels.contains(&volume).then_some(Change::PromptVolume(volume))
            }
            (cmd::TOUCH_ACTION, &[code, 0x01, action]) => {
                let slot = wire::touch_slot(code)?;
                let known = model.touch_slots.contains(&slot)
                    && self.keys.iter().any(|&(s, _)| s == slot)
                    && model.touch_actions.iter().any(|o| o.value == action);
                known.then_some(Change::Key(slot, action))
            }
            _ => None,
        }
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Eq(eq) => self.eq = eq,
            Change::GameMode(on) => self.game_mode = on,
            Change::EarDetection(on) => self.ear_detection = on,
            Change::TouchEnabled(on) => self.touch_enabled = on,
            Change::Language(language) => self.language = language,
            Change::Audio(audio) => self.audio = audio,
            Change::Noise(noise) => self.noise = noise,
            Change::AncLevel(level) => self.anc = level,
            Change::TransparencyLevel(level) => self.transparency = level,
            Change::PromptVolume(volume) => self.prompt_volume = volume,
            Change::Key(slot, action) => {
                if let Some(entry) = self.keys.iter_mut().find(|(s, _)| *s == slot) {
                    entry.1 = action;
                }
            }
        }
    }

    fn notification(&self, kind: u8) -> Option<Vec<u8>> {
        let payload = match kind {
            tag::BATTERY => vec![BATTERY_LEFT, BATTERY_RIGHT_CHARGING, self.case_battery()],
            tag::FIRMWARE => [&[0, 0][..], &FIRMWARE.to_be_bytes()].concat(),
            tag::EQ => vec![0x00, self.eq],
            tag::KEYS => self.key_record(),
            tag::GAME_MODE => vec![u8::from(self.game_mode)],
            tag::EAR_DETECTION => vec![u8::from(self.ear_detection)],
            tag::EAR_LANGUAGE => vec![self.language],
            tag::AUDIO_MODE => vec![self.audio],
            tag::NOISE_MODE => vec![self.noise],
            tag::ANC_LEVEL => vec![self.anc],
            tag::TRANSPARENCY_LEVEL => vec![self.transparency],
            tag::PROMPT_VOLUME => vec![self.prompt_volume],
            tag::TOUCH_SWITCH => vec![u8::from(self.touch_enabled)],
            _ => return None,
        };
        Some(wire::rx_frame(kind, &[&[0x00][..], &payload].concat()))
    }

    fn case_battery(&self) -> u8 {
        if self.model.battery_slots.contains(&BatterySlot::Case) { BATTERY_CASE } else { NO_CASE }
    }

    /// The key-binding record from byte 7 on. Each action sits at its
    /// [`F8Handler::keys_layout`] position; the 8-entry layout also carries
    /// the `SS 01` that precedes the action in the transmit template.
    fn key_record(&self) -> Vec<u8> {
        let (len, layout) = self.handler.keys_layout();
        let mut record = vec![0u8; len - 7];
        let numbered = self.handler != F8Handler::Agate;
        for &(side, gesture, at) in layout {
            let slot = TouchSlot { side, gesture };
            if let Some(&(_, action)) = self.keys.iter().find(|&&(s, _)| s == slot) {
                record[at - 7] = action;
            }
            if numbered {
                record[at - 9] = wire::touch_slot_code(slot);
                record[at - 8] = 0x01;
            }
        }
        record
    }
}
