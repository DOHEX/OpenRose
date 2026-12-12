//! Every model in the table must get a working codec from its family.

use rose_proto::models::{MODELS, identify};
use rose_proto::{Capability, EncodeError, Event, codec_for};

#[test]
fn every_model_builds_a_codec_with_a_handshake() {
    for model in MODELS {
        let mut codec = codec_for(model);
        assert_eq!(codec.model().id, model.id);
        let init = codec.init_sequence();
        assert!(!init.is_empty(), "{}: empty init sequence", model.id);
        assert!(init.iter().all(|s| !s.frame.is_empty()), "{}: empty init frame", model.id);
        let t = codec.transport();
        assert_eq!(
            t.spp_uuid.is_some(),
            model.spp_allowed && model.spp_uuid.is_some(),
            "{}",
            model.id
        );
    }
}

#[test]
fn every_offered_queryable_capability_is_queryable_or_explicitly_unencodable() {
    for model in MODELS {
        let mut codec = codec_for(model);
        for &cap in model.capabilities {
            let query = codec.query(&[cap]);
            assert!(
                matches!(query, Ok(_) | Err(EncodeError::NoEncoding(_))),
                "{}: query of {cap:?} gave {query:?}",
                model.id
            );
        }
        assert!(
            model.capabilities.contains(&Capability::Battery),
            "{}: every headphone shows battery",
            model.id
        );
    }
}

/// Every option the table offers for a model must be accepted by its codec
/// (`NoEncoding` is allowed and reported; `InvalidValue`/`NotOffered` mean the
/// table and the codec disagree).
#[test]
fn table_options_are_accepted_by_codecs() {
    use rose_proto::Command;
    let mut mismatches = Vec::new();
    for model in MODELS {
        let mut codec = codec_for(model);
        let mut commands = Vec::new();
        if model.has(Capability::NoiseMode) {
            commands.extend(model.noise_modes.iter().map(|&m| Command::SetNoiseMode(m)));
        }
        if model.has(Capability::EqPreset) {
            commands.extend(model.eq_presets.iter().map(|o| Command::SetEqPreset(o.value)));
        }
        if model.has(Capability::AudioMode) {
            commands.extend(model.audio_modes.iter().map(|o| Command::SetAudioMode(o.value)));
        }
        if model.has(Capability::AncLevel) {
            commands.extend(model.anc_levels.iter().map(|&l| Command::SetAncLevel(l)));
        }
        if model.has(Capability::TransparencyLevel) {
            commands.extend(
                model.transparency_levels.iter().map(|&l| Command::SetTransparencyLevel(l)),
            );
        }
        if model.has(Capability::PromptVolume) {
            commands
                .extend(model.prompt_volume_levels.iter().map(|&l| Command::SetPromptVolume(l)));
        }
        if model.has(Capability::BassBoost) {
            commands.extend(model.bass_boost_levels.iter().map(|&l| Command::SetBassBoost(l)));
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
        for command in commands {
            match codec.encode(&command) {
                Ok(frames) => {
                    assert!(!frames.is_empty(), "{}: {command:?} gave no frames", model.id);
                }
                Err(EncodeError::NoEncoding(_)) => {}
                Err(e) => mismatches.push(format!("{}: {command:?} → {e}", model.id)),
            }
        }
    }
    assert!(mismatches.is_empty(), "table/codec mismatches:\n{}", mismatches.join("\n"));
}

/// The real 2026-10-18 i5 exchange, end to end through the table and the codec:
/// identification from the advertised prefix, the first handshake frame, and
/// the battery report (rose_reverse analysis/i5_live_read_2026-10-18.jsonl L3).
#[test]
fn i5_live_battery_round_trip() {
    let model = identify("525300010001").expect("i5 prefix identifies");
    assert_eq!(model.id, "EARFREE_I5");
    let mut codec = codec_for(model);
    let first = &codec.init_sequence()[0].frame;
    assert_eq!(first, &[0x08, 0xEE, 0x00, 0x00, 0x00, 0x01, 0x01, 0x0A, 0x00, 0x02]);

    let rx = [
        0x09, 0xff, 0x00, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0x00, 0x01, 0x64, 0x62, 0x00, 0x00,
        0xff, 0xe2,
    ];
    let events = codec.feed(&rx);
    let battery = events
        .iter()
        .find_map(|e| match e {
            Event::Battery { left, right, case } => Some((*left, *right, *case)),
            _ => None,
        })
        .expect("battery event");
    assert_eq!(battery.0.and_then(|c| c.percent), Some(100));
    assert_eq!(battery.1.and_then(|c| c.percent), Some(98));
    assert_eq!(battery.2.and_then(|c| c.percent), None);
}
