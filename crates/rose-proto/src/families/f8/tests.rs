//! Tests for the F8 codec.
//!
//! Transmit vectors are copied from `rose_reverse/docs/families/f8.md`
//! ("固定命令" / "参数化命令") and the per-model documents. No F8 headset was
//! ever captured, so the receive frames below are built from the documented
//! layout (byte1 27/28, byte5 type, values from byte7) and the byte indices
//! RoseLink's `F8Receiver` slices; they are not hardware samples.

use super::*;
use crate::{
    BatteryCell, Capability as C, Command, EarType, EncodeError, Event, Family, FindTarget,
    Gesture, LocalTime, ModelSpec, NoiseMode, OptionValue, PromptLanguage, Side, SpatialContent,
    SpatialMode, TouchSlot,
};

const fn opt(name: &'static str, value: u8) -> OptionValue {
    OptionValue { name, value }
}

const BASE: ModelSpec = ModelSpec {
    id: "",
    display_name: "",
    internal_name: "",
    family: Family::F8,
    ear_type: EarType::Tws,
    prefixes: &[],
    spp_allowed: false,
    spp_uuid: None,
    battery_slots: &[],
    single_battery: false,
    capabilities: &[],
    noise_modes: &[],
    anc_levels: &[],
    transparency_levels: &[],
    prompt_volume_levels: &[],
    eq_presets: &[],
    audio_modes: &[],
    touch_slots: &[],
    bass_boost_levels: &[],
    branch: None,
    touch_actions: &[],
    thresholds: &[],
    init_query_ids: &[],
    seen_in: &["3.8.0"],
    audio_multipoint_coupled: false,
};

const SPP: &str = "0cf12d31-fac3-4553-bd80-d6832e7b3931";

/// 0, 2, 3, 4, 5, 6, 7, 9 (AGATE, CERAMICS, CERAMICS-X, 7034, EXPLORER).
const ACTIONS_8: &[OptionValue] = &[
    opt("touch-none", 0),
    opt("touch-assistant", 2),
    opt("touch-pre-music", 3),
    opt("touch-next-music", 4),
    opt("touch-up-volume", 5),
    opt("touch-down-volume", 6),
    opt("touch-play-pause", 7),
    opt("touch-anc-control", 9),
];
/// AGATE X has no `09`.
const ACTIONS_7: &[OptionValue] = &[
    opt("touch-none", 0),
    opt("touch-assistant", 2),
    opt("touch-pre-music", 3),
    opt("touch-next-music", 4),
    opt("touch-up-volume", 5),
    opt("touch-down-volume", 6),
    opt("touch-play-pause", 7),
];
const EQ_AGATE: &[OptionValue] = &[opt("Rock", 0), opt("HIFI", 1)];
const EQ_AGATE_X: &[OptionValue] = &[opt("Rock", 0), opt("POP", 1)];
const EQ_3: &[OptionValue] = &[opt("POP", 0), opt("HIFI", 1), opt("ROCK", 2)];
const AUDIO: &[OptionValue] = &[opt("AAC/SBC", 0), opt("LDAC", 1), opt("Multipoint", 7)];
const fn ts(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}
/// AGATE / AGATE X / CERAMICS: single, double, long on both sides (no triple).
const SLOTS_OTL: &[TouchSlot] = &[
    ts(Side::Left, Gesture::Single),
    ts(Side::Right, Gesture::Single),
    ts(Side::Left, Gesture::Double),
    ts(Side::Right, Gesture::Double),
    ts(Side::Left, Gesture::Long),
    ts(Side::Right, Gesture::Long),
];
/// CERAMICS-X / 7034 / EXPLORER: all eight slots.
const SLOTS_4: &[TouchSlot] = &[
    ts(Side::Left, Gesture::Single),
    ts(Side::Right, Gesture::Single),
    ts(Side::Left, Gesture::Double),
    ts(Side::Right, Gesture::Double),
    ts(Side::Left, Gesture::Triple),
    ts(Side::Right, Gesture::Triple),
    ts(Side::Left, Gesture::Long),
    ts(Side::Right, Gesture::Long),
];

static AGATE: ModelSpec = ModelSpec {
    id: "AGATE",
    capabilities: &[C::Battery, C::Firmware, C::EqPreset, C::GameMode, C::TouchActions],
    eq_presets: EQ_AGATE,
    touch_slots: SLOTS_OTL,
    touch_actions: ACTIONS_8,
    ..BASE
};
static AGATE_X: ModelSpec = ModelSpec {
    id: "AGATE_X",
    capabilities: &[C::Battery, C::Firmware, C::EqPreset, C::TouchActions],
    eq_presets: EQ_AGATE_X,
    touch_slots: SLOTS_OTL,
    touch_actions: ACTIONS_7,
    ..BASE
};
static CERAMICS: ModelSpec = ModelSpec {
    id: "CERAMICS",
    capabilities: &[C::Battery, C::Firmware, C::EqPreset, C::GameMode, C::TouchActions],
    eq_presets: EQ_3,
    touch_slots: SLOTS_OTL,
    touch_actions: ACTIONS_8,
    ..BASE
};
static CERAMICS_X: ModelSpec = ModelSpec {
    id: "CERAMICS_X",
    capabilities: &[
        C::Battery,
        C::Firmware,
        C::NoiseMode,
        C::EqPreset,
        C::GameMode,
        C::Multipoint,
        C::AudioMode,
        C::TouchActions,
        C::TouchEnabled,
        C::PromptLanguage,
    ],
    noise_modes: &[NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency],
    eq_presets: EQ_3,
    audio_modes: AUDIO,
    touch_slots: SLOTS_4,
    touch_actions: ACTIONS_8,
    audio_multipoint_coupled: true,
    ..BASE
};
static CERAMICS_X_7034: ModelSpec =
    ModelSpec { id: "CERAMICS_X_7034", spp_allowed: true, spp_uuid: Some(SPP), ..CERAMICS_X };
static EXPLORER: ModelSpec = ModelSpec {
    id: "EXPLORER",
    spp_allowed: true,
    spp_uuid: Some(SPP),
    capabilities: &[
        C::Battery,
        C::Firmware,
        C::NoiseMode,
        C::AncLevel,
        C::TransparencyLevel,
        C::EqPreset,
        C::GameMode,
        C::Multipoint,
        C::AudioMode,
        C::TouchActions,
        C::TouchEnabled,
        C::PromptLanguage,
        C::EarDetection,
        C::PromptVolume,
        C::FindDevice,
    ],
    noise_modes: &[NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency],
    anc_levels: &[1, 3, 5],
    transparency_levels: &[1, 3, 5],
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    eq_presets: EQ_3,
    audio_modes: AUDIO,
    touch_slots: SLOTS_4,
    touch_actions: ACTIONS_8,
    audio_multipoint_coupled: true,
    ..BASE
};
/// An EXPLORER spec that (wrongly) offers capabilities F8 has no wire format for.
static EXPLORER_EXTRAS: ModelSpec = ModelSpec {
    capabilities: &[
        C::AncCycle,
        C::CustomEq,
        C::BassBoost,
        C::GainLevel,
        C::HearingProtection,
        C::HideSearch,
        C::SpatialAudio,
        C::EarAdaptive,
        C::TapControl,
        C::IndependentMic,
        C::TimeSync,
        C::FindDevice,
    ],
    ..EXPLORER
};

fn enc(model: &'static ModelSpec, command: Command) -> Vec<u8> {
    let mut frames = codec(model).encode(&command).unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert_eq!(frames.len(), 1, "{command:?}");
    frames.remove(0)
}

fn enc_err(model: &'static ModelSpec, command: Command) -> EncodeError {
    codec(model).encode(&command).expect_err("expected an encode error")
}

/// An F8 notification: `00 27 01 00 LEN tag 00 <payload from byte 7>`.
/// Byte 6 is not described by the docs; `00` is a placeholder.
fn rx(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x00, 0x27, 0x01, 0x00, (2 + payload.len()) as u8, tag, 0x00];
    f.extend_from_slice(payload);
    f
}

fn feed(model: &'static ModelSpec, raw: &[u8]) -> Vec<Event> {
    codec(model).feed(raw)
}

fn feed_one(model: &'static ModelSpec, raw: &[u8]) -> Event {
    let mut events = feed(model, raw);
    assert_eq!(events.len(), 1, "{raw:02x?}");
    events.remove(0)
}

fn unknown(raw: &[u8]) -> Event {
    Event::Unknown { key: vec![raw[5]], raw: raw.to_vec() }
}

fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

#[test]
fn transport_is_the_family_default_and_spp_follows_the_model() {
    for model in [&AGATE, &AGATE_X, &CERAMICS, &CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        let t = codec(model).transport();
        assert_eq!(t.service, "0000fdb3-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.write, "0000ff16-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.notify, "0000ff17-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.write_gap_ms, 100);
    }
    for model in [&AGATE, &AGATE_X, &CERAMICS, &CERAMICS_X] {
        assert_eq!(codec(model).transport().spp_uuid, None, "{}", model.id);
    }
    for model in [&CERAMICS_X_7034, &EXPLORER] {
        assert_eq!(codec(model).transport().spp_uuid, Some(SPP), "{}", model.id);
    }
}

#[test]
fn spp_uuid_is_hidden_when_the_model_does_not_allow_spp() {
    static ODD: ModelSpec = ModelSpec { spp_allowed: false, spp_uuid: Some(SPP), ..CERAMICS_X };
    assert_eq!(codec(&ODD).transport().spp_uuid, None);
}

/// docs/models/agate-protocol.md and ceramics-protocol.md, "初始化".
const CERAMICS_INIT: [[u8; 6]; 11] = [
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x01],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x0C],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x04],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x08],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x0B],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x02],
    [0x02, 0x27, 0x01, 0x00, 0x01, 0x05],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x09],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x13],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x11],
    [0x00, 0x27, 0x01, 0x00, 0x01, 0x16],
];

#[test]
fn init_sequence_of_agate_ceramics_is_the_eleven_query_target() {
    for model in [&AGATE, &AGATE_X, &CERAMICS] {
        let steps = codec(model).init_sequence();
        let frames: Vec<&[u8]> = steps.iter().map(|s| s.frame.as_slice()).collect();
        let expected: Vec<&[u8]> = CERAMICS_INIT.iter().map(|f| f.as_slice()).collect();
        assert_eq!(frames, expected, "{}", model.id);
        assert!(steps.iter().all(|s| s.delay_ms == 0));
    }
}

#[test]
fn init_sequence_of_explorer_group_adds_get_ear_language() {
    let mut expected: Vec<Vec<u8>> = CERAMICS_INIT.iter().map(|f| f.to_vec()).collect();
    expected.push(vec![0x00, 0x27, 0x01, 0x00, 0x01, 0x0A]);
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        let frames: Vec<Vec<u8>> =
            codec(model).init_sequence().into_iter().map(|s| s.frame).collect();
        assert_eq!(frames, expected, "{}", model.id);
    }
}

#[test]
fn every_fixed_query_vector() {
    let table: [(C, [u8; 6]); 13] = [
        (C::Battery, [0x00, 0x27, 0x01, 0x00, 0x01, 0x01]),
        (C::Firmware, [0x00, 0x27, 0x01, 0x00, 0x01, 0x02]),
        (C::EqPreset, [0x00, 0x27, 0x01, 0x00, 0x01, 0x04]),
        (C::TouchActions, [0x02, 0x27, 0x01, 0x00, 0x01, 0x05]),
        (C::GameMode, [0x00, 0x27, 0x01, 0x00, 0x01, 0x08]),
        (C::EarDetection, [0x00, 0x27, 0x01, 0x00, 0x01, 0x09]),
        (C::PromptLanguage, [0x00, 0x27, 0x01, 0x00, 0x01, 0x0A]),
        (C::AudioMode, [0x00, 0x27, 0x01, 0x00, 0x01, 0x0B]),
        (C::NoiseMode, [0x00, 0x27, 0x01, 0x00, 0x01, 0x0C]),
        (C::AncLevel, [0x00, 0x27, 0x01, 0x00, 0x01, 0x11]),
        (C::TransparencyLevel, [0x00, 0x27, 0x01, 0x00, 0x01, 0x12]),
        (C::PromptVolume, [0x00, 0x27, 0x01, 0x00, 0x01, 0x13]),
        (C::TouchEnabled, [0x00, 0x27, 0x01, 0x00, 0x01, 0x16]),
    ];
    for (capability, bytes) in table {
        let frames = codec(&EXPLORER).query(&[capability]).unwrap();
        assert_eq!(frames, vec![bytes.to_vec()], "{capability:?}");
    }
    assert_eq!(
        codec(&EXPLORER).query(&[C::Multipoint]).unwrap(),
        vec![vec![0x00, 0x27, 0x01, 0x00, 0x01, 0x0B]]
    );
}

#[test]
fn every_fixed_set_vector() {
    let table: Vec<(Command, Vec<u8>)> = vec![
        (Command::SetNoiseMode(NoiseMode::Anc), vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x01]),
        (Command::SetNoiseMode(NoiseMode::Transparency), vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x02]),
        (Command::SetNoiseMode(NoiseMode::Normal), vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x03]),
        (Command::SetNoiseMode(NoiseMode::Wind), vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x00]),
        (Command::SetGameMode(false), vec![0x00, 0x25, 0x01, 0x00, 0x01, 0x00]),
        (Command::SetGameMode(true), vec![0x00, 0x25, 0x01, 0x00, 0x01, 0x01]),
        (Command::SetTouchEnabled(false), vec![0x00, 0x33, 0x01, 0x00, 0x01, 0x00]),
        (Command::SetTouchEnabled(true), vec![0x00, 0x33, 0x01, 0x00, 0x01, 0x01]),
        (Command::SetAudioMode(0), vec![0x00, 0x2B, 0x01, 0x00, 0x01, 0x02]),
        (Command::SetAudioMode(1), vec![0x00, 0x2B, 0x01, 0x00, 0x01, 0x01]),
        (Command::SetAudioMode(7), vec![0x00, 0x2B, 0x01, 0x00, 0x01, 0x00]),
        (Command::SetMultipoint(true), vec![0x00, 0x2B, 0x01, 0x00, 0x01, 0x00]),
        (Command::SetMultipoint(false), vec![0x00, 0x2B, 0x01, 0x00, 0x01, 0x02]),
        (Command::SetEqPreset(0), vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x01]),
        (Command::SetEqPreset(1), vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x00]),
        (Command::SetEqPreset(2), vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x02]),
        (
            Command::SetPromptLanguage(PromptLanguage::English),
            vec![0x00, 0x29, 0x01, 0x00, 0x01, 0x01],
        ),
        (
            Command::SetPromptLanguage(PromptLanguage::Chinese),
            vec![0x00, 0x29, 0x01, 0x00, 0x01, 0x00],
        ),
    ];
    for (command, bytes) in table {
        assert_eq!(enc(&CERAMICS_X, command.clone()), bytes, "{command:?}");
        assert_eq!(enc(&CERAMICS_X_7034, command.clone()), bytes, "7034 {command:?}");
    }
}

#[test]
fn explorer_vectors() {
    assert_eq!(
        enc(&EXPLORER, Command::SetNoiseMode(NoiseMode::Normal)),
        vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x00]
    );
    assert_eq!(
        enc(&EXPLORER, Command::SetNoiseMode(NoiseMode::Anc)),
        vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x01]
    );
    assert_eq!(
        enc(&EXPLORER, Command::SetNoiseMode(NoiseMode::Transparency)),
        vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x02]
    );
    assert_eq!(
        enc(&EXPLORER, Command::SetEarDetection(false)),
        vec![0x00, 0x26, 0x01, 0x00, 0x01, 0x00]
    );
    assert_eq!(
        enc(&EXPLORER, Command::SetEarDetection(true)),
        vec![0x00, 0x26, 0x01, 0x00, 0x01, 0x01]
    );
    for (target, wire) in [
        (FindTarget::Stop, 0x00),
        (FindTarget::Left, 0x01),
        (FindTarget::Right, 0x02),
        (FindTarget::Both, 0x03),
    ] {
        assert_eq!(
            enc(&EXPLORER, Command::FindDevice(target)),
            vec![0x00, 0x2A, 0x01, 0x00, 0x01, wire],
            "{target:?}"
        );
    }
    assert_eq!(
        enc(&CERAMICS_X, Command::SetNoiseMode(NoiseMode::Normal)),
        vec![0x00, 0x2C, 0x01, 0x00, 0x01, 0x03]
    );
}

#[test]
fn anc_and_transparency_levels_map_ui_1_3_5_to_wire_2_1_0() {
    for (ui, wire) in [(1u8, 0x02u8), (3, 0x01), (5, 0x00)] {
        assert_eq!(
            enc(&EXPLORER, Command::SetAncLevel(ui)),
            vec![0x00, 0x30, 0x01, 0x00, 0x01, wire],
            "anc {ui}"
        );
        assert_eq!(
            enc(&EXPLORER, Command::SetTransparencyLevel(ui)),
            vec![0x00, 0x31, 0x01, 0x00, 0x01, wire],
            "trans {ui}"
        );
    }
}

#[test]
fn levels_outside_the_model_list_are_invalid() {
    for bad in [0u8, 2, 4, 6, 10] {
        assert_eq!(
            enc_err(&EXPLORER, Command::SetAncLevel(bad)),
            EncodeError::InvalidValue("level")
        );
        assert_eq!(
            enc_err(&EXPLORER, Command::SetTransparencyLevel(bad)),
            EncodeError::InvalidValue("level")
        );
    }
}

#[test]
fn level_values_the_ui_list_allows_but_1_3_5_pass_through_like_the_sender() {
    static WIDE: ModelSpec = ModelSpec { anc_levels: &[2, 4, 10], ..EXPLORER };
    assert_eq!(enc(&WIDE, Command::SetAncLevel(4)), vec![0x00, 0x30, 0x01, 0x00, 0x01, 0x04]);
    assert_eq!(enc_err(&WIDE, Command::SetAncLevel(10)), EncodeError::InvalidValue("level"));
}

#[test]
fn prompt_volume_is_one_decimal_digit() {
    for level in 1u8..=5 {
        assert_eq!(
            enc(&EXPLORER, Command::SetPromptVolume(level)),
            vec![0x00, 0x32, 0x01, 0x00, 0x01, level]
        );
    }
    for bad in [0u8, 6, 10, 255] {
        assert_eq!(
            enc_err(&EXPLORER, Command::SetPromptVolume(bad)),
            EncodeError::InvalidValue("prompt volume")
        );
    }
}

#[test]
fn touch_binding_template_for_every_slot() {
    let slots = [
        (Side::Left, Gesture::Single, 0x01),
        (Side::Right, Gesture::Single, 0x02),
        (Side::Left, Gesture::Double, 0x03),
        (Side::Right, Gesture::Double, 0x04),
        (Side::Left, Gesture::Triple, 0x05),
        (Side::Right, Gesture::Triple, 0x06),
        (Side::Left, Gesture::Long, 0x07),
        (Side::Right, Gesture::Long, 0x08),
    ];
    for (side, gesture, ss) in slots {
        for action in [0u8, 2, 3, 4, 5, 6, 7, 9] {
            let got = enc(&EXPLORER, Command::SetTouchAction { slot: slot(side, gesture), action });
            assert_eq!(got, vec![0x00, 0x22, 0x01, 0x00, 0x03, ss, 0x01, action]);
        }
    }
}

#[test]
fn touch_binding_respects_the_model_gesture_and_action_lists() {
    for model in [&AGATE, &AGATE_X, &CERAMICS] {
        assert_eq!(
            enc_err(
                model,
                Command::SetTouchAction { slot: slot(Side::Left, Gesture::Triple), action: 2 }
            ),
            EncodeError::InvalidValue("touch slot"),
            "{}",
            model.id
        );
    }
    assert_eq!(
        enc_err(
            &AGATE_X,
            Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 9 }
        ),
        EncodeError::InvalidValue("touch action")
    );
    for bad in [1u8, 8, 10, 255] {
        assert_eq!(
            enc_err(
                &AGATE,
                Command::SetTouchAction { slot: slot(Side::Right, Gesture::Long), action: bad }
            ),
            EncodeError::InvalidValue("touch action")
        );
    }
    assert_eq!(
        enc(&AGATE, Command::SetTouchAction { slot: slot(Side::Right, Gesture::Long), action: 9 }),
        vec![0x00, 0x22, 0x01, 0x00, 0x03, 0x08, 0x01, 0x09]
    );
}

#[test]
fn eq_dispatch_follows_the_app_value_not_the_label() {
    assert_eq!(
        enc(&AGATE, Command::SetEqPreset(0)),
        vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x01]
    );
    assert_eq!(
        enc(&AGATE, Command::SetEqPreset(1)),
        vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x00]
    );
    assert_eq!(
        enc(&AGATE_X, Command::SetEqPreset(0)),
        vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x01]
    );
    assert_eq!(
        enc(&AGATE_X, Command::SetEqPreset(1)),
        vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x00]
    );
    assert_eq!(
        enc(&CERAMICS, Command::SetEqPreset(2)),
        vec![0x00, 0x20, 0x01, 0x00, 0x02, 0x00, 0x02]
    );
    for model in [&AGATE, &AGATE_X] {
        assert_eq!(enc_err(model, Command::SetEqPreset(2)), EncodeError::InvalidValue("EQ preset"));
    }
    for bad in [3u8, 5, 6, 0xA0] {
        assert_eq!(
            enc_err(&CERAMICS, Command::SetEqPreset(bad)),
            EncodeError::InvalidValue("EQ preset")
        );
    }
}

#[test]
fn capabilities_the_model_lacks_are_not_offered() {
    assert_eq!(
        enc_err(&AGATE, Command::SetNoiseMode(NoiseMode::Anc)),
        EncodeError::NotOffered(C::NoiseMode)
    );
    assert_eq!(
        enc_err(&AGATE, Command::SetTouchEnabled(true)),
        EncodeError::NotOffered(C::TouchEnabled)
    );
    assert_eq!(enc_err(&AGATE_X, Command::SetGameMode(true)), EncodeError::NotOffered(C::GameMode));
    assert_eq!(enc_err(&CERAMICS_X, Command::SetAncLevel(1)), EncodeError::NotOffered(C::AncLevel));
    assert_eq!(
        enc_err(&CERAMICS_X, Command::SetTransparencyLevel(1)),
        EncodeError::NotOffered(C::TransparencyLevel)
    );
    assert_eq!(
        enc_err(&CERAMICS_X, Command::FindDevice(FindTarget::Left)),
        EncodeError::NotOffered(C::FindDevice)
    );
    assert_eq!(
        enc_err(&CERAMICS, Command::SetMultipoint(true)),
        EncodeError::NotOffered(C::Multipoint)
    );
    assert_eq!(enc_err(&CERAMICS, Command::SetAudioMode(0)), EncodeError::NotOffered(C::AudioMode));
}

#[test]
fn noise_modes_outside_the_model_list_are_invalid() {
    assert_eq!(
        enc_err(&EXPLORER, Command::SetNoiseMode(NoiseMode::Wind)),
        EncodeError::InvalidValue("noise mode")
    );
    assert_eq!(
        enc_err(&CERAMICS_X, Command::SetNoiseMode(NoiseMode::AutoAnc)),
        EncodeError::InvalidValue("noise mode")
    );
    assert_eq!(
        enc_err(&CERAMICS_X, Command::SetAudioMode(2)),
        EncodeError::InvalidValue("audio mode")
    );
}

#[test]
fn commands_f8_cannot_express_are_refused() {
    assert_eq!(
        enc_err(&EXPLORER, Command::SetAncCycle(vec![NoiseMode::Anc])),
        EncodeError::NotOffered(C::AncCycle)
    );
    let slot0 = slot(Side::Left, Gesture::Single);
    let cases: [(Command, &str); 15] = [
        (Command::SetAncCycle(vec![NoiseMode::Anc]), "ANC cycle"),
        (Command::SetCustomEq(vec![0; 10]), "custom EQ"),
        (Command::SetBassBoost(1), "bass boost"),
        (Command::SetGainLevel(1), "gain level"),
        (Command::SetHearingProtection(1), "hearing protection"),
        (Command::SetHideSearch(true), "hide search"),
        (Command::SetSpatialAudio(true), "spatial audio"),
        (Command::SetSpatialMode(SpatialMode::Fixed), "spatial mode"),
        (Command::SetSpatialContent(SpatialContent::Music), "spatial content"),
        (Command::SetEarAdaptive(true), "ear adaptive"),
        (Command::SetTapEnabled(true), "tap control"),
        (Command::SetTapAction { slot: slot0, action: 1 }, "tap action"),
        (Command::SetIndependentMicActive(true), "independent mic"),
        (Command::SetIndependentMicMode(true), "independent mic mode"),
        (
            Command::SyncTime(LocalTime {
                year: 2026,
                month: 11,
                day: 30,
                hour: 1,
                minute: 2,
                second: 3,
            }),
            "time sync",
        ),
    ];
    for (command, what) in cases {
        assert_eq!(enc_err(&EXPLORER_EXTRAS, command), EncodeError::NoEncoding(what));
    }
}

#[test]
fn query_is_atomic_deduplicated_and_gated() {
    assert_eq!(
        codec(&CERAMICS_X).query(&[C::Battery, C::Multipoint, C::AudioMode, C::Battery]).unwrap(),
        vec![vec![0x00, 0x27, 0x01, 0x00, 0x01, 0x01], vec![0x00, 0x27, 0x01, 0x00, 0x01, 0x0B]]
    );
    assert_eq!(
        codec(&AGATE).query(&[C::Battery, C::AncLevel]),
        Err(EncodeError::NotOffered(C::AncLevel))
    );
    assert_eq!(
        codec(&EXPLORER).query(&[C::FindDevice]),
        Err(EncodeError::NoEncoding("find device has no status query"))
    );
    assert_eq!(
        codec(&EXPLORER_EXTRAS).query(&[C::AncCycle]),
        Err(EncodeError::NoEncoding("capability has no F8 query"))
    );
    assert_eq!(codec(&EXPLORER).query(&[]).unwrap(), Vec::<Vec<u8>>::new());
}

#[test]
#[should_panic(expected = "not a known F8 model")]
fn unknown_model_id_is_refused() {
    static FOREIGN: ModelSpec = ModelSpec { id: "EARFREE_I5", ..BASE };
    let _ = codec(&FOREIGN);
}

#[test]
fn byte1_28_is_accepted_like_27() {
    let mut frame = rx(tag::GAME_MODE, &[0x01]);
    frame[1] = 0x28;
    assert_eq!(feed_one(&CERAMICS, &frame), Event::GameMode(true));
}

#[test]
fn bytes_0_and_2_are_not_checked() {
    let mut frame = rx(tag::GAME_MODE, &[0x01]);
    frame[0] = 0x5A;
    frame[2] = 0x07;
    assert_eq!(feed_one(&CERAMICS, &frame), Event::GameMode(true));
}

#[test]
fn foreign_and_malformed_frames_are_reported_not_dropped() {
    let mut other = rx(tag::GAME_MODE, &[0x01]);
    other[1] = 0x29;
    assert_eq!(
        feed_one(&CERAMICS, &other),
        Event::Malformed { raw: other[..other.len() - 1].to_vec(), reason: "no F8 frame start" }
    );
    assert!(feed(&CERAMICS, &[]).is_empty());
    let zero_len = [0x00, 0x27, 0x01, 0x00, 0x00];
    assert_eq!(
        feed_one(&CERAMICS, &zero_len),
        Event::Malformed { raw: zero_len.to_vec(), reason: "invalid F8 frame length" }
    );
    let short = rx(tag::GAME_MODE, &[]);
    assert_eq!(
        feed_one(&CERAMICS, &short),
        Event::Malformed { raw: short, reason: "frame too short for its notification type" }
    );
}

#[test]
fn stream_reassembly_handles_splits_coalescing_junk_and_reset() {
    let mut c = codec(&EXPLORER);
    let game = rx(tag::GAME_MODE, &[0x01]);
    let batt = rx(tag::BATTERY, &[0x5A, 0xD2, 0x32]);

    assert!(c.feed(&game[..1]).is_empty());
    assert!(c.feed(&game[1..2]).is_empty());
    assert!(c.feed(&game[2..5]).is_empty());
    assert_eq!(c.feed(&game[5..]), vec![Event::GameMode(true)]);

    let mut two = game.clone();
    two.extend_from_slice(&batt);
    let mut got = Vec::new();
    for &b in &two {
        got.extend(c.feed(&[b]));
    }
    assert_eq!(got.len(), 2);
    assert_eq!(got[0], Event::GameMode(true));
    assert!(matches!(got[1], Event::Battery { .. }));

    let mut junk = vec![0xDE, 0xAD];
    junk.extend_from_slice(&game);
    assert_eq!(
        c.feed(&junk),
        vec![
            Event::Malformed { raw: vec![0xDE, 0xAD], reason: "bytes before F8 frame start" },
            Event::GameMode(true),
        ]
    );

    assert!(c.feed(&game[..4]).is_empty());
    c.reset();
    assert_eq!(c.feed(&game), vec![Event::GameMode(true)]);
}

#[test]
fn unlisted_notification_types_keep_their_raw_bytes() {
    let frame = rx(0x03, &[0xAA, 0xBB]);
    assert_eq!(feed_one(&EXPLORER, &frame), Event::Unknown { key: vec![0x03], raw: frame.clone() });
}

#[test]
fn battery_reads_bytes_7_8_9_and_bit7_is_charging() {
    let frame = rx(tag::BATTERY, &[0x5A, 0xD2, 0x32]);
    let left = BatteryCell { raw: 0x5A, percent: Some(90), charging: Some(false), in_case: None };
    let right = BatteryCell { raw: 0xD2, percent: Some(82), charging: Some(true), in_case: None };
    assert_eq!(
        feed_one(&CERAMICS_X, &frame),
        Event::Battery {
            left: Some(left),
            right: Some(right),
            case: Some(BatteryCell { raw: 0x32, percent: Some(50), charging: None, in_case: None }),
        }
    );
    assert_eq!(
        feed_one(&EXPLORER, &frame),
        feed_one(&CERAMICS_X, &frame),
        "EXPLORER inherits the CERAMICS-X battery handler"
    );
    for model in [&AGATE, &AGATE_X, &CERAMICS] {
        assert_eq!(
            feed_one(model, &frame),
            Event::Battery { left: Some(left), right: Some(right), case: None },
            "{}",
            model.id
        );
    }
}

#[test]
fn battery_marks_unavailable_and_out_of_range_values() {
    let frame = rx(tag::BATTERY, &[0xFF, 0x65, 0xFF]);
    assert_eq!(
        feed_one(&CERAMICS_X, &frame),
        Event::Battery {
            left: Some(BatteryCell { raw: 0xFF, percent: None, charging: None, in_case: None }),
            right: Some(BatteryCell {
                raw: 0x65,
                percent: None,
                charging: Some(false),
                in_case: None
            }),
            case: Some(BatteryCell { raw: 0xFF, percent: None, charging: None, in_case: None }),
        }
    );
    let cut = rx(tag::BATTERY, &[0x5A, 0x5A]);
    assert!(matches!(feed_one(&CERAMICS_X, &cut), Event::Malformed { .. }));
}

#[test]
fn firmware_is_bytes_9_10_as_a_decimal_rendering_of_the_hex_integer() {
    let frame = rx(tag::FIRMWARE, &[0x00, 0x00, 0x01, 0x2C]);
    for model in [&AGATE, &CERAMICS_X, &EXPLORER] {
        assert_eq!(
            feed_one(model, &frame),
            Event::Firmware { raw: vec![0x01, 0x2C], display: "300".into() },
            "{}",
            model.id
        );
    }
    assert!(matches!(
        feed_one(&AGATE, &rx(tag::FIRMWARE, &[0x00, 0x00, 0x01])),
        Event::Malformed { .. }
    ));
}

#[test]
fn eq_read_back_inverts_the_transmit_mapping() {
    let wire = |v: u8| rx(tag::EQ, &[0x00, v]);
    assert_eq!(wire(0x01)[4], 0x04);
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER, &CERAMICS] {
        assert_eq!(feed_one(model, &wire(0x00)), Event::EqPreset(1), "{} hifi", model.id);
        assert_eq!(feed_one(model, &wire(0x01)), Event::EqPreset(0), "{} pop", model.id);
        assert_eq!(feed_one(model, &wire(0x02)), Event::EqPreset(2), "{} rock", model.id);
        assert_eq!(feed_one(model, &wire(0x03)), unknown(&wire(0x03)), "{} 3", model.id);
    }
    assert_eq!(feed_one(&AGATE, &wire(0x00)), Event::EqPreset(1));
    assert_eq!(feed_one(&AGATE, &wire(0x01)), Event::EqPreset(0));
    assert_eq!(feed_one(&AGATE, &wire(0x02)), unknown(&wire(0x02)));
    assert_eq!(feed_one(&AGATE_X, &wire(0x02)), unknown(&wire(0x02)));
}

#[test]
fn eq_has_a_second_branch_when_len_is_not_4() {
    let frame = [0x00, 0x27, 0x01, 0x00, 0x05, 0x04, 0x00, 0x00, 0x02, 0x00];
    assert_eq!(feed_one(&CERAMICS_X, &frame), Event::EqPreset(2));
    assert!(matches!(feed_one(&CERAMICS_X, &rx(tag::EQ, &[0x00])), Event::Malformed { .. }));
}

#[test]
fn agate_group_keys_use_the_compact_six_value_record() {
    let frame = rx(tag::KEYS, &[1, 2, 3, 4, 5, 6]);
    assert_eq!(frame.len(), 13);
    let expected = Event::TouchActions(vec![
        (slot(Side::Left, Gesture::Single), 1),
        (slot(Side::Left, Gesture::Double), 3),
        (slot(Side::Left, Gesture::Long), 5),
        (slot(Side::Right, Gesture::Single), 2),
        (slot(Side::Right, Gesture::Double), 4),
        (slot(Side::Right, Gesture::Long), 6),
    ]);
    for model in [&AGATE, &AGATE_X, &CERAMICS] {
        assert_eq!(feed_one(model, &frame), expected, "{}", model.id);
    }
    assert!(matches!(feed_one(&AGATE, &rx(tag::KEYS, &[1, 2, 3, 4, 5])), Event::Malformed { .. }));
}

#[test]
fn ceramics_x_group_keys_read_eight_entries_consistent_with_the_ss_codes() {
    let slots = [
        (Side::Left, Gesture::Single, 2u8),
        (Side::Right, Gesture::Single, 3),
        (Side::Left, Gesture::Double, 4),
        (Side::Right, Gesture::Double, 5),
        (Side::Left, Gesture::Triple, 6),
        (Side::Right, Gesture::Triple, 7),
        (Side::Left, Gesture::Long, 9),
        (Side::Right, Gesture::Long, 0),
    ];
    let mut payload = Vec::new();
    for (side, gesture, action) in slots {
        let set = enc(&EXPLORER, Command::SetTouchAction { slot: slot(side, gesture), action });
        let ss = set[5];
        assert_eq!(payload.len() / 3 + 1, ss as usize, "SS order {side:?} {gesture:?}");
        payload.extend_from_slice(&[ss, 0x01, action]);
    }
    let frame = rx(tag::KEYS, &payload);
    assert_eq!(frame.len(), 31);
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        let Event::TouchActions(mut got) = feed_one(model, &frame) else { panic!() };
        let mut want: Vec<(TouchSlot, u8)> =
            slots.iter().map(|&(s, g, a)| (slot(s, g), a)).collect();
        got.sort_by_key(|&(_, a)| a);
        want.sort_by_key(|&(_, a)| a);
        assert_eq!(got, want, "{}", model.id);
    }
    assert!(matches!(
        feed_one(&CERAMICS_X, &rx(tag::KEYS, &payload[..payload.len() - 1])),
        Event::Malformed { .. }
    ));
    let mut bad = frame;
    bad[30] = 0x0A;
    assert_eq!(feed_one(&EXPLORER, &bad), unknown(&bad));
}

#[test]
fn boolean_notifications() {
    for model in [&AGATE, &CERAMICS_X, &EXPLORER] {
        assert_eq!(feed_one(model, &rx(tag::GAME_MODE, &[0x01])), Event::GameMode(true));
        assert_eq!(feed_one(model, &rx(tag::GAME_MODE, &[0x00])), Event::GameMode(false));
        let odd = rx(tag::GAME_MODE, &[0x02]);
        assert_eq!(feed_one(model, &odd), unknown(&odd));
    }
    for model in [&CERAMICS_X, &EXPLORER] {
        assert_eq!(feed_one(model, &rx(tag::EAR_DETECTION, &[0x01])), Event::EarDetection(true));
        assert_eq!(feed_one(model, &rx(tag::EAR_DETECTION, &[0x00])), Event::EarDetection(false));
    }
    assert_eq!(feed_one(&EXPLORER, &rx(tag::TOUCH_SWITCH, &[0x01])), Event::TouchEnabled(true));
    assert_eq!(feed_one(&EXPLORER, &rx(tag::TOUCH_SWITCH, &[0x00])), Event::TouchEnabled(false));
}

#[test]
fn language_and_prompt_volume() {
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        assert_eq!(
            feed_one(model, &rx(tag::EAR_LANGUAGE, &[0x00])),
            Event::PromptLanguage(PromptLanguage::Chinese)
        );
        assert_eq!(
            feed_one(model, &rx(tag::EAR_LANGUAGE, &[0x01])),
            Event::PromptLanguage(PromptLanguage::English)
        );
        let odd = rx(tag::EAR_LANGUAGE, &[0x0A]);
        assert_eq!(feed_one(model, &odd), unknown(&odd));
        assert_eq!(feed_one(model, &rx(tag::PROMPT_VOLUME, &[0x03])), Event::PromptVolume(3));
    }
}

#[test]
fn audio_mode_wire_0_1_2_is_app_7_1_0_and_carries_multipoint() {
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        let audio = |wire: u8| feed(model, &rx(tag::AUDIO_MODE, &[wire]));
        assert_eq!(audio(0x00), [Event::AudioMode(7), Event::Multipoint(true)]);
        assert_eq!(audio(0x01), [Event::AudioMode(1), Event::Multipoint(false)]);
        assert_eq!(audio(0x02), [Event::AudioMode(0), Event::Multipoint(false)]);
        let lhdc = rx(tag::AUDIO_MODE, &[0x03]);
        assert_eq!(feed_one(model, &lhdc), unknown(&lhdc));
    }
    static UNCOUPLED: ModelSpec = ModelSpec { audio_multipoint_coupled: false, ..CERAMICS_X };
    assert_eq!(feed_one(&UNCOUPLED, &rx(tag::AUDIO_MODE, &[0x00])), Event::AudioMode(7));
}

#[test]
fn noise_mode_differs_between_ceramics_x_and_explorer() {
    let wire = |v: u8| rx(tag::NOISE_MODE, &[v]);
    for model in [&CERAMICS_X, &CERAMICS_X_7034] {
        assert_eq!(feed_one(model, &wire(0)), Event::NoiseMode(NoiseMode::Wind));
        assert_eq!(feed_one(model, &wire(1)), Event::NoiseMode(NoiseMode::Anc));
        assert_eq!(feed_one(model, &wire(2)), Event::NoiseMode(NoiseMode::Transparency));
        assert_eq!(feed_one(model, &wire(3)), Event::NoiseMode(NoiseMode::Normal));
        assert_eq!(feed_one(model, &wire(4)), unknown(&wire(4)));
    }
    assert_eq!(feed_one(&EXPLORER, &wire(0)), Event::NoiseMode(NoiseMode::Normal));
    assert_eq!(feed_one(&EXPLORER, &wire(1)), Event::NoiseMode(NoiseMode::Anc));
    assert_eq!(feed_one(&EXPLORER, &wire(2)), Event::NoiseMode(NoiseMode::Transparency));
    assert_eq!(feed_one(&EXPLORER, &wire(3)), unknown(&wire(3)));
    assert_eq!(feed_one(&EXPLORER, &wire(0x0A)), unknown(&wire(0x0A)));
}

#[test]
fn levels_wire_0_1_2_is_ui_5_3_1() {
    for model in [&CERAMICS_X, &EXPLORER] {
        for (wire, ui) in [(0u8, 5u8), (1, 3), (2, 1)] {
            assert_eq!(
                feed_one(model, &rx(tag::ANC_LEVEL, &[wire])),
                Event::AncLevel(ui),
                "{} anc {wire}",
                model.id
            );
            assert_eq!(
                feed_one(model, &rx(tag::TRANSPARENCY_LEVEL, &[wire])),
                Event::TransparencyLevel(ui),
                "{} trans {wire}",
                model.id
            );
        }
        let odd = rx(tag::ANC_LEVEL, &[3]);
        assert_eq!(feed_one(model, &odd), unknown(&odd));
    }
}

#[test]
fn agate_group_handlers_for_unsupported_notifications_stay_raw() {
    for model in [&AGATE, &AGATE_X, &CERAMICS] {
        for t in [
            tag::EAR_DETECTION,
            tag::EAR_LANGUAGE,
            tag::NOISE_MODE,
            tag::ANC_LEVEL,
            tag::TRANSPARENCY_LEVEL,
            tag::PROMPT_VOLUME,
            tag::TOUCH_SWITCH,
        ] {
            let frame = rx(t, &[0x01]);
            assert_eq!(feed_one(model, &frame), unknown(&frame), "{} tag {t:02x}", model.id);
        }
    }
}

#[test]
fn ceramics_x_touch_switch_is_a_thrower_but_explorer_decodes_it() {
    let frame = rx(tag::TOUCH_SWITCH, &[0x01]);
    for model in [&CERAMICS_X, &CERAMICS_X_7034] {
        assert_eq!(feed_one(model, &frame), unknown(&frame), "{}", model.id);
    }
    assert_eq!(feed_one(&EXPLORER, &frame), Event::TouchEnabled(true));
}

/// The value byte of a one-byte-payload set frame.
fn value_byte(frame: &[u8]) -> u8 {
    assert_eq!(frame.len(), 6);
    frame[5]
}

#[test]
fn level_round_trip() {
    for ui in [1u8, 3, 5] {
        let anc = enc(&EXPLORER, Command::SetAncLevel(ui));
        assert_eq!(
            feed_one(&EXPLORER, &rx(tag::ANC_LEVEL, &[value_byte(&anc)])),
            Event::AncLevel(ui)
        );
        let trans = enc(&EXPLORER, Command::SetTransparencyLevel(ui));
        assert_eq!(
            feed_one(&EXPLORER, &rx(tag::TRANSPARENCY_LEVEL, &[value_byte(&trans)])),
            Event::TransparencyLevel(ui)
        );
    }
}

#[test]
fn noise_mode_round_trip_for_every_listed_mode() {
    for model in [&CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        for &mode in model.noise_modes {
            let set = enc(model, Command::SetNoiseMode(mode));
            assert_eq!(
                feed_one(model, &rx(tag::NOISE_MODE, &[value_byte(&set)])),
                Event::NoiseMode(mode),
                "{} {mode:?}",
                model.id
            );
        }
    }
}

#[test]
fn eq_round_trip_for_every_listed_preset() {
    for model in [&AGATE, &AGATE_X, &CERAMICS, &CERAMICS_X, &CERAMICS_X_7034, &EXPLORER] {
        for option in model.eq_presets {
            let set = enc(model, Command::SetEqPreset(option.value));
            assert_eq!(set.len(), 7);
            assert_eq!(
                feed_one(model, &rx(tag::EQ, &[0x00, set[6]])),
                Event::EqPreset(option.value),
                "{} {}",
                model.id,
                option.name
            );
        }
    }
}

#[test]
fn audio_mode_and_multipoint_round_trip() {
    let read_back = |command| {
        feed(&CERAMICS_X, &rx(tag::AUDIO_MODE, &[value_byte(&enc(&CERAMICS_X, command))]))
    };
    for option in AUDIO {
        let events = read_back(Command::SetAudioMode(option.value));
        assert_eq!(events[0], Event::AudioMode(option.value), "{}", option.name);
    }
    assert_eq!(
        read_back(Command::SetMultipoint(true)),
        [Event::AudioMode(7), Event::Multipoint(true)]
    );
    assert_eq!(
        read_back(Command::SetMultipoint(false)),
        [Event::AudioMode(0), Event::Multipoint(false)]
    );
}

#[test]
fn flag_language_and_prompt_volume_round_trip() {
    for on in [false, true] {
        let game = enc(&CERAMICS_X, Command::SetGameMode(on));
        assert_eq!(
            feed_one(&CERAMICS_X, &rx(tag::GAME_MODE, &[value_byte(&game)])),
            Event::GameMode(on)
        );
        let ear = enc(&EXPLORER, Command::SetEarDetection(on));
        assert_eq!(
            feed_one(&EXPLORER, &rx(tag::EAR_DETECTION, &[value_byte(&ear)])),
            Event::EarDetection(on)
        );
        let touch = enc(&EXPLORER, Command::SetTouchEnabled(on));
        assert_eq!(
            feed_one(&EXPLORER, &rx(tag::TOUCH_SWITCH, &[value_byte(&touch)])),
            Event::TouchEnabled(on)
        );
    }
    for language in [PromptLanguage::Chinese, PromptLanguage::English] {
        let set = enc(&CERAMICS_X, Command::SetPromptLanguage(language));
        assert_eq!(
            feed_one(&CERAMICS_X, &rx(tag::EAR_LANGUAGE, &[value_byte(&set)])),
            Event::PromptLanguage(language)
        );
    }
    for level in 1u8..=5 {
        let set = enc(&EXPLORER, Command::SetPromptVolume(level));
        assert_eq!(
            feed_one(&EXPLORER, &rx(tag::PROMPT_VOLUME, &[value_byte(&set)])),
            Event::PromptVolume(level)
        );
    }
}

#[test]
fn reset_keeps_the_codec_usable() {
    let mut c = codec(&EXPLORER);
    let before = c.encode(&Command::SetGameMode(true)).unwrap();
    c.reset();
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap(), before);
    assert_eq!(c.model().id, "EXPLORER");
}
