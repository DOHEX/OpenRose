//! The simulated F8 headphone through the family's real codec.

use super::super::wire::{self, cmd, command_frame, query_frame, tx_frame};
use crate::models::{AGATE, AGATE_X, CERAMICS, CERAMICS_X, CERAMICS_X_7034, EXPLORER};
use crate::sim::{Behavior, SimHeadphone};
use crate::{
    Capability as C, Codec, Command, Event, Family, FindTarget, Gesture, ModelSpec, NoiseMode,
    PromptLanguage, Side, TouchSlot, codec_for,
};

const MODELS: [&ModelSpec; 6] =
    [&AGATE, &AGATE_X, &CERAMICS, &CERAMICS_X, &CERAMICS_X_7034, &EXPLORER];

struct Rig {
    sim: SimHeadphone,
    codec: Box<dyn Codec>,
}

impl Rig {
    fn new(model: &'static ModelSpec) -> Self {
        Self { sim: SimHeadphone::new(model), codec: codec_for(model) }
    }

    fn notified(&mut self, frames: &[Vec<u8>]) -> Vec<Event> {
        frames
            .iter()
            .flat_map(|frame| self.sim.write(frame))
            .flat_map(|notification| self.codec.feed(&notification))
            .collect()
    }

    fn handshake(&mut self) -> Vec<Event> {
        let frames: Vec<Vec<u8>> =
            self.codec.init_sequence().into_iter().map(|step| step.frame).collect();
        self.notified(&frames)
    }

    fn set(&mut self, command: Command) -> Vec<Event> {
        let frames = self.codec.encode(&command).expect("the model lists the value");
        self.notified(&frames)
    }

    fn query(&mut self, capability: C) -> Vec<Event> {
        let frames = self.codec.query(&[capability]).expect("queryable");
        self.notified(&frames)
    }
}

fn capability_of(event: &Event) -> Option<C> {
    Some(match event {
        Event::Battery { .. } => C::Battery,
        Event::Firmware { .. } => C::Firmware,
        Event::NoiseMode(_) => C::NoiseMode,
        Event::AncLevel(_) => C::AncLevel,
        Event::TransparencyLevel(_) => C::TransparencyLevel,
        Event::EqPreset(_) => C::EqPreset,
        Event::GameMode(_) => C::GameMode,
        Event::Multipoint(_) => C::Multipoint,
        Event::AudioMode(_) => C::AudioMode,
        Event::TouchEnabled(_) => C::TouchEnabled,
        Event::TouchActions(_) => C::TouchActions,
        Event::EarDetection(_) => C::EarDetection,
        Event::PromptVolume(_) => C::PromptVolume,
        Event::PromptLanguage(_) => C::PromptLanguage,
        _ => return None,
    })
}

fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

fn setters(model: &'static ModelSpec) -> Vec<(Command, Event)> {
    let mut all = Vec::new();
    for option in model.eq_presets {
        all.push((Command::SetEqPreset(option.value), Event::EqPreset(option.value)));
    }
    for on in [true, false] {
        if model.has(C::GameMode) {
            all.push((Command::SetGameMode(on), Event::GameMode(on)));
        }
        if model.has(C::EarDetection) {
            all.push((Command::SetEarDetection(on), Event::EarDetection(on)));
        }
        if model.has(C::TouchEnabled) {
            all.push((Command::SetTouchEnabled(on), Event::TouchEnabled(on)));
        }
        if model.has(C::Multipoint) {
            all.push((Command::SetMultipoint(on), Event::Multipoint(on)));
        }
    }
    for &mode in model.noise_modes {
        all.push((Command::SetNoiseMode(mode), Event::NoiseMode(mode)));
    }
    for &level in model.anc_levels {
        all.push((Command::SetAncLevel(level), Event::AncLevel(level)));
    }
    for &level in model.transparency_levels {
        all.push((Command::SetTransparencyLevel(level), Event::TransparencyLevel(level)));
    }
    for &volume in model.prompt_volume_levels {
        all.push((Command::SetPromptVolume(volume), Event::PromptVolume(volume)));
    }
    if model.has(C::PromptLanguage) {
        for language in [PromptLanguage::Chinese, PromptLanguage::English] {
            all.push((Command::SetPromptLanguage(language), Event::PromptLanguage(language)));
        }
    }
    for option in model.audio_modes {
        all.push((Command::SetAudioMode(option.value), Event::AudioMode(option.value)));
    }
    all
}

fn touch_setter(slot: TouchSlot, action: u8) -> Command {
    Command::SetTouchAction { slot, action }
}

#[test]
fn handshake_reports_every_capability_the_init_queries_read() {
    for model in MODELS {
        let Family::F8(handler) = model.family else { panic!("not F8") };
        let events = Rig::new(model).handshake();
        let mut reported: Vec<C> = events
            .iter()
            .map(|e| capability_of(e).unwrap_or_else(|| panic!("{}: {e:?}", model.display_name)))
            .collect();
        reported.sort();
        reported.dedup();
        let mut read: Vec<C> = model
            .capabilities
            .iter()
            .copied()
            .filter(|&c| wire::query_tag(c).is_some_and(|t| handler.init_tags().contains(&t)))
            .collect();
        read.sort();
        assert_eq!(reported, read, "{}", model.display_name);
    }
}

#[test]
fn every_readable_capability_the_model_offers_answers_a_query() {
    for model in MODELS {
        let mut rig = Rig::new(model);
        for &capability in model.capabilities.iter().filter(|&&c| c != C::FindDevice) {
            let events = rig.query(capability);
            assert!(
                events.iter().any(|e| capability_of(e) == Some(capability)),
                "{} {capability:?}: {events:?}",
                model.display_name
            );
        }
    }
}

#[test]
fn initial_key_actions_are_options_of_the_model() {
    for model in MODELS {
        let events = Rig::new(model).handshake();
        let Some(Event::TouchActions(actions)) =
            events.into_iter().find(|e| matches!(e, Event::TouchActions(_)))
        else {
            panic!("{}: no key record", model.display_name);
        };
        let slots: Vec<TouchSlot> = actions.iter().map(|&(s, _)| s).collect();
        for &s in model.touch_slots {
            assert!(slots.contains(&s), "{} {s:?}", model.display_name);
        }
        for (s, action) in actions {
            assert!(model.touch_actions.iter().any(|o| o.value == action), "{s:?} {action}");
        }
    }
}

#[test]
fn every_accepted_setter_is_reported_and_a_later_query_agrees() {
    for model in MODELS {
        let mut rig = Rig::new(model);
        rig.handshake();
        for (command, expected) in setters(model) {
            let capability = capability_of(&expected).expect("a readable event");
            let reported = rig.set(command.clone());
            assert!(
                reported.contains(&expected),
                "{} {command:?}: {reported:?}",
                model.display_name
            );
            let queried = rig.query(capability);
            assert!(queried.contains(&expected), "{} {command:?}: {queried:?}", model.display_name);
        }
        for &s in model.touch_slots {
            for option in model.touch_actions {
                let command = touch_setter(s, option.value);
                let reported = rig.set(command);
                let Some(Event::TouchActions(actions)) = reported.first() else {
                    panic!("{} {s:?}: {reported:?}", model.display_name);
                };
                assert!(actions.contains(&(s, option.value)), "{} {s:?}", model.display_name);
                let queried = rig.query(C::TouchActions);
                assert_eq!(queried, reported, "{} {s:?}", model.display_name);
            }
        }
    }
}

#[test]
fn a_touch_binding_changes_only_its_own_slot() {
    let mut rig = Rig::new(&EXPLORER);
    let before = rig.query(C::TouchActions);
    let after = rig.set(touch_setter(slot(Side::Right, Gesture::Triple), 9));
    let (Some(Event::TouchActions(old)), Some(Event::TouchActions(new))) =
        (before.first(), after.first())
    else {
        panic!("{before:?} {after:?}");
    };
    for (s, action) in new {
        let expected = if *s == slot(Side::Right, Gesture::Triple) {
            9
        } else {
            old.iter().find(|(o, _)| o == s).expect("slot").1
        };
        assert_eq!(*action, expected, "{s:?}");
    }
}

#[test]
fn find_device_is_not_answered() {
    let mut rig = Rig::new(&EXPLORER);
    for target in [FindTarget::Left, FindTarget::Right, FindTarget::Both, FindTarget::Stop] {
        assert_eq!(rig.set(Command::FindDevice(target)), Vec::new());
    }
}

#[test]
fn silent_applies_the_setter_but_reports_nothing() {
    let mut rig = Rig::new(&CERAMICS_X);
    rig.sim.set(C::GameMode, Behavior::Silent);
    assert_eq!(rig.set(Command::SetGameMode(true)), Vec::new());
    assert_eq!(rig.query(C::GameMode), Vec::new());
    let batch = rig.codec.query(&[C::GameMode, C::EqPreset]).expect("queryable");
    assert_eq!(rig.notified(&batch).len(), 1);
    assert!(rig.set(Command::SetEqPreset(1)).contains(&Event::EqPreset(1)));
    rig.sim.set(C::GameMode, Behavior::Normal);
    assert_eq!(rig.query(C::GameMode), vec![Event::GameMode(true)]);
}

#[test]
fn ignored_keeps_the_old_value_where_the_new_one_would_be_reported() {
    let mut rig = Rig::new(&EXPLORER);
    let old = rig.query(C::EqPreset);
    assert_eq!(old, vec![Event::EqPreset(0)]);
    rig.sim.set(C::EqPreset, Behavior::Ignored);
    assert_eq!(rig.set(Command::SetEqPreset(2)), old);
    assert_eq!(rig.query(C::EqPreset), old);
    rig.sim.set(C::EqPreset, Behavior::Normal);
    assert_eq!(rig.query(C::EqPreset), old);
    assert_eq!(rig.set(Command::SetEqPreset(2)), vec![Event::EqPreset(2)]);
}

#[test]
fn the_shared_audio_mode_byte_follows_either_capability() {
    let mut rig = Rig::new(&EXPLORER);
    rig.sim.set(C::Multipoint, Behavior::Silent);
    assert_eq!(rig.set(Command::SetAudioMode(1)), Vec::new());
    assert_eq!(rig.query(C::AudioMode), Vec::new());
    rig.sim.set(C::Multipoint, Behavior::Normal);
    assert!(rig.query(C::AudioMode).contains(&Event::AudioMode(1)));
}

#[test]
fn frames_the_device_cannot_read_change_nothing() {
    for model in MODELS {
        let mut rig = Rig::new(model);
        let mut frames: Vec<Vec<u8>> =
            rig.codec.init_sequence().into_iter().map(|step| step.frame).collect();
        for (command, _) in setters(model) {
            frames.extend(rig.codec.encode(&command).expect("the model lists the value"));
        }
        let before = rig.handshake();
        for frame in frames {
            let mut broken: Vec<Vec<u8>> = (0..frame.len()).map(|n| frame[..n].to_vec()).collect();
            broken.push([frame.clone(), vec![0x00]].concat());
            for at in [0, 2, 3, 4] {
                let mut flipped = frame.clone();
                flipped[at] ^= 0xFF;
                broken.push(flipped);
            }
            for frame in broken {
                assert_eq!(rig.sim.write(&frame), Vec::<Vec<u8>>::new(), "{frame:02x?}");
            }
        }
        assert_eq!(rig.handshake(), before, "{}", model.display_name);
    }
}

#[test]
fn unknown_keys_and_unacceptable_values_change_nothing() {
    for model in MODELS {
        let mut rig = Rig::new(model);
        let before = rig.handshake();
        let rejected = [
            query_frame(0x7F),
            command_frame(0x7F, &[0x01]),
            command_frame(cmd::QUERY, &[]),
            command_frame(cmd::QUERY, &[0x01, 0x02]),
            command_frame(cmd::EQ, &[0x00, 0x09]),
            command_frame(cmd::EQ, &[0x01, 0x00]),
            command_frame(cmd::GAME_MODE, &[0x02]),
            command_frame(cmd::AUDIO_MODE, &[0x05]),
            command_frame(cmd::NOISE_MODE, &[0x09]),
            command_frame(cmd::ANC_LEVEL, &[0x07]),
            command_frame(cmd::PROMPT_VOLUME, &[0x63]),
            command_frame(cmd::EAR_LANGUAGE, &[0x02]),
            command_frame(cmd::TOUCH_ACTION, &[0x09, 0x01, 0x07]),
            command_frame(cmd::TOUCH_ACTION, &[0x01, 0x01, 0x08]),
            command_frame(cmd::TOUCH_ACTION, &[0x01, 0x00, 0x07]),
            tx_frame(0x02, cmd::GAME_MODE, &[0x01]),
        ];
        for frame in rejected {
            assert_eq!(rig.sim.write(&frame), Vec::<Vec<u8>>::new(), "{frame:02x?}");
        }
        assert_eq!(rig.handshake(), before, "{}", model.display_name);
    }
}

#[test]
fn setters_of_capabilities_the_model_lacks_are_ignored() {
    let mut agate = Rig::new(&AGATE_X);
    let before = agate.handshake();
    let lacking = [
        Command::SetNoiseMode(NoiseMode::Anc),
        Command::SetGameMode(true),
        Command::SetEarDetection(true),
        Command::SetPromptVolume(3),
    ];
    for command in lacking {
        let frames = agate.codec.encode(&command).expect("encodes");
        assert_eq!(agate.notified(&frames), Vec::new(), "{command:?}");
    }
    assert_eq!(agate.handshake(), before);
}
