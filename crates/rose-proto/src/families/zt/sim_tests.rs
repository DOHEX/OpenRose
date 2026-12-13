use super::wire;
use crate::models::by_id;
use crate::sim::{Behavior, SimHeadphone};
use crate::{
    BatteryCell, Capability, Codec, Command, Event, Family, FindTarget, ModelSpec, NoiseMode,
    TouchSlot, adv, codec_for,
};

const ZT_IDS: [&str; 3] = ["EARFREE_I5", "EARFREE_I3", "HEADFREE"];

fn rig(id: &str) -> (SimHeadphone, Box<dyn Codec>) {
    let model = &by_id(id)[0];
    (SimHeadphone::new(model), codec_for(model))
}

fn exchange(sim: &mut SimHeadphone, codec: &mut dyn Codec, frames: &[Vec<u8>]) -> Vec<Event> {
    let replies: Vec<Vec<u8>> = frames.iter().flat_map(|frame| sim.write(frame)).collect();
    replies.iter().flat_map(|reply| codec.feed(reply)).collect()
}

fn handshake(sim: &mut SimHeadphone, codec: &mut dyn Codec) -> Vec<Event> {
    let frames: Vec<Vec<u8>> = codec.init_sequence().into_iter().map(|step| step.frame).collect();
    exchange(sim, codec, &frames)
}

fn query(sim: &mut SimHeadphone, codec: &mut dyn Codec, capability: Capability) -> Vec<Event> {
    let frames = codec.query(&[capability]).unwrap();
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

fn sender_of(model: &ModelSpec) -> crate::ZtSender {
    let Family::Zt(sender) = model.family else { panic!("{} is not a ZT model", model.id) };
    sender
}

/// The Capabilities the model lists on the record `capability` is reported in.
fn sharing(model: &ModelSpec, capability: Capability) -> Vec<Capability> {
    let sender = sender_of(model);
    let key = wire::report_key(sender, capability);
    model.capabilities.iter().copied().filter(|&c| wire::report_key(sender, c) == key).collect()
}

#[test]
fn the_simulator_is_send() {
    fn send<T: Send>() {}
    send::<super::sim::Device>();
}

#[test]
fn handshake_reports_every_capability_that_has_a_query() {
    for id in ZT_IDS {
        let (mut sim, mut codec) = rig(id);
        let events = handshake(&mut sim, codec.as_mut());
        assert!(
            !events.iter().any(|e| matches!(e, Event::Unknown { .. } | Event::Malformed { .. })),
            "{id}: {events:?}"
        );
        for &capability in codec.model().capabilities {
            let reported = events.iter().any(|e| reports(e, capability));
            let unasked = capability == Capability::FindDevice;
            assert_eq!(reported, !unasked, "{id}: {capability:?}");
        }
        if id == "HEADFREE" {
            assert_eq!(
                query(&mut sim, codec.as_mut(), Capability::AncLevel),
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
        .map(|reply| adv::hex(&reply))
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
    commands
        .extend(model.transparency_levels.iter().rev().map(|&l| Command::SetTransparencyLevel(l)));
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
            model.touch_actions.iter().map(|o| Command::SetTouchAction { slot, action: o.value }),
        );
    }
    commands.extend(model.prompt_volume_levels.iter().map(|&l| Command::SetPromptVolume(l)));
    commands.extend((0..=2).map(Command::SetGainLevel));
    commands.extend(
        [FindTarget::Left, FindTarget::Right, FindTarget::Both, FindTarget::Stop]
            .map(Command::FindDevice),
    );
    commands.retain(|command| model.has(expectation(command, &Event::GameMode(false)).0));
    commands
}

/// The capability a command changes and whether `event` shows its value.
fn expectation(command: &Command, event: &Event) -> (Capability, bool) {
    use Capability as C;
    let action_of =
        |items: &[(TouchSlot, u8)], slot| items.iter().find(|(s, _)| *s == slot).map(|(_, a)| *a);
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
            (C::FindDevice, *event == Event::FindStatus { left: Some(left), right: Some(right) })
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
                let events = query(&mut sim, codec.as_mut(), capability);
                assert!(shown(&events), "{id}: {command:?} queried as {events:?}");
            }
        }
        for &capability in model.capabilities {
            let read_only = matches!(capability, Capability::Battery | Capability::Firmware);
            assert_eq!(covered.contains(&capability), !read_only, "{id}: {capability:?}");
        }
    }
}

#[test]
fn silent_setters_apply_but_report_nothing_until_the_capability_is_normal_again() {
    for id in ZT_IDS {
        for command in commands(&by_id(id)[0]) {
            let capability = expectation(&command, &Event::GameMode(false)).0;
            if capability == Capability::FindDevice {
                continue;
            }
            let (mut sim, mut codec) = rig(id);
            let Ok(frames) = codec.encode(&command) else { continue };
            let silent = sharing(codec.model(), capability);
            sim.set(capability, Behavior::Silent);
            let events = exchange(&mut sim, codec.as_mut(), &frames);
            let hidden =
                |events: &[Event]| !events.iter().any(|e| silent.iter().any(|&c| reports(e, c)));
            assert!(hidden(&events), "{id}: {command:?} reported {events:?}");
            assert!(
                events.iter().any(|e| matches!(e, Event::Acknowledged { .. }))
                    == frames.iter().any(|f| wire::is_setter(wire::key_of(f))),
                "{id}: {command:?} acknowledgements: {events:?}"
            );
            assert!(query(&mut sim, codec.as_mut(), capability).is_empty(), "{id}: {command:?}");
            sim.set(capability, Behavior::Normal);
            let events = query(&mut sim, codec.as_mut(), capability);
            assert!(
                events.iter().any(|e| expectation(&command, e).1),
                "{id}: {command:?} not applied: {events:?}"
            );
        }
    }
}

#[test]
fn ignored_setters_report_and_keep_the_old_value() {
    for id in ZT_IDS {
        for command in commands(&by_id(id)[0]) {
            let capability = expectation(&command, &Event::GameMode(false)).0;
            if capability == Capability::FindDevice {
                continue;
            }
            let (mut sim, mut codec) = rig(id);
            let Ok(frames) = codec.encode(&command) else { continue };
            let ignored = sharing(codec.model(), capability);
            sim.set(capability, Behavior::Ignored);
            let of_ignored = |events: &[Event]| -> Vec<Event> {
                events.iter().filter(|e| ignored.iter().any(|&c| reports(e, c))).cloned().collect()
            };
            let before = of_ignored(&query(&mut sim, codec.as_mut(), capability));
            let events = exchange(&mut sim, codec.as_mut(), &frames);
            assert!(!before.is_empty(), "{id}: {command:?}");
            assert_eq!(of_ignored(&events), before, "{id}: {command:?} answered {events:?}");
            assert_eq!(
                of_ignored(&query(&mut sim, codec.as_mut(), capability)),
                before,
                "{id}: {command:?}"
            );
        }
    }
}

#[test]
fn a_shared_record_follows_any_silent_or_ignored_capability() {
    let (mut sim, mut codec) = rig("EARFREE_I5");
    let audio = codec.encode(&Command::SetAudioMode(0)).unwrap();
    sim.set(Capability::Multipoint, Behavior::Silent);
    let events = exchange(&mut sim, codec.as_mut(), &audio);
    assert!(matches!(&events[..], [Event::Acknowledged { .. }]), "{events:?}");
    assert!(query(&mut sim, codec.as_mut(), Capability::AudioMode).is_empty());
    sim.set(Capability::Multipoint, Behavior::Ignored);
    sim.set(Capability::AudioMode, Behavior::Silent);
    assert!(query(&mut sim, codec.as_mut(), Capability::Multipoint).is_empty());
    sim.set(Capability::AudioMode, Behavior::Normal);
    let events = query(&mut sim, codec.as_mut(), Capability::AudioMode);
    assert_eq!(events, [Event::AudioMode(0), Event::Multipoint(true)]);

    let (mut sim, mut codec) = rig("HEADFREE");
    sim.set(Capability::AncLevel, Behavior::Silent);
    let frames = codec.encode(&Command::SetTransparencyLevel(5)).unwrap();
    let events = exchange(&mut sim, codec.as_mut(), &frames);
    assert!(matches!(&events[..], [Event::Acknowledged { .. }]), "{events:?}");
}

#[test]
fn the_i5_empty_noise_report_goes_with_ignored_but_not_with_silent() {
    let (mut sim, mut codec) = rig("EARFREE_I5");
    let frames = codec.encode(&Command::SetNoiseMode(NoiseMode::Normal)).unwrap();
    sim.set(Capability::NoiseMode, Behavior::Silent);
    let events = exchange(&mut sim, codec.as_mut(), &frames);
    assert!(matches!(&events[..], [Event::Acknowledged { .. }]), "{events:?}");
    sim.set(Capability::NoiseMode, Behavior::Ignored);
    let events = exchange(&mut sim, codec.as_mut(), &frames);
    assert!(
        matches!(
            &events[..],
            [
                Event::Acknowledged { .. },
                Event::Unknown { .. },
                Event::NoiseMode(NoiseMode::Normal)
            ]
        ),
        "{events:?}"
    );
}

#[test]
fn silent_drops_only_its_part_of_a_batch_query() {
    let (mut sim, mut codec) = rig("EARFREE_I5");
    sim.set(Capability::EqPreset, Behavior::Silent);
    let frames = codec.query(&[Capability::EqPreset, Capability::GameMode]).unwrap();
    assert!(matches!(&exchange(&mut sim, codec.as_mut(), &frames)[..], [Event::GameMode(_)]));
}

#[test]
fn find_is_acknowledged_and_reported_unless_it_is_silent() {
    let (mut sim, mut codec) = rig("EARFREE_I5");
    let frames = codec.encode(&Command::FindDevice(FindTarget::Right)).unwrap();
    let events = exchange(&mut sim, codec.as_mut(), &frames);
    assert!(
        matches!(
            &events[..],
            [
                Event::Acknowledged { .. },
                Event::FindStatus { left: Some(false), right: Some(true) }
            ]
        ),
        "{events:?}"
    );
    sim.set(Capability::FindDevice, Behavior::Silent);
    let events = exchange(&mut sim, codec.as_mut(), &frames);
    assert!(matches!(&events[..], [Event::Acknowledged { .. }]), "{events:?}");
}

#[test]
fn broken_frames_are_ignored() {
    for id in ZT_IDS {
        let (mut sim, mut codec) = rig(id);
        let mut valid: Vec<Vec<u8>> = codec.init_sequence().into_iter().map(|s| s.frame).collect();
        for command in commands(codec.model()) {
            valid.extend(codec.encode(&command).unwrap_or_default());
        }
        let before = handshake(&mut sim, codec.as_mut());
        for frame in &valid {
            for end in 0..frame.len() {
                assert!(sim.write(&frame[..end]).is_empty(), "{id}: {:02x?}", &frame[..end]);
            }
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
                        if (group, op, len) == (0x02, 0x82, 10) {
                            continue;
                        }
                        let mut payload = vec![fill; len];
                        if fill == 0x04 {
                            payload[0] = 0;
                            if len == 1 {
                                payload[0] = 9;
                            }
                        }
                        let replies = sim.write(&wire::host_frame((group, op), &payload));
                        assert!(replies.is_empty(), "{id}: {group:02x} {op:02x} {payload:02x?}");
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
    for (key, payload) in [
        (wire::SET_CUSTOM_EQ, &[0u8; 10][..]),
        (wire::SET_GAIN_LEVEL, &[1]),
        ((0x08, 0x82), &[1]),
        (wire::SET_HIDE_SEARCH, &[1]),
    ] {
        assert!(i5.write(&wire::host_frame(key, payload)).is_empty(), "{key:02x?}");
    }
    let (mut i3, _) = rig("EARFREE_I3");
    for frame in [
        wire::host_frame((0x0E, 0x82), &[0, 1]),
        wire::host_frame(wire::SET_EAR_DETECTION, &[0]),
        wire::host_frame((0x0E, 0x83), &[0]),
        wire::host_frame(wire::FIRMWARE, &[]),
    ] {
        assert!(i3.write(&frame).is_empty(), "{frame:02x?}");
    }
}
