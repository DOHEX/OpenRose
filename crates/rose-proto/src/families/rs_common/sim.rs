//! The device side of RS Common: a simulated headphone that answers the
//! frames the host codec writes, reading the frame format and key table of
//! [`wire`].
//!
//! Evidence, from the SportFeel (firmware `0 1 2`, issues #17/#18, see
//! `docs/hardware-log.md`):
//!
//! * Notifications are `DD SS LL KEY VALUE.. AA` with `SS` rising by one per
//!   frame.
//! * A query is answered by one `01 FE` frame, which the host codec keeps as
//!   [`Event::Unknown`](crate::Event::Unknown), then by one report per queried
//!   id the model has. Battery `0C 50 64 00` is 80 % / 100 % / no case, firmware
//!   `0D 00 01 02`, prompt volume `2E 01`.
//! * Game mode, multipoint and spatial audio read and write normally (`0E 01`,
//!   `0E 00`, `33 01`, `33 00`).
//! * `0E 02` is answered with `0E 00`, the value the device already had: a
//!   setter whose value the device cannot take is answered with the report of
//!   the unchanged value.
//! * `5C 02`, a key the device does not have, is not answered.
//!
//! Guessed, for lack of a capture:
//!
//! * A setter the device accepts is answered with the report of its key, like
//!   the `0E 02` case; the `01 FE` frame is sent for queries only, and `SS`
//!   starts at 0 with the `01 FE` frame first.
//! * Battery of the other models: left 80 %, right 100 %, case 90 % when the
//!   model has a case slot, with the left earbud in the case then so the case
//!   level is current; a single-battery model reports 80 % in the case byte.
//!   Firmware is `0 1 2` for every model.
//! * The key record has 16 payload bytes: a slot byte and the action in front
//!   of each position of [`wire::KEY_ACTIONS`], zero elsewhere. Long-press slots
//!   have no position in the report: the setter is accepted and not readable.
//! * The audio byte is the codec (`0..=3`) or multipoint on (`4`); the prompt
//!   language (`2F 00/01`) and find device (`2F 01..04`) share a key, have no
//!   report and are not answered.
//! * The first value of each list of the model, `Normal` for noise modes, is
//!   the initial value; touch and ear detection start on, game mode and
//!   spatial audio off, gain level 1.
//!
//! A key can carry several Capabilities of the model (multipoint and audio
//! mode share the audio byte; a query batches keys). The [`Behavior`] of the
//! key is [`Behavior::Silent`] if any Capability the model offers on it is
//! silent, else [`Behavior::Ignored`] if any is ignored, else normal.

use std::collections::BTreeMap;

use super::wire::{self, key};
use crate::sim::{Behavior, Behaviors};
use crate::{BatterySlot, Capability, ModelSpec, NoiseMode, TouchSlot};

/// The frame a SportFeel sends before the reports of a query (issue #17).
const QUERY_ACK: u8 = 0xFE;
const FIRMWARE: [u8; 3] = [0, 1, 2];
const BATTERY_LEFT: u8 = 0x50;
const BATTERY_RIGHT: u8 = 0x64;
const BATTERY_CASE: u8 = 0x5A;
const IN_CASE: u8 = 0x80;
const GAIN_LEVEL: u8 = 1;

/// What a setter asks of a key the model has.
enum Setter {
    /// The device takes the value; the key's payload becomes this.
    Accepted(Vec<u8>),
    /// The device cannot take the value and keeps the old one.
    Rejected,
}

pub(crate) struct Device {
    model: &'static ModelSpec,
    seq: u8,
    records: BTreeMap<u8, Vec<u8>>,
}

impl Device {
    pub(crate) fn new(model: &'static ModelSpec) -> Self {
        let records = model
            .capabilities
            .iter()
            .filter_map(|&capability| initial_record(model, capability))
            .collect();
        Self { model, seq: 0, records }
    }

    /// One complete frame the host wrote; the notifications the headphone
    /// sends back, in order. Anything but a whole host frame is ignored.
    pub(crate) fn write(&mut self, frame: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let Some((_, body)) = wire::parse_host_frame(frame) else {
            return Vec::new();
        };
        match body.split_first() {
            Some((&wire::QUERY, ids)) => self.query(ids, behaviors),
            Some((&key, args)) => self.set(key, args, behaviors),
            None => Vec::new(),
        }
    }

    fn query(&mut self, ids: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let mut out = vec![self.notify(&[QUERY_ACK])];
        out.extend(ids.iter().filter_map(|&id| self.report(id, behaviors)));
        out
    }

    fn set(&mut self, key: u8, args: &[u8], behaviors: &Behaviors) -> Vec<Vec<u8>> {
        let Some(setter) = self.setter(key, args) else {
            return Vec::new();
        };
        if let Setter::Accepted(payload) = setter
            && self.behavior(key, behaviors) != Behavior::Ignored
        {
            self.records.insert(key, payload);
        }
        self.report(key, behaviors).into_iter().collect()
    }

    fn report(&mut self, key: u8, behaviors: &Behaviors) -> Option<Vec<u8>> {
        if self.behavior(key, behaviors) == Behavior::Silent {
            return None;
        }
        let mut body = vec![key];
        body.extend_from_slice(self.records.get(&key)?);
        Some(self.notify(&body))
    }

    fn behavior(&self, key: u8, behaviors: &Behaviors) -> Behavior {
        let owned: Vec<Behavior> = self.owners(key).map(|c| behaviors.of(c)).collect();
        [Behavior::Silent, Behavior::Ignored]
            .into_iter()
            .find(|behavior| owned.contains(behavior))
            .unwrap_or(Behavior::Normal)
    }

    fn notify(&mut self, body: &[u8]) -> Vec<u8> {
        let frame = wire::device_frame(self.seq, body);
        self.seq = self.seq.wrapping_add(1);
        frame
    }

    /// The model's Capabilities that read through `key`.
    fn owners(&self, key: u8) -> impl Iterator<Item = Capability> + use<'_> {
        let has_record = self.records.contains_key(&key);
        self.model
            .capabilities
            .iter()
            .copied()
            .filter(move |&capability| has_record && wire::report_key(capability) == Some(key))
    }

    /// What the setter `key args..` asks; `None` when the device has no such
    /// key or the setter is not shaped like one.
    fn setter(&self, key: u8, args: &[u8]) -> Option<Setter> {
        self.owners(key).next()?;
        if key == key::KEYS {
            return self.touch_setter(args);
        }
        let &[value] = args else {
            return None;
        };
        let model = self.model;
        let accepted = match key {
            key::NOISE_MODE => {
                wire::noise_mode(value).is_some_and(|mode| model.noise_modes.contains(&mode))
            }
            key::ANC_LEVEL => model.anc_levels.contains(&value),
            key::TRANS_LEVEL => model.transparency_levels.contains(&value),
            key::PROMPT_VOLUME => model.prompt_volume_levels.contains(&value),
            key::EQ => wire::eq_app(value)
                .is_some_and(|app| model.eq_presets.iter().any(|o| o.value == app)),
            key::GAME | key::TOUCH | key::EAR_DETECTION | key::SPATIAL_AUDIO => value <= 1,
            key::GAIN_LEVEL => value <= 2,
            key::AUDIO => self.accepts_audio(value),
            _ => return None,
        };
        Some(if accepted { Setter::Accepted(vec![value]) } else { Setter::Rejected })
    }

    fn touch_setter(&self, args: &[u8]) -> Option<Setter> {
        let &[slot_key, action] = args else {
            return None;
        };
        let model = self.model;
        let slot = wire::touch_slot(slot_key).filter(|slot| model.touch_slots.contains(slot));
        let known_action = model.touch_actions.iter().any(|o| o.value == action);
        let Some(slot) = slot.filter(|_| known_action) else {
            return Some(Setter::Rejected);
        };
        let mut payload = self.records[&key::KEYS].clone();
        if let Some(index) = key_action_index(slot) {
            payload[index] = action;
        }
        Some(Setter::Accepted(payload))
    }

    fn accepts_audio(&self, value: u8) -> bool {
        let offered = self.model.audio_modes.iter().any(|o| o.value == wire::audio_app(value));
        match value {
            0 | wire::AUDIO_MULTIPOINT_WIRE => self.model.has(Capability::Multipoint) || offered,
            1..=3 => offered,
            _ => false,
        }
    }
}

fn key_action_index(slot: TouchSlot) -> Option<usize> {
    wire::KEY_ACTIONS
        .iter()
        .find(|&&(side, gesture, _)| side == slot.side && gesture == slot.gesture)
        .map(|&(_, _, index)| index)
}

/// The key and payload the model reports `capability` with at the start;
/// `None` when the family does not report it or the model offers no value.
fn initial_record(model: &ModelSpec, capability: Capability) -> Option<(u8, Vec<u8>)> {
    let key = wire::report_key(capability)?;
    let payload = match capability {
        Capability::Battery => battery(model),
        Capability::Firmware => FIRMWARE.to_vec(),
        Capability::NoiseMode => vec![wire::noise_wire(initial_noise_mode(model)?)?],
        Capability::AncLevel => vec![*model.anc_levels.first()?],
        Capability::TransparencyLevel => vec![*model.transparency_levels.first()?],
        Capability::PromptVolume => vec![*model.prompt_volume_levels.first()?],
        Capability::EqPreset => vec![wire::eq_wire(model.eq_presets.first()?.value)?],
        Capability::GameMode | Capability::SpatialAudio => vec![wire::switch_wire(key, false)],
        Capability::TouchEnabled | Capability::EarDetection => vec![wire::switch_wire(key, true)],
        Capability::Multipoint | Capability::AudioMode => {
            let first = model.audio_modes.first().and_then(|o| wire::audio_wire(o.value));
            vec![first.unwrap_or(0)]
        }
        Capability::GainLevel => vec![GAIN_LEVEL],
        Capability::TouchActions => touch_actions(model),
        _ => return None,
    };
    Some((key, payload))
}

fn initial_noise_mode(model: &ModelSpec) -> Option<NoiseMode> {
    if model.noise_modes.contains(&NoiseMode::Normal) {
        return Some(NoiseMode::Normal);
    }
    model.noise_modes.first().copied()
}

fn battery(model: &ModelSpec) -> Vec<u8> {
    if model.single_battery() {
        return vec![0, 0, BATTERY_LEFT];
    }
    if model.battery_slots.contains(&BatterySlot::Case) {
        return vec![BATTERY_LEFT | IN_CASE, BATTERY_RIGHT, BATTERY_CASE];
    }
    vec![BATTERY_LEFT, BATTERY_RIGHT, 0]
}

/// Every slot of the model starts on the first action of its list; the
/// positions the model has no slot for read as action 0.
fn touch_actions(model: &ModelSpec) -> Vec<u8> {
    let first = model.touch_actions.first().map_or(0, |o| o.value);
    let mut payload = vec![0; wire::KEYS_ALL_LEN];
    for &(side, gesture, index) in &wire::KEY_ACTIONS {
        let slot = TouchSlot { side, gesture };
        payload[index - 1] = wire::touch_slot_key(slot);
        payload[index] = if model.touch_slots.contains(&slot) { first } else { 0 };
    }
    payload
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adv::unhex;
    use crate::models::{MODELS, SPORTFREE};
    use crate::sim::SimHeadphone;
    use crate::{Codec, Command, Event, Family, Gesture, codec_for};

    const READABLE: [Capability; 15] = [
        Capability::Battery,
        Capability::Firmware,
        Capability::NoiseMode,
        Capability::AncLevel,
        Capability::TransparencyLevel,
        Capability::EqPreset,
        Capability::GameMode,
        Capability::Multipoint,
        Capability::AudioMode,
        Capability::TouchEnabled,
        Capability::TouchActions,
        Capability::EarDetection,
        Capability::PromptVolume,
        Capability::SpatialAudio,
        Capability::GainLevel,
    ];

    fn models() -> impl Iterator<Item = &'static ModelSpec> {
        MODELS.iter().filter(|model| matches!(model.family, Family::RsCommon))
    }

    fn bytes(hex: &str) -> Vec<u8> {
        unhex(hex).expect("hex")
    }

    fn is_ack(event: &Event) -> bool {
        matches!(event, Event::Unknown { key, .. } if key == &[QUERY_ACK])
    }

    struct Rig {
        sim: SimHeadphone,
        codec: Box<dyn Codec>,
    }

    impl Rig {
        fn new(model: &'static ModelSpec) -> Self {
            Self { sim: SimHeadphone::new(model), codec: codec_for(model) }
        }

        fn raw(&mut self, frames: &[Vec<u8>]) -> Vec<Event> {
            let mut events = Vec::new();
            for frame in frames {
                for notification in self.sim.write(frame) {
                    events.extend(self.codec.feed(&notification));
                }
            }
            events
        }

        fn send(&mut self, frames: &[Vec<u8>]) -> Vec<Event> {
            let mut events = self.raw(frames);
            events.retain(|event| !is_ack(event));
            events
        }

        fn command(&mut self, command: &Command) -> Vec<Event> {
            let frames = self.codec.encode(command).expect("encodes");
            self.send(&frames)
        }

        fn query(&mut self, capability: Capability) -> Vec<Event> {
            let frames = self.codec.query(&[capability]).expect("queryable");
            self.send(&frames)
        }

        fn init_frames(&mut self) -> Vec<Vec<u8>> {
            self.codec.init_sequence().into_iter().map(|step| step.frame).collect()
        }

        fn snapshot(&mut self) -> Vec<Event> {
            let frames = self.init_frames();
            self.send(&frames)
        }
    }

    fn reported_capability(event: &Event) -> Option<Capability> {
        Some(match event {
            Event::Battery { .. } => Capability::Battery,
            Event::Firmware { .. } => Capability::Firmware,
            Event::NoiseMode(_) => Capability::NoiseMode,
            Event::AncLevel(_) => Capability::AncLevel,
            Event::TransparencyLevel(_) => Capability::TransparencyLevel,
            Event::EqPreset(_) => Capability::EqPreset,
            Event::GameMode(_) => Capability::GameMode,
            Event::Multipoint(_) => Capability::Multipoint,
            Event::AudioMode(_) => Capability::AudioMode,
            Event::TouchEnabled(_) => Capability::TouchEnabled,
            Event::TouchActions(_) => Capability::TouchActions,
            Event::EarDetection(_) => Capability::EarDetection,
            Event::PromptVolume(_) => Capability::PromptVolume,
            Event::SpatialAudio(_) => Capability::SpatialAudio,
            Event::GainLevel(_) => Capability::GainLevel,
            _ => return None,
        })
    }

    fn written_capability(command: &Command) -> Capability {
        match command {
            Command::SetNoiseMode(_) => Capability::NoiseMode,
            Command::SetAncLevel(_) => Capability::AncLevel,
            Command::SetTransparencyLevel(_) => Capability::TransparencyLevel,
            Command::SetEqPreset(_) => Capability::EqPreset,
            Command::SetGameMode(_) => Capability::GameMode,
            Command::SetMultipoint(_) => Capability::Multipoint,
            Command::SetAudioMode(_) => Capability::AudioMode,
            Command::SetTouchEnabled(_) => Capability::TouchEnabled,
            Command::SetTouchAction { .. } => Capability::TouchActions,
            Command::SetEarDetection(_) => Capability::EarDetection,
            Command::SetPromptVolume(_) => Capability::PromptVolume,
            Command::SetSpatialAudio(_) => Capability::SpatialAudio,
            Command::SetGainLevel(_) => Capability::GainLevel,
            other => panic!("not a setter of the simulated capabilities: {other:?}"),
        }
    }

    fn confirms(event: &Event, command: &Command) -> bool {
        match (command, event) {
            (Command::SetNoiseMode(a), Event::NoiseMode(b)) => a == b,
            (Command::SetAncLevel(a), Event::AncLevel(b))
            | (Command::SetTransparencyLevel(a), Event::TransparencyLevel(b))
            | (Command::SetEqPreset(a), Event::EqPreset(b))
            | (Command::SetAudioMode(a), Event::AudioMode(b))
            | (Command::SetPromptVolume(a), Event::PromptVolume(b))
            | (Command::SetGainLevel(a), Event::GainLevel(b)) => a == b,
            (Command::SetGameMode(a), Event::GameMode(b))
            | (Command::SetMultipoint(a), Event::Multipoint(b))
            | (Command::SetTouchEnabled(a), Event::TouchEnabled(b))
            | (Command::SetEarDetection(a), Event::EarDetection(b))
            | (Command::SetSpatialAudio(a), Event::SpatialAudio(b)) => a == b,
            (Command::SetTouchAction { slot, action }, Event::TouchActions(actions)) => {
                actions.contains(&(*slot, *action))
            }
            _ => false,
        }
    }

    fn is_long_press(command: &Command) -> bool {
        matches!(command, Command::SetTouchAction { slot, .. } if slot.gesture == Gesture::Long)
    }

    fn confirmed(events: &[Event], command: &Command) -> bool {
        is_long_press(command) || events.iter().any(|event| confirms(event, command))
    }

    fn commands(model: &ModelSpec) -> Vec<Command> {
        let mut commands = Vec::new();
        let switches = [true, false];
        if model.has(Capability::NoiseMode) {
            commands.extend(model.noise_modes.iter().map(|&mode| Command::SetNoiseMode(mode)));
        }
        if model.has(Capability::AncLevel) {
            commands.extend(model.anc_levels.iter().map(|&level| Command::SetAncLevel(level)));
        }
        if model.has(Capability::TransparencyLevel) {
            commands.extend(
                model.transparency_levels.iter().map(|&level| Command::SetTransparencyLevel(level)),
            );
        }
        if model.has(Capability::EqPreset) {
            commands.extend(model.eq_presets.iter().map(|o| Command::SetEqPreset(o.value)));
        }
        if model.has(Capability::AudioMode) {
            commands.extend(model.audio_modes.iter().map(|o| Command::SetAudioMode(o.value)));
        }
        if model.has(Capability::Multipoint) {
            commands.extend(switches.map(Command::SetMultipoint));
        }
        if model.has(Capability::GameMode) {
            commands.extend(switches.map(Command::SetGameMode));
        }
        if model.has(Capability::TouchEnabled) {
            commands.extend(switches.map(Command::SetTouchEnabled));
        }
        if model.has(Capability::TouchActions) {
            for &slot in model.touch_slots {
                commands.extend(
                    model
                        .touch_actions
                        .iter()
                        .map(|o| Command::SetTouchAction { slot, action: o.value }),
                );
            }
        }
        if model.has(Capability::EarDetection) {
            commands.extend(switches.map(Command::SetEarDetection));
        }
        if model.has(Capability::PromptVolume) {
            commands.extend(
                model.prompt_volume_levels.iter().map(|&level| Command::SetPromptVolume(level)),
            );
        }
        if model.has(Capability::SpatialAudio) {
            commands.extend(switches.map(Command::SetSpatialAudio));
        }
        if model.has(Capability::GainLevel) {
            commands.extend((0..=2).map(Command::SetGainLevel));
        }
        commands
    }

    #[test]
    fn handshake_reports_every_readable_capability() {
        for model in models() {
            let mut rig = Rig::new(model);
            let frames = rig.init_frames();
            let events = rig.raw(&frames);
            for event in &events {
                assert!(
                    !matches!(event, Event::Malformed { .. })
                        && (!matches!(event, Event::Unknown { .. }) || is_ack(event)),
                    "{}: {event:?}",
                    model.id
                );
            }
            let reported: Vec<_> = events.iter().filter_map(reported_capability).collect();
            for capability in READABLE.iter().filter(|c| model.has(**c)) {
                assert!(reported.contains(capability), "{}: {capability:?}", model.id);
            }
        }
    }

    #[test]
    fn every_listed_setter_is_reported_and_read_back() {
        for model in models() {
            let mut rig = Rig::new(model);
            for command in commands(model) {
                let reply = rig.command(&command);
                assert!(confirmed(&reply, &command), "{}: {command:?} -> {reply:?}", model.id);
                let queried = rig.query(written_capability(&command));
                assert!(confirmed(&queried, &command), "{}: {command:?} -> {queried:?}", model.id);
            }
        }
    }

    #[test]
    fn silent_setters_apply_but_report_nothing() {
        for model in models() {
            for command in commands(model) {
                let capability = written_capability(&command);
                let mut rig = Rig::new(model);
                rig.sim.set(capability, Behavior::Silent);
                assert_eq!(rig.command(&command), vec![], "{}: {command:?}", model.id);
                assert_eq!(rig.query(capability), vec![], "{}: {command:?}", model.id);
                rig.sim.set(capability, Behavior::Normal);
                let queried = rig.query(capability);
                assert!(confirmed(&queried, &command), "{}: {command:?} -> {queried:?}", model.id);
            }
        }
    }

    #[test]
    fn ignored_setters_report_the_old_value() {
        for model in models() {
            for command in commands(model) {
                let capability = written_capability(&command);
                let mut rig = Rig::new(model);
                let before = rig.query(capability);
                assert!(!before.is_empty(), "{}: {capability:?}", model.id);
                rig.sim.set(capability, Behavior::Ignored);
                assert_eq!(rig.command(&command), before, "{}: {command:?}", model.id);
                rig.sim.set(capability, Behavior::Normal);
                assert_eq!(rig.query(capability), before, "{}: {command:?}", model.id);
            }
        }
    }

    #[test]
    fn the_audio_byte_follows_any_silent_then_any_ignored_capability() {
        let both = [Capability::Multipoint, Capability::AudioMode];
        let mut checked = 0;
        for model in models().filter(|m| both.iter().all(|c| m.has(*c))) {
            for (set, other) in [(both[0], both[1]), (both[1], both[0])] {
                let write = Command::SetMultipoint(true);
                let mut rig = Rig::new(model);
                rig.sim.set(set, Behavior::Silent);
                rig.sim.set(other, Behavior::Ignored);
                assert_eq!(rig.command(&write), vec![], "{}: {set:?}", model.id);
                assert_eq!(rig.query(Capability::AudioMode), vec![], "{}", model.id);
                rig.sim.set(set, Behavior::Normal);
                let before = rig.query(Capability::AudioMode);
                assert!(confirmed(&before, &write), "{}: {set:?}", model.id);
                let off = Command::SetMultipoint(false);
                assert_eq!(rig.command(&off), before, "{}: {set:?}", model.id);
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn broken_frames_and_unknown_keys_change_nothing() {
        let setter_keys = [
            key::KEYS,
            key::TOUCH,
            key::EAR_DETECTION,
            key::NOISE_MODE,
            key::GAME,
            key::EQ,
            key::AUDIO,
            key::ANC_LEVEL,
            key::TRANS_LEVEL,
            key::PROMPT_VOLUME,
            key::SPATIAL_AUDIO,
            key::GAIN_LEVEL,
        ];
        for model in models() {
            let mut rig = Rig::new(model);
            let before = rig.snapshot();
            let mut frames = rig.init_frames();
            for command in commands(model) {
                frames.extend(rig.codec.encode(&command).expect("encodes"));
            }
            for frame in &frames {
                let mut broken: Vec<Vec<u8>> =
                    (0..frame.len()).map(|len| frame[..len].to_vec()).collect();
                for index in [0, 2, frame.len() - 1] {
                    let mut flipped = frame.clone();
                    flipped[index] ^= 0x01;
                    broken.push(flipped);
                }
                broken.push([frame.as_slice(), &[0x00]].concat());
                broken.push([&[0x00], frame.as_slice()].concat());
                for bad in broken {
                    assert_eq!(
                        rig.sim.write(&bad),
                        Vec::<Vec<u8>>::new(),
                        "{}: {bad:02X?}",
                        model.id
                    );
                }
            }
            let unknown = [0x5C, 0x7E, key::UNHANDLED_QUERY, key::LANGUAGE, key::LANGUAGE_QUERY];
            let absent = setter_keys
                .into_iter()
                .filter(|&k| !model.capabilities.iter().any(|&c| wire::report_key(c) == Some(k)));
            for k in unknown.into_iter().chain(absent) {
                let frame = wire::host_frame(0, &[k, 0x01, 0x01]);
                assert_eq!(rig.sim.write(&frame), Vec::<Vec<u8>>::new(), "{}: {k:02X}", model.id);
                let frame = wire::host_frame(0, &[k, 0x01]);
                assert_eq!(rig.sim.write(&frame), Vec::<Vec<u8>>::new(), "{}: {k:02X}", model.id);
            }
            assert_eq!(rig.snapshot(), before, "{}", model.id);
        }
    }

    #[test]
    fn values_the_model_cannot_take_report_the_unchanged_value() {
        for model in models() {
            let mut rig = Rig::new(model);
            let before = rig.snapshot();
            for (capability, key) in [
                (Capability::GameMode, key::GAME),
                (Capability::PromptVolume, key::PROMPT_VOLUME),
                (Capability::GainLevel, key::GAIN_LEVEL),
            ] {
                if !model.has(capability) {
                    continue;
                }
                let frame = wire::host_frame(0, &[key, 0x0B]);
                let reply: Vec<Event> =
                    rig.sim.write(&frame).iter().flat_map(|n| rig.codec.feed(n)).collect();
                assert_eq!(reply.len(), 1, "{}: {capability:?}", model.id);
            }
            assert_eq!(rig.snapshot(), before, "{}", model.id);
        }
    }

    fn sportfeel() -> SimHeadphone {
        SimHeadphone::new(&SPORTFREE)
    }

    #[test]
    fn sportfeel_query_matches_the_issue_17_capture() {
        let mut sim = sportfeel();
        assert_eq!(
            sim.write(&bytes("FF 00 03 FA 0C 0D AA")),
            vec![
                bytes("DD 00 01 FE AA"),
                bytes("DD 01 04 0C 50 64 00 AA"),
                bytes("DD 02 04 0D 00 01 02 AA"),
            ]
        );
    }

    #[test]
    fn sportfeel_switches_write_as_in_issue_18() {
        let mut sim = sportfeel();
        assert_eq!(sim.write(&bytes("FF 00 02 0E 01 AA")), vec![bytes("DD 00 02 0E 01 AA")]);
        assert_eq!(sim.write(&bytes("FF 00 02 0E 00 AA")), vec![bytes("DD 01 02 0E 00 AA")]);
        assert_eq!(sim.write(&bytes("FF 00 02 33 01 AA")), vec![bytes("DD 02 02 33 01 AA")]);
        assert_eq!(sim.write(&bytes("FF 00 02 33 00 AA")), vec![bytes("DD 03 02 33 00 AA")]);
        assert_eq!(sim.write(&bytes("FF 00 02 2B 04 AA")), vec![bytes("DD 04 02 2B 04 AA")]);
        assert_eq!(sim.write(&bytes("FF 00 02 2B 00 AA")), vec![bytes("DD 05 02 2B 00 AA")]);
    }

    #[test]
    fn sportfeel_answers_the_misdirected_touch_switch_with_game_mode_off() {
        let mut sim = sportfeel();
        assert_eq!(sim.write(&bytes("FF 00 02 0E 02 AA")), vec![bytes("DD 00 02 0E 00 AA")]);
    }

    #[test]
    fn sportfeel_ignores_the_halved_prompt_volume_key() {
        let mut sim = sportfeel();
        assert_eq!(sim.write(&bytes("FF 00 02 5C 02 AA")), Vec::<Vec<u8>>::new());
        assert_eq!(
            sim.write(&bytes("FF 00 02 FA 2E AA")),
            vec![bytes("DD 00 01 FE AA"), bytes("DD 01 02 2E 01 AA")]
        );
    }
}
