//! A session snapshot sent to another host (`docs/architecture.md` 7.4) comes
//! back as the same device state, minus report times.

use std::collections::BTreeMap;
use std::time::Instant;

use rose_handoff::SessionView;
use rose_proto::{BatteryCell, Capability, NoiseMode, PromptLanguage, SpatialContent, SpatialMode};
use rose_session::{Battery, DeviceState, Firmware, Phase, Reported, TouchSlotKey, Values};

fn over_the_wire(state: &DeviceState) -> SessionView {
    let json = serde_json::to_string(&SessionView::of(state)).unwrap();
    serde_json::from_str(&json).unwrap()
}

fn every_value(at: Instant) -> Values {
    macro_rules! r {
        ($value:expr) => {
            Some(Reported { value: $value, at })
        };
    }
    let cell = |raw, percent, charging, in_case| {
        Some(Reported {
            value: BatteryCell {
                raw,
                percent,
                charging,
                in_case,
            },
            at,
        })
    };
    let slots = |a, b| {
        BTreeMap::from([
            (TouchSlotKey { side: 0, gesture: 1 }, a),
            (TouchSlotKey { side: 1, gesture: 3 }, b),
        ])
    };
    Values {
        battery: r!(Battery {
            left: cell(0x50, Some(80), Some(true), None),
            right: cell(0xff, None, None, Some(false)),
            case: None,
        }),
        firmware: r!(Firmware {
            raw: vec![1, 2, 5],
            display: "125".into(),
            number: Some(125),
        }),
        noise_mode: r!(NoiseMode::DynamicAnc),
        anc_level: r!(3),
        transparency_level: r!(2),
        anc_cycle: r!(vec![NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Wind]),
        eq_preset: r!(4),
        custom_eq: r!(vec![-6, 0, 3, 12]),
        bass_boost: r!(2),
        game_mode: r!(true),
        multipoint: r!(false),
        audio_mode: r!(1),
        touch_enabled: r!(true),
        touch_actions: r!(slots(5, 7)),
        ear_detection: r!(false),
        prompt_volume: r!(9),
        prompt_language: r!(PromptLanguage::English),
        find_left: r!(true),
        find_right: r!(false),
        gain_level: r!(6),
        hearing_protection: r!(85),
        hide_search: r!(true),
        spatial_audio: r!(true),
        spatial_mode: r!(SpatialMode::HeadTracking),
        spatial_content: r!(SpatialContent::Tv),
        ear_adaptive: r!(false),
        tap_enabled: r!(true),
        tap_actions: r!(slots(2, 0)),
        independent_mic_active: r!(false),
        independent_mic_mode: r!(true),
    }
}

#[test]
fn every_reported_value_survives_the_trip() {
    let at = Instant::now();
    let state = DeviceState {
        model: &rose_registry::by_id("EARFREE_I5")[0],
        phase: Phase::Loaded,
        values: every_value(at),
        pending: vec![Capability::NoiseMode, Capability::TouchActions],
    };

    assert_eq!(over_the_wire(&state).state(at), Some(state));
}

#[test]
fn the_model_branch_survives_the_trip() {
    let model = rose_registry::by_key("OPENFREE", Some("0b0a0a0c")).unwrap();
    let state = DeviceState {
        model,
        phase: Phase::Handshaking,
        values: Values::default(),
        pending: Vec::new(),
    };

    let back = over_the_wire(&state).state(Instant::now()).unwrap();

    assert!(std::ptr::eq(back.model, model));
}

#[test]
fn a_model_this_host_does_not_know_has_no_state() {
    let state = DeviceState {
        model: &rose_registry::by_id("EARFREE_I5")[0],
        phase: Phase::Loaded,
        values: Values::default(),
        pending: Vec::new(),
    };
    let mut json = serde_json::to_value(SessionView::of(&state)).unwrap();
    json["model"]["id"] = "NOT_A_MODEL".into();
    let view: SessionView = serde_json::from_value(json).unwrap();

    assert_eq!(view.state(Instant::now()), None);
}
