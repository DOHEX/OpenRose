//! Vectors come from the research repository (`rose_reverse`):
//! * `docs/families/rs-common-v2.md` — TX table (seq 00 frames), `getInfo` frame,
//!   custom EQ example.
//! * `tests/test_i7_protocol.py` — dynamic frames, RX checksum variants, embedded
//!   `AA`/`DD`, `L=00`, EQ formats, touch pairs, battery, firmware.
//! * `docs/3.8.6-model-delta.md` — per-model `FA` ID lists; the frames for
//!   SportFeel / BudsFeel AE Neo / iE Neo / iE2 are quoted in their model docs,
//!   the others were packed independently with `pack()` from `i7_protocol.py`.
//!
//! None of these are captures from hardware.

use crate::{
    BatteryCell, BatterySlot, Capability as C, Command, EarType, EncodeError, Event, Family,
    FindTarget, Gesture, ModelSpec, NoiseMode, OptionValue, PromptLanguage, Side, SpatialContent,
    SpatialMode, TouchSlot,
};

use super::codec;

fn hex(s: &str) -> Vec<u8> {
    let digits: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert!(digits.len().is_multiple_of(2), "odd hex: {s}");
    digits
        .chunks(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect()
}

static SPORTFEEL_8912F: ModelSpec = ModelSpec {
    id: "SPORTFEEL_8912F",
    init_query_ids: &[0x0d, 0x0c, 0x2a, 0x0e, 0x32, 0x2b, 0x2f, 0x01, 0x07, 0x2e],
    ..BASE
};

static BUDSFEEL_AE_NEO: ModelSpec = ModelSpec {
    id: "BUDSFEEL_AE_NEO",
    init_query_ids: &[0x0d, 0x0c, 0x2a, 0x45, 0x46, 0x0e, 0x32, 0x01, 0x07, 0x2f, 0x2e],
    ..BASE
};

static EARFEEL_IE_NEO: ModelSpec = ModelSpec {
    id: "EARFEEL_IE_NEO",
    init_query_ids: &[0x0d, 0x0c, 0x09, 0x2a, 0x45, 0x46, 0x0e, 0x32, 0x01, 0x07, 0x2f, 0x2e, 0x36],
    ..BASE
};

static BUDSFEEL_MK2: ModelSpec = ModelSpec {
    id: "BUDSFEEL_MK2",
    capabilities: &[C::BassBoost],
    bass_boost_levels: &[1, 2, 3, 4, 5],
    ..BASE
};

static CORAL: ModelSpec =
    ModelSpec { id: "CORAL", capabilities: &[C::BassBoost], bass_boost_levels: &[1, 2, 3], ..BASE };

macro_rules! options {
    ($(($name:expr, $value:expr)),* $(,)?) => {
        &[$(OptionValue { name: $name, value: $value }),*]
    };
}

const BASE: ModelSpec = ModelSpec {
    id: "TEST",
    display_name: "test",
    internal_name: "test",
    family: Family::RsCommonV2,
    ear_type: EarType::Tws,
    prefixes: &[],
    spp_allowed: true,
    spp_uuid: Some("0cf12d31-fac3-4553-bd80-d6832e7b3931"),
    battery_slots: &[BatterySlot::Left, BatterySlot::Right, BatterySlot::Case],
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
    seen_in: &["3.8.6"],
    audio_multipoint_coupled: false,
};

const ALL_GESTURES: &[Gesture] =
    &[Gesture::Single, Gesture::Double, Gesture::Triple, Gesture::Long];

const fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

const ALL_SLOTS: &[TouchSlot] = &[
    slot(Side::Left, Gesture::Single),
    slot(Side::Left, Gesture::Double),
    slot(Side::Left, Gesture::Triple),
    slot(Side::Left, Gesture::Long),
    slot(Side::Right, Gesture::Single),
    slot(Side::Right, Gesture::Double),
    slot(Side::Right, Gesture::Triple),
    slot(Side::Right, Gesture::Long),
];

/// RoseLink i7 configuration (docs/models/earfeel-i7-protocol.md).
static I7: ModelSpec = ModelSpec {
    id: "EARFEEL_I7",
    capabilities: &[
        C::Battery,
        C::Firmware,
        C::NoiseMode,
        C::AncLevel,
        C::TransparencyLevel,
        C::AncCycle,
        C::EqPreset,
        C::CustomEq,
        C::GameMode,
        C::Multipoint,
        C::AudioMode,
        C::TouchEnabled,
        C::TouchActions,
        C::EarDetection,
        C::PromptVolume,
        C::FindDevice,
        C::GainLevel,
        C::HearingProtection,
    ],
    noise_modes: &[
        NoiseMode::Anc,
        NoiseMode::Normal,
        NoiseMode::Transparency,
        NoiseMode::Wind,
        NoiseMode::AutoAnc,
        NoiseMode::DynamicAnc,
    ],
    anc_levels: &[1, 3, 5],
    transparency_levels: &[1, 3, 5],
    prompt_volume_levels: &[0, 1, 2, 3, 4, 5],
    eq_presets: options![
        ("eq_custom_POPS_i7", 0),
        ("eq_custom_HIFI_i7", 1),
        ("eq_custom_ROCK_i7", 2),
        ("eq_custom_LIGHT_i7", 3),
        ("eq_custom_EAP_i7", 6),
        // Added by the registry for custom EQ: selects the custom curve.
        ("customCurve", 4)
    ],
    audio_modes: options![("aacSbc", 0), ("ldac", 1), ("lhdc", 2), ("lc3", 3)],
    touch_slots: ALL_SLOTS,
    touch_actions: options![
        ("none", 0),
        ("play-pause", 1),
        ("prev", 2),
        ("next", 3),
        ("vol-up", 4),
        ("vol-down", 5),
        ("game", 6),
        ("assistant", 7),
        ("anc", 8)
    ],
    init_query_ids: &[
        0x0d, 0x0c, 0x09, 0x2c, 0x2d, 0x2a, 0x45, 0x46, 0x0e, 0x32, 0x2b, 0x01, 0x07, 0x2f, 0x08,
        0x2e, 0x36,
    ],
    ..BASE
};

static CERAMICS_MK2: ModelSpec = ModelSpec {
    id: "CERAMICS_MK2",
    init_query_ids: &[
        0x0d, 0x0c, 0x09, 0x2c, 0x2d, 0x2a, 0x0e, 0x32, 0x2b, 0x2f, 0x01, 0x07, 0x31, 0x2e, 0x36,
    ],
    ..BASE
};

static ASTROX: ModelSpec = ModelSpec {
    id: "ASTROX",
    init_query_ids: &[
        0x0d, 0x0c, 0x38, 0x3d, 0x2a, 0x45, 0x46, 0x0e, 0x32, 0x2b, 0x01, 0x07, 0x3b, 0x3c, 0x2f,
        0x08, 0x2e, 0x3a,
    ],
    capabilities: &[
        C::EqPreset,
        C::SpatialAudio,
        C::TapControl,
        C::EarAdaptive,
        C::FindDevice,
        C::TimeSync,
    ],
    eq_presets: options![("BASS", 0), ("BALANCE", 1), ("BASS+", 2)],
    touch_actions: options![
        ("none", 0),
        ("play-pause", 1),
        ("prev", 2),
        ("next", 3),
        ("vol-up", 4),
        ("vol-down", 5),
        ("game", 6),
        ("assistant", 7)
    ],
    ..BASE
};

/// Single-battery speaker with POP/HIFI/ROCK (docs/models/moka-protocol.md).
static MOKA: ModelSpec = ModelSpec {
    id: "MOKA",
    ear_type: EarType::Head,
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[
        C::EqPreset,
        C::CustomEq,
        C::GameMode,
        C::Multipoint,
        C::AudioMode,
        C::PromptVolume,
    ],
    eq_presets: options![("POP", 0), ("HIFI", 1), ("ROCK", 2)],
    audio_modes: options![("aacSbc", 0), ("ldac", 1)],
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    init_query_ids: &[0x0d, 0x0c, 0x2a, 0x0e, 0x32, 0x2b, 0x2e],
    ..BASE
};

static SWIFT2: ModelSpec = ModelSpec {
    id: "SWIFT2",
    ear_type: EarType::Head,
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[C::FindDevice, C::TouchActions, C::TouchEnabled],
    touch_slots: ALL_SLOTS,
    touch_actions: options![("none", 0), ("play-pause", 1), ("game", 6), ("assistant", 7)],
    init_query_ids: &[0x0d, 0x0c, 0x0e, 0x32, 0x01, 0x07, 0x2f, 0x2e],
    ..BASE
};

static RS1: ModelSpec = ModelSpec {
    id: "RS1",
    capabilities: &[C::GameMode],
    init_query_ids: &[0x0d, 0x0c, 0x0e, 0x32, 0x2f, 0x01, 0x07, 0x2e],
    ..BASE
};

/// Magician: not in 3.8.6, so no per-panel list.
static MAGICIAN: ModelSpec = ModelSpec {
    id: "MAGICIAN",
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[C::PromptLanguage, C::FindDevice],
    ..BASE
};

static FIRST_ANGEL: ModelSpec = ModelSpec {
    id: "FIRST_ANGEL",
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[C::EqPreset],
    eq_presets: options![("first_angle_game_eq_1", 160), ("HIFI", 1), ("POP", 0)],
    ..BASE
};

static SPEAKFREE: ModelSpec = ModelSpec {
    id: "SPEAKFREE",
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[C::AudioMode],
    audio_modes: options![
        ("aacSbc", 0),
        ("ldac", 1),
        ("aptx", 4),
        ("aptxHD", 5),
        ("aptxAdaptive", 6)
    ],
    ..BASE
};

static OPENFEEL_MK2: ModelSpec = ModelSpec {
    id: "OPENFEEL_MK2",
    capabilities: &[C::EqPreset, C::CustomEq],
    bass_boost_levels: &[1, 2, 3],
    eq_presets: options![("eq-bass-loudness-boost", 5)],
    ..BASE
};

static JASMINE: ModelSpec = ModelSpec {
    id: "JASMINE",
    battery_slots: &[BatterySlot::Left, BatterySlot::Right],
    capabilities: &[C::PromptLanguage, C::PromptVolume, C::FindDevice],
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    ..BASE
};

fn first(frames: Result<Vec<Vec<u8>>, EncodeError>) -> Vec<u8> {
    let mut frames = frames.unwrap();
    assert_eq!(frames.len(), 1);
    frames.remove(0)
}

fn dd_frame(ltvs: &[u8], whole_prefix: bool) -> Vec<u8> {
    let mut frame = vec![0xdd, 0x00];
    frame.extend_from_slice(ltvs);
    let sum = |b: &[u8]| b.iter().fold(0u8, |s, x| s.wrapping_add(*x));
    frame.push(if whole_prefix { sum(&frame) } else { sum(ltvs) });
    frame.push(0xaa);
    frame
}

// ---------------------------------------------------------------- TX

#[test]
fn documented_seq0_frames_for_i7() {
    use Command::*;
    // docs/families/rs-common-v2.md "设置命令" table, seq = 00.
    let cases: Vec<(Command, &str)> = vec![
        (SetNoiseMode(NoiseMode::Anc), "ff 00 02 09 01 0b aa"),
        (SetNoiseMode(NoiseMode::Normal), "ff 00 02 09 02 0c aa"),
        (SetNoiseMode(NoiseMode::Transparency), "ff 00 02 09 03 0d aa"),
        (SetNoiseMode(NoiseMode::Wind), "ff 00 02 09 04 0e aa"),
        (SetNoiseMode(NoiseMode::AutoAnc), "ff 00 02 09 05 0f aa"),
        (SetNoiseMode(NoiseMode::DynamicAnc), "ff 00 02 09 07 11 aa"),
        // 00 = on for touch and ear detection, 01 = on for game and multipoint.
        (SetEarDetection(true), "ff 00 02 08 00 09 aa"),
        (SetEarDetection(false), "ff 00 02 08 01 0a aa"),
        (SetTouchEnabled(true), "ff 00 02 07 00 08 aa"),
        (SetTouchEnabled(false), "ff 00 02 07 01 09 aa"),
        (SetGameMode(false), "ff 00 02 0e 00 0f aa"),
        (SetGameMode(true), "ff 00 02 0e 01 10 aa"),
        (SetMultipoint(false), "ff 00 02 32 00 33 aa"),
        (SetMultipoint(true), "ff 00 02 32 01 34 aa"),
        (SetAudioMode(0), "ff 00 02 2b 00 2c aa"),
        (SetAudioMode(1), "ff 00 02 2b 01 2d aa"),
        (SetAudioMode(2), "ff 00 02 2b 02 2e aa"),
        (SetAudioMode(3), "ff 00 02 2b 03 2f aa"),
        // App values POP=0 / HIFI=1 are swapped on the wire.
        (SetEqPreset(0), "ff 00 02 2a 01 2c aa"),
        (SetEqPreset(1), "ff 00 02 2a 00 2b aa"),
        (SetEqPreset(2), "ff 00 02 2a 02 2d aa"),
        (SetEqPreset(3), "ff 00 02 2a 03 2e aa"),
        (SetEqPreset(6), "ff 00 02 2a 06 31 aa"),
        // The custom curve slot, as the first write of `setEqCustom`.
        (SetEqPreset(4), "ff 00 02 2a 04 2f aa"),
        (FindDevice(FindTarget::Left), "ff 00 02 2f 01 31 aa"),
        (FindDevice(FindTarget::Right), "ff 00 02 2f 02 32 aa"),
        (FindDevice(FindTarget::Both), "ff 00 02 2f 03 33 aa"),
        (FindDevice(FindTarget::Stop), "ff 00 02 2f 04 34 aa"),
    ];
    for (command, expected) in cases {
        let mut c = codec(&I7);
        assert_eq!(first(c.encode(&command)), hex(expected), "{command:?}");
    }
}

#[test]
fn dynamic_frames_match_python_vectors() {
    use Command::*;
    let right_long = TouchSlot { side: Side::Right, gesture: Gesture::Long };
    let cases: Vec<(Command, &str)> = vec![
        (SetAncLevel(3), "ff00022c0330aa"),
        (SetTransparencyLevel(5), "ff00022d0533aa"),
        (SetPromptVolume(0), "ff00022e002faa"),
        (SetGainLevel(2), "ff0002450248aa"),
        (SetHearingProtection(6), "ff000246064daa"),
        (SetTouchAction { slot: right_long, action: 8 }, "ff00030114081faa"),
        // ANC cycle wire order is ANC, wind, normal, transparency.
        (
            SetAncCycle(vec![NoiseMode::Transparency, NoiseMode::Anc, NoiseMode::Normal]),
            "ff000536010001013daa",
        ),
    ];
    for (command, expected) in cases {
        let mut c = codec(&I7);
        assert_eq!(first(c.encode(&command)), hex(expected), "{command:?}");
    }
}

#[test]
fn touch_slots_cover_all_eight_ids() {
    let mut expected = vec![];
    for (side, base) in [(Side::Left, 0x00u8), (Side::Right, 0x10)] {
        for (i, gesture) in ALL_GESTURES.iter().enumerate() {
            expected.push((TouchSlot { side, gesture: *gesture }, base + i as u8 + 1));
        }
    }
    for (slot, id) in expected {
        let mut c = codec(&I7);
        let frame = first(c.encode(&Command::SetTouchAction { slot, action: 1 }));
        assert_eq!(&frame[3..6], &[0x01, id, 0x01], "{slot:?}");
    }
}

#[test]
fn custom_eq_selects_custom_then_sends_sign_magnitude_curve() {
    let mut c = codec(&I7);
    let frames = c.encode(&Command::SetCustomEq(vec![-6, -3, -1, 0, 1, 2, 3, 4, 5, 6])).unwrap();
    // Document example for the 3E body at seq 00 is
    // ff 00 0b 3e 86 83 81 00 01 02 03 04 05 06 e7 aa; here it is the second
    // write, so seq 01 and checksum e8.
    assert_eq!(frames, vec![hex("ff00022a042faa"), hex("ff010b3e86838100010203040506e8aa")]);
    // Both writes consumed a sequence number.
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 2);
}

#[test]
fn custom_eq_rejects_bad_curves_without_consuming_sequence() {
    let mut c = codec(&I7);
    assert!(matches!(
        c.encode(&Command::SetCustomEq(vec![0; 9])),
        Err(EncodeError::InvalidValue(_))
    ));
    assert!(matches!(
        c.encode(&Command::SetCustomEq(vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 7])),
        Err(EncodeError::InvalidValue(_))
    ));
    assert!(matches!(
        c.encode(&Command::SetCustomEq(vec![-7, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
        Err(EncodeError::InvalidValue(_))
    ));
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 0);
}

#[test]
fn sequence_counts_per_frame_and_wraps() {
    let mut c = codec(&I7);
    let frames: Vec<Vec<u8>> =
        (0..257).map(|_| c.encode(&Command::SetGameMode(true)).unwrap().remove(0)).collect();
    assert_eq!([frames[0][1], frames[1][1], frames[2][1]], [0, 1, 2]);
    assert_eq!((frames[255][1], frames[256][1]), (255, 0));
    for f in &frames {
        assert_eq!(f[0], 0xff);
        assert_eq!(f[2] as usize + 5, f.len());
        assert_eq!(f[f.len() - 1], 0xaa);
        let sum = f[..f.len() - 2].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        assert_eq!(sum, f[f.len() - 2]);
    }
}

#[test]
fn reset_restarts_sequence() {
    let mut c = codec(&I7);
    c.encode(&Command::SetGameMode(true)).unwrap();
    c.encode(&Command::SetGameMode(true)).unwrap();
    c.reset();
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 0);
}

#[test]
fn errors_do_not_consume_sequence() {
    let mut c = codec(&I7);
    for bad in [
        Command::SetGainLevel(3),
        Command::SetAncLevel(2),
        Command::SetPromptVolume(6),
        Command::SetHearingProtection(7),
        Command::SetNoiseMode(NoiseMode::DeepAnc),
        Command::SetEqPreset(7),
        Command::SetAudioMode(4),
        Command::SetTouchAction {
            slot: TouchSlot { side: Side::Left, gesture: Gesture::Single },
            action: 9,
        },
    ] {
        assert!(
            matches!(c.encode(&bad), Err(EncodeError::InvalidValue(_))),
            "{bad:?} should be InvalidValue"
        );
    }
    for absent in [
        Command::SetPromptLanguage(PromptLanguage::English),
        Command::SetBassBoost(1),
        Command::SetHideSearch(true),
    ] {
        assert!(
            matches!(c.encode(&absent), Err(EncodeError::NotOffered(_))),
            "{absent:?} should be NotOffered"
        );
    }
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 0);
}

#[test]
fn not_offered_reports_the_capability() {
    let mut c = codec(&SWIFT2);
    assert_eq!(
        c.encode(&Command::SetNoiseMode(NoiseMode::Anc)),
        Err(EncodeError::NotOffered(C::NoiseMode))
    );
    assert_eq!(c.encode(&Command::SetGainLevel(1)), Err(EncodeError::NotOffered(C::GainLevel)));
}

#[test]
fn language_frames_match_documented_bytes() {
    let mut c = codec(&JASMINE);
    // ff 00 02 31 00 32 aa / ff 00 02 31 01 33 aa, with seq 0 then 1.
    assert_eq!(
        first(c.encode(&Command::SetPromptLanguage(PromptLanguage::Chinese))),
        hex("ff00023100 32aa")
    );
    assert_eq!(
        first(c.encode(&Command::SetPromptLanguage(PromptLanguage::English))),
        hex("ff01023101 34aa")
    );
}

#[test]
fn eq_value_mapping_per_model() {
    // MOKA 3.8.6: POP/HIFI/ROCK = 0/1/2.
    let mut c = codec(&MOKA);
    assert_eq!(first(c.encode(&Command::SetEqPreset(0)))[4], 0x01);
    assert_eq!(first(c.encode(&Command::SetEqPreset(1)))[4], 0x00);
    assert_eq!(first(c.encode(&Command::SetEqPreset(2)))[4], 0x02);
    // ASTROX BASS/BALANCE/BASS+ = 0/1/2 → 01/00/02 (astro-x-protocol.md).
    let mut c = codec(&ASTROX);
    assert_eq!(first(c.encode(&Command::SetEqPreset(0)))[4], 0x01);
    assert_eq!(first(c.encode(&Command::SetEqPreset(1)))[4], 0x00);
    assert_eq!(first(c.encode(&Command::SetEqPreset(2)))[4], 0x02);
    // FIRST ANGEL game EQ 160 → 2A A0 (setEqGame1).
    let mut c = codec(&FIRST_ANGEL);
    assert_eq!(first(c.encode(&Command::SetEqPreset(160))), hex("ff00022aa0cbaa"));
    // Preset not in the model's list.
    assert!(matches!(
        codec(&FIRST_ANGEL).encode(&Command::SetEqPreset(2)),
        Err(EncodeError::InvalidValue(_))
    ));
}

#[test]
fn bass_boost_levels_are_one_based_ui_segments() {
    // OpenFeel MK2: three segments → 2A 05 00/01/02 (openfeel-mk2-protocol.md).
    let mut c = codec(&OPENFEEL_MK2);
    assert_eq!(first(c.encode(&Command::SetBassBoost(1))), hex("ff00032a050031aa"));
    assert_eq!(first(c.encode(&Command::SetBassBoost(3)))[5], 0x02);
    assert!(matches!(c.encode(&Command::SetBassBoost(4)), Err(EncodeError::InvalidValue(_))));
    assert!(matches!(c.encode(&Command::SetBassBoost(0)), Err(EncodeError::InvalidValue(_))));
    // The preset itself needs a level: no standalone encoding.
    assert!(matches!(c.encode(&Command::SetEqPreset(5)), Err(EncodeError::NoEncoding(_))));
}

#[test]
fn bass_boost_sample_frame_from_family_doc() {
    // `2a 05 value` with value 2 at seq 0 (value byte per Sender 0..=4).
    let mut c = codec(&BUDSFEEL_MK2);
    assert_eq!(first(c.encode(&Command::SetBassBoost(3))), hex("ff00032a050233aa"));
    assert_eq!(first(c.encode(&Command::SetBassBoost(5)))[5], 4);
    assert!(c.encode(&Command::SetBassBoost(6)).is_err());
}

#[test]
fn find_per_side_is_rejected_on_single_unit_models() {
    let mut c = codec(&SWIFT2);
    assert_eq!(first(c.encode(&Command::FindDevice(FindTarget::Both))), hex("ff00022f0333aa"));
    assert!(matches!(
        c.encode(&Command::FindDevice(FindTarget::Left)),
        Err(EncodeError::InvalidValue(_))
    ));
    assert_eq!(first(c.encode(&Command::FindDevice(FindTarget::Stop)))[1], 1);
}

// ---------------------------------------------------------------- init / query

#[test]
fn init_frames_follow_per_model_id_lists() {
    // docs/3.8.6-model-delta.md ID lists, packed at seq 0.
    let cases: [(&'static ModelSpec, &str); 8] = [
        (&I7, "ff0012fa0d0c092c2d2a45460e322b01072f082e3649aa"),
        (&CERAMICS_MK2, "ff0010fa0d0c092c2d2a0e322b2f0107312e36e5aa"),
        (&ASTROX, "ff0013fa0d0c383d2a45460e322b01073b3c2f082e3ad8aa"),
        (&MOKA, "ff0008fa0d0c2a0e322b2eddaa"),
        (&SWIFT2, "ff0009fa0d0c0e3201072f2ec0aa"),
        // sportfeel-8912f-protocol.md
        (&SPORTFEEL_8912F, "ff000bfa0d0c2a0e322b2f01072e17aa"),
        // budsfeel-ae-neo-protocol.md
        (&BUDSFEEL_AE_NEO, "ff000cfa0d0c2a45460e3201072f2e78aa"),
        // earfeel-ie-neo-protocol.md
        (&EARFEEL_IE_NEO, "ff000efa0d0c092a45460e3201072f2e36b9aa"),
    ];
    for (model, expected) in cases {
        let mut c = codec(model);
        let init = c.init_sequence();
        assert_eq!(init.len(), 1, "{}", model.id);
        assert_eq!(init[0].frame, hex(expected), "{}", model.id);
        assert_eq!(init[0].delay_ms, 0);
    }
}

#[test]
fn model_without_id_list_uses_the_3_8_0_get_info() {
    let mut c = codec(&MAGICIAN);
    let init = c.init_sequence();
    // docs/families/rs-common-v2.md "初始化与查询".
    assert_eq!(
        init[0].frame,
        hex(
            "ff 00 1e fa 01 07 08 09 0c 0d 0e 12 2a 2b 2c 2d 2e 2f 31 32 33 36 37 38 39 3a 3b 3c 3d 3f 45 46 49 e9 aa"
        )
    );
}

#[test]
fn init_consumes_a_sequence_number() {
    let mut c = codec(&I7);
    c.init_sequence();
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 1);
}

#[test]
fn rs1_resends_get_info_after_500_ms() {
    // RoseLink 3.8.7 `Rs1DeviceConfig.sendInitCommands`: getInfo, then the same
    // getInfo after 500 ms, each with its own sequence number.
    let mut c = codec(&RS1);
    let init = c.init_sequence();
    assert_eq!(init.len(), 2);
    assert_eq!(init[0].frame, hex("ff0009fa0d0c0e322f01072ec0aa"));
    assert_eq!(init[0].delay_ms, 0);
    assert_eq!(init[1].frame, hex("ff0109fa0d0c0e322f01072ec1aa"));
    assert_eq!(init[1].delay_ms, 500);
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 2);
}

#[test]
fn query_builds_one_deduplicated_fa_frame() {
    let mut c = codec(&I7);
    // getEq (fa 2a) equivalent.
    assert_eq!(c.query(&[C::EqPreset]).unwrap(), vec![hex("ff 00 02 fa 2a 25 aa")]);
    // Order kept, duplicates dropped; Battery/Firmware are always allowed.
    let frames = c.query(&[C::Battery, C::EqPreset, C::Firmware, C::EqPreset]).unwrap();
    // seq 1, body `fa 0c 2a 0d` (order kept, duplicate dropped).
    assert_eq!(frames, vec![hex("ff 01 04 fa 0c 2a 0d 41 aa")]);
}

#[test]
fn query_body_and_checksum() {
    let mut c = codec(&I7);
    for _ in 0..7 {
        c.encode(&Command::SetGameMode(true)).unwrap();
    }
    // seq 7, ids 2a 2b 2c: independently packed.
    assert_eq!(
        c.query(&[C::EqPreset, C::AudioMode, C::AncLevel]).unwrap(),
        vec![hex("ff0704fa2a2b2c85aa")]
    );
}

#[test]
fn query_maps_extended_capabilities_and_rejects_unqueryable() {
    let mut c = codec(&ASTROX);
    let f = c.query(&[C::SpatialAudio, C::TapControl, C::EarAdaptive]).unwrap();
    assert_eq!(&f[0][3..3 + 1 + 6], &hex("fa 33 38 3d 3b 3c 3a")[..]);
    let mut c = codec(&I7);
    assert_eq!(c.query(&[C::SpatialAudio]), Err(EncodeError::NotOffered(C::SpatialAudio)));
    assert!(c.query(&[]).is_err());
    // Nothing consumed by the failures.
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 0);
}

#[test]
fn transport_uses_family_defaults_and_model_spp_uuid() {
    let t = codec(&I7).transport();
    assert_eq!(t.service, "000000fe-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write, "000000f1-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.notify, "000000f2-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write_gap_ms, 100);
    assert_eq!(t.spp_uuid, Some("0cf12d31-fac3-4553-bd80-d6832e7b3931"));
}

// ---------------------------------------------------------------- RX framing

#[test]
fn both_checksum_variants_and_multiple_records() {
    // DD HH [02 09 01] [02 0E 01] CS AA — test_i7_protocol.py.
    let mut c = codec(&I7);
    let expected = vec![Event::NoiseMode(NoiseMode::Anc), Event::GameMode(true)];
    assert_eq!(c.feed(&hex("dd00020901020e01faaa")), expected, "whole-frame sum");
    assert_eq!(c.feed(&hex("dd00020901020e011daa")), expected, "LTV-only sum");
}

#[test]
fn bad_checksum_frame_is_held_then_reported_malformed() {
    let mut c = codec(&I7);
    let bad = hex("dd00020901020e0100aa");
    // Nothing valid yet; the bytes could still be a fragment.
    assert_eq!(c.feed(&bad), vec![]);
    // Once a valid frame follows, the rejected bytes are reported, not dropped.
    assert_eq!(
        c.feed(&hex("dd00020901020e01faaa")),
        vec![
            Event::Malformed { raw: bad, reason: "discarded bytes before a valid frame" },
            Event::NoiseMode(NoiseMode::Anc),
            Event::GameMode(true),
        ]
    );
}

#[test]
fn fragmented_notification_with_embedded_aa_and_dd() {
    // test_i7_protocol.py: unknown record whose V contains AA and DD.
    let data = hex("dd000599aadd010003aa");
    let mut c = codec(&I7);
    assert_eq!(c.feed(&data[..5]), vec![]);
    assert_eq!(c.feed(&data[5..8]), vec![]);
    assert_eq!(
        c.feed(&data[8..]),
        vec![Event::Unknown { key: vec![0x99], raw: hex("0599aadd0100") }]
    );
}

#[test]
fn byte_by_byte_delivery_matches_single_chunk() {
    let frame = hex("dd00020901020e01faaa");
    let mut c = codec(&I7);
    let mut events = vec![];
    for b in &frame {
        events.extend(c.feed(&[*b]));
    }
    assert_eq!(events, vec![Event::NoiseMode(NoiseMode::Anc), Event::GameMode(true)]);
}

#[test]
fn concatenated_frames_in_one_notification_and_trailing_partial() {
    let mut c = codec(&I7);
    let mut chunk = hex("dd000599aadd010003aa");
    chunk.extend(hex("dd00020901e9aa")); // test_i7_protocol.py: dd 00 02 09 01 e9 aa
    chunk.extend(hex("dd00020e")); // start of a third frame
    let events = c.feed(&chunk);
    assert_eq!(
        events,
        vec![
            Event::Unknown { key: vec![0x99], raw: hex("0599aadd0100") },
            Event::NoiseMode(NoiseMode::Anc),
        ]
    );
    // The third frame completes in the next notification.
    assert_eq!(c.feed(&hex("01 11 aa")), vec![Event::GameMode(true)]);
}

#[test]
fn leading_garbage_is_reported_and_stream_resynchronizes() {
    // test_i7_protocol.py: `dd009988` + valid frame.
    let mut c = codec(&I7);
    let mut chunk = hex("dd009988");
    chunk.extend(hex("dd000599aadd010003aa"));
    assert_eq!(
        c.feed(&chunk),
        vec![
            Event::Malformed {
                raw: hex("dd009988"),
                reason: "discarded bytes before a valid frame"
            },
            Event::Unknown { key: vec![0x99], raw: hex("0599aadd0100") },
        ]
    );
    // Bytes before any DD.
    assert_eq!(
        c.feed(&hex("0102")),
        vec![Event::Malformed { raw: hex("0102"), reason: "no DD frame start" }]
    );
}

#[test]
fn ff_prefixed_frame_is_not_a_response() {
    // test_i7_protocol.py: ff00020901e9aa is rejected.
    let mut c = codec(&I7);
    let raw = hex("ff00020901e9aa");
    assert_eq!(c.feed(&raw), vec![Event::Malformed { raw, reason: "no DD frame start" }]);
}

#[test]
fn zero_length_record_absorbs_value_up_to_checksum() {
    // `dd 00 00 2a 01 2b aa`: CS is the LTV-only sum (test_i7_protocol.py).
    let mut c = codec(&I7);
    // Single-byte EQ 01 → app value 0 (POP).
    assert_eq!(c.feed(&hex("dd00002a012baa")), vec![Event::EqPreset(0)]);
    // 04 is the custom curve, reported as is.
    assert_eq!(c.feed(&hex("dd00002a042eaa")), vec![Event::EqPreset(4)]);
    // A wrong checksum is still rejected (stronger than RoseLink).
    assert_eq!(c.feed(&hex("dd00002a0100aa")), vec![]);
    assert!(matches!(
        c.feed(&hex("dd00020901020e01faaa"))[0],
        Event::Malformed { reason: "discarded bytes before a valid frame", .. }
    ));
}

#[test]
fn reset_drops_partial_frame() {
    let mut c = codec(&I7);
    assert_eq!(c.feed(&hex("dd0002")), vec![]);
    c.reset();
    // Without the reset these bytes would complete the stale prefix.
    let events = c.feed(&hex("0901faaa"));
    assert_eq!(
        events,
        vec![Event::Malformed { raw: hex("0901faaa"), reason: "no DD frame start" }]
    );
}

#[test]
fn unterminated_garbage_is_bounded() {
    let mut c = codec(&I7);
    let mut events = vec![];
    for _ in 0..10 {
        events.extend(c.feed(&[0xdd; 1000]));
    }
    assert!(events.iter().any(|e| matches!(
        e,
        Event::Malformed { reason: "unterminated frame exceeds buffer limit", .. }
    )));
}

// ---------------------------------------------------------------- RX fields

fn one(model: &'static ModelSpec, ltvs: &str) -> Vec<Event> {
    codec(model).feed(&dd_frame(&hex(ltvs), true))
}

#[test]
fn eq_single_and_double_byte_formats() {
    // test_i7_protocol.py: single 00 → HIFI (1), double 00 00 → POP (0).
    assert_eq!(one(&I7, "02 2a 00"), vec![Event::EqPreset(1)]);
    assert_eq!(one(&I7, "02 2a 01"), vec![Event::EqPreset(0)]);
    assert_eq!(one(&I7, "02 2a 02"), vec![Event::EqPreset(2)]);
    assert_eq!(one(&I7, "02 2a 04"), vec![Event::EqPreset(4)]);
    assert_eq!(
        one(&I7, "03 2a 00 00"),
        vec![Event::EqPreset(0), Event::Unknown { key: vec![0x2a], raw: hex("032a0000") }]
    );
    // FIRST ANGEL game EQ passes through unswapped: A0 = 160.
    assert_eq!(one(&FIRST_ANGEL, "02 2a a0"), vec![Event::EqPreset(160)]);
    assert!(matches!(one(&I7, "01 2a")[0], Event::Malformed { .. }));
}

#[test]
fn eq_bass_boost_two_byte_format() {
    // `2A 05 n`: level n (wire) → UI segment n+1.
    assert_eq!(one(&OPENFEEL_MK2, "03 2a 05 02"), vec![Event::EqPreset(5), Event::BassBoost(3)]);
    // Models without EQ preset 5 only report the level.
    assert_eq!(one(&CORAL, "03 2a 05 00"), vec![Event::BassBoost(1)]);
}

#[test]
fn custom_eq_is_sign_magnitude() {
    // test_i7_protocol.py: 86 81 00 01 80 → -6 -1 0 1 0 (80 is negative zero).
    assert_eq!(one(&I7, "06 3e 86 81 00 01 80"), vec![Event::CustomEq(vec![-6, -1, 0, 1, 0])]);
    // The doc example read back.
    assert_eq!(
        one(&I7, "0b 3e 86 83 81 00 01 02 03 04 05 06"),
        vec![Event::CustomEq(vec![-6, -3, -1, 0, 1, 2, 3, 4, 5, 6])]
    );
}

#[test]
fn battery_flags_ff_and_case_validity() {
    // e4 32 50: left 100 in case, right 50, case 80 — test_i7_protocol.py.
    let ev = one(&I7, "04 0c e4 32 50");
    assert_eq!(
        ev,
        vec![Event::Battery {
            left: Some(BatteryCell {
                raw: 0xe4,
                percent: Some(100),
                charging: None,
                in_case: Some(true)
            }),
            right: Some(BatteryCell {
                raw: 0x32,
                percent: Some(50),
                charging: None,
                in_case: Some(false)
            }),
            case: Some(BatteryCell { raw: 0x50, percent: Some(80), charging: None, in_case: None }),
        }]
    );
    // ff 32 50: left FF is invalid and no earbud is in the case → case not current.
    assert_eq!(
        one(&I7, "04 0c ff 32 50"),
        vec![Event::Battery {
            left: Some(BatteryCell { raw: 0xff, percent: None, charging: None, in_case: None }),
            right: Some(BatteryCell {
                raw: 0x32,
                percent: Some(50),
                charging: None,
                in_case: Some(false)
            }),
            case: Some(BatteryCell { raw: 0x50, percent: None, charging: None, in_case: None }),
        }]
    );
    // Values above 100 are unavailable.
    let Event::Battery { left, .. } = &one(&I7, "04 0c 65 00 00")[0] else { panic!() };
    assert_eq!(left.unwrap().percent, None);
}

#[test]
fn battery_layout_follows_model_slots() {
    // Single-unit models report through the case byte only.
    assert_eq!(
        one(&SWIFT2, "04 0c 00 00 55"),
        vec![Event::Battery {
            left: None,
            right: None,
            case: Some(BatteryCell { raw: 0x55, percent: Some(85), charging: None, in_case: None }),
        }]
    );
    // Jasmine shows left/right only.
    let Event::Battery { left, right, case } = &one(&JASMINE, "04 0c 10 11 12")[0] else {
        panic!()
    };
    assert!(left.is_some() && right.is_some() && case.is_none());
    // Short records are malformed.
    assert!(matches!(one(&I7, "03 0c 01 02")[0], Event::Malformed { .. }));
}

#[test]
fn firmware_display_concatenates_decimal_digits() {
    // test_i7_protocol.py: 01 05 02 → "152"; i7 thresholds compare "304".
    assert_eq!(
        one(&I7, "04 0d 01 05 02"),
        vec![Event::Firmware { raw: hex("010502"), display: "152".into() }]
    );
    assert_eq!(
        one(&I7, "04 0d 03 00 04"),
        vec![Event::Firmware { raw: hex("030004"), display: "304".into() }]
    );
    // Each byte is read as its hex text in decimal: 0x12 → 12.
    assert_eq!(
        one(&I7, "04 0d 01 12 03"),
        vec![Event::Firmware { raw: hex("011203"), display: "1123".into() }]
    );
    // 0x0A fails RoseLink's int.parse.
    assert!(matches!(one(&I7, "04 0d 01 0a 02")[0], Event::Malformed { .. }));
}

#[test]
fn polarity_of_switches() {
    assert_eq!(one(&I7, "02 07 00"), vec![Event::TouchEnabled(true)]);
    assert_eq!(one(&I7, "02 07 01"), vec![Event::TouchEnabled(false)]);
    assert_eq!(one(&I7, "02 08 00"), vec![Event::EarDetection(true)]);
    assert_eq!(one(&I7, "02 08 01"), vec![Event::EarDetection(false)]);
    assert_eq!(one(&I7, "02 0e 01"), vec![Event::GameMode(true)]);
    assert_eq!(one(&I7, "02 0e 00"), vec![Event::GameMode(false)]);
    assert_eq!(one(&I7, "02 32 01"), vec![Event::Multipoint(true)]);
    assert_eq!(one(&I7, "02 32 00"), vec![Event::Multipoint(false)]);
    // Out-of-range value: kept, not applied. Wrong length: malformed.
    assert_eq!(one(&I7, "02 07 02"), vec![Event::Unknown { key: vec![7], raw: hex("020702") }]);
    assert!(matches!(one(&I7, "03 07 00 00")[0], Event::Malformed { .. }));
}

#[test]
fn spatial_audio_and_ear_adaptive_replies() {
    // RoseLink 3.8.7 `RsCommonV2Receiver._handleSpatialAudio` / `Mode` /
    // `MusicMode` / `_handleEarAdaptiveMode`: the same bytes the setters send.
    assert_eq!(one(&ASTROX, "02 33 01"), vec![Event::SpatialAudio(true)]);
    assert_eq!(one(&ASTROX, "02 33 00"), vec![Event::SpatialAudio(false)]);
    assert_eq!(one(&ASTROX, "02 3a 01"), vec![Event::EarAdaptive(true)]);
    assert_eq!(one(&ASTROX, "02 3a 00"), vec![Event::EarAdaptive(false)]);
    for (wire, mode) in
        [(0, SpatialMode::Off), (1, SpatialMode::HeadTracking), (2, SpatialMode::Fixed)]
    {
        assert_eq!(one(&ASTROX, &format!("02 38 {wire:02x}")), vec![Event::SpatialMode(mode)]);
    }
    for (wire, content) in [
        (0, SpatialContent::Tv),
        (1, SpatialContent::Music),
        (2, SpatialContent::Movie),
        (3, SpatialContent::Game),
    ] {
        assert_eq!(
            one(&ASTROX, &format!("02 3d {wire:02x}")),
            vec![Event::SpatialContent(content)]
        );
    }
    // RoseLink skips other values; they stay Unknown. Wrong length: malformed.
    assert_eq!(
        one(&ASTROX, "02 33 02"),
        vec![Event::Unknown { key: vec![0x33], raw: hex("023302") }]
    );
    assert_eq!(
        one(&ASTROX, "02 38 03"),
        vec![Event::Unknown { key: vec![0x38], raw: hex("023803") }]
    );
    assert_eq!(
        one(&ASTROX, "02 3d 04"),
        vec![Event::Unknown { key: vec![0x3d], raw: hex("023d04") }]
    );
    assert!(matches!(one(&ASTROX, "03 3a 01 00")[0], Event::Malformed { .. }));
}

#[test]
fn noise_modes_levels_and_decimal_parse_quirk() {
    for (wire, mode) in [
        (1, NoiseMode::Anc),
        (2, NoiseMode::Normal),
        (3, NoiseMode::Transparency),
        (4, NoiseMode::Wind),
        (5, NoiseMode::AutoAnc),
        (6, NoiseMode::DeepAnc),
        (7, NoiseMode::DynamicAnc),
    ] {
        assert_eq!(one(&I7, &format!("02 09 {wire:02x}")), vec![Event::NoiseMode(mode)]);
    }
    assert!(matches!(one(&I7, "02 09 08")[0], Event::Unknown { .. }));
    assert_eq!(one(&I7, "02 2c 03"), vec![Event::AncLevel(3)]);
    assert_eq!(one(&I7, "02 2d 05"), vec![Event::TransparencyLevel(5)]);
    assert_eq!(one(&I7, "02 2e 00"), vec![Event::PromptVolume(0)]);
    assert_eq!(one(&I7, "02 2b 03"), vec![Event::AudioMode(3)]);
    // test_i7_protocol.py: 2B 0A fails RoseLink's decimal parse; we keep the record.
    assert_eq!(one(&I7, "02 2b 0a"), vec![Event::Unknown { key: vec![0x2b], raw: hex("022b0a") }]);
    assert_eq!(one(&I7, "02 31 00"), vec![Event::PromptLanguage(PromptLanguage::Chinese)]);
    assert_eq!(one(&I7, "02 31 01"), vec![Event::PromptLanguage(PromptLanguage::English)]);
}

#[test]
fn speakfree_audio_mode_override() {
    for ok in [0u8, 1, 4, 5, 6] {
        assert_eq!(one(&SPEAKFREE, &format!("02 2b {ok:02x}")), vec![Event::AudioMode(ok)]);
    }
    assert_eq!(
        one(&SPEAKFREE, "02 2b 02"),
        vec![Event::Unknown { key: vec![0x2b], raw: hex("022b02") }]
    );
    // Other models do not filter.
    assert_eq!(one(&I7, "02 2b 02"), vec![Event::AudioMode(2)]);
}

#[test]
fn find_events_are_partial_updates() {
    let find = |b: u8| one(&I7, &format!("02 2f {b:02x}"));
    let ev = |l, r| vec![Event::FindStatus { left: l, right: r }];
    assert_eq!(find(1), ev(Some(true), None));
    assert_eq!(find(2), ev(None, Some(true)));
    assert_eq!(find(3), ev(Some(true), Some(true)));
    assert_eq!(find(4), ev(Some(false), Some(false)));
    assert_eq!(find(5), ev(Some(false), None));
    assert_eq!(find(6), ev(None, Some(false)));
    assert!(matches!(find(7)[0], Event::Unknown { .. }));
}

#[test]
fn anc_cycle_gain_and_hearing_protection() {
    // Wire order ANC, wind, normal, transparency.
    assert_eq!(
        one(&I7, "05 36 01 00 01 01"),
        vec![Event::AncCycle(vec![NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency])]
    );
    assert_eq!(one(&I7, "05 36 00 01 00 00"), vec![Event::AncCycle(vec![NoiseMode::Wind])]);
    assert!(matches!(one(&I7, "05 36 02 00 00 00")[0], Event::Unknown { .. }));
    assert!(matches!(one(&I7, "04 36 01 00 00")[0], Event::Malformed { .. }));
    assert_eq!(one(&I7, "02 45 02"), vec![Event::GainLevel(2)]);
    assert!(matches!(one(&I7, "02 45 03")[0], Event::Unknown { .. }));
    assert_eq!(one(&I7, "02 46 06"), vec![Event::HearingProtection(6)]);
    assert!(matches!(one(&I7, "02 46 07")[0], Event::Unknown { .. }));
}

#[test]
fn touch_pairs_are_collected_in_slot_order() {
    // test_i7_protocol.py: 01 08 / 02 01 / 03 03 / 04 04 / 11 05 / 12 06 / 13 07 / 14 00
    // (L = 1 + 16 = 0x11), shuffled to show order independence.
    let ev = one(&I7, "11 01  14 00  13 07  01 08  02 01  03 03  04 04  11 05  12 06");
    let l = |g| TouchSlot { side: Side::Left, gesture: g };
    let r = |g| TouchSlot { side: Side::Right, gesture: g };
    assert_eq!(
        ev,
        vec![Event::TouchActions(vec![
            (l(Gesture::Single), 8),
            (l(Gesture::Double), 1),
            (l(Gesture::Triple), 3),
            (l(Gesture::Long), 4),
            (r(Gesture::Single), 5),
            (r(Gesture::Double), 6),
            (r(Gesture::Triple), 7),
            (r(Gesture::Long), 0),
        ])]
    );
    // A repeated id: the later pair wins (python `keys` policy).
    let ev = one(&I7, "05 01 01 00 01 02");
    assert_eq!(ev, vec![Event::TouchActions(vec![(l(Gesture::Single), 2)])]);
    // Unpaired bytes.
    assert!(matches!(one(&I7, "04 01 01 00 02")[0], Event::Malformed { .. }));
    // Unknown action values are preserved, not mapped to "none".
    assert_eq!(
        one(&I7, "03 01 01 63"),
        vec![Event::TouchActions(vec![(l(Gesture::Single), 0x63)])]
    );
    // An id outside the eight slots is kept as Unknown.
    assert_eq!(
        one(&I7, "05 01 01 01 21 05"),
        vec![
            Event::Unknown { key: vec![1, 0x21], raw: vec![0x21, 0x05] },
            Event::TouchActions(vec![(l(Gesture::Single), 1)]),
        ]
    );
}

#[test]
fn unlisted_tags_are_kept_as_unknown() {
    // 34: MAC pair (no semantic event), 35: time sync, FE: ignored by RoseLink,
    // 99: not a tag at all.
    for (ltv, tag) in [
        ("0d 34 01 02 03 04 05 06 11 12 13 14 15 16", 0x34u8),
        ("01 35", 0x35),
        ("02 fe 01", 0xfe),
        ("03 99 aa dd", 0x99),
    ] {
        let raw = hex(ltv);
        assert_eq!(one(&I7, ltv), vec![Event::Unknown { key: vec![tag], raw }], "{ltv}");
    }
}

#[test]
fn multi_record_frame_keeps_wire_order_and_continues_past_unknown() {
    let ev = one(&I7, "02 09 02  02 99 00  04 0d 01 05 02  02 0e 01");
    assert_eq!(
        ev,
        vec![
            Event::NoiseMode(NoiseMode::Normal),
            Event::Unknown { key: vec![0x99], raw: hex("029900") },
            Event::Firmware { raw: hex("010502"), display: "152".into() },
            Event::GameMode(true),
        ]
    );
}

#[test]
fn truncated_ltv_chain_rejects_the_whole_frame() {
    // L = 5 but only 2 value bytes before CS: the frame is invalid, nothing is
    // half-applied.
    let mut c = codec(&I7);
    let bad = dd_frame(&hex("02 09 01 05 2c 03"), true);
    let events = c.feed(&bad);
    assert!(events.iter().all(|e| !matches!(e, Event::NoiseMode(_) | Event::AncLevel(_))));
}

static SPEAKFEEL2: ModelSpec = ModelSpec {
    id: "SPEAKFEEL2",
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[C::BassBoost, C::IndependentMic],
    bass_boost_levels: &[1, 2],
    ..BASE
};

// ------------------------------------------------- spatial / ear / tap / mic / time

#[test]
fn astrox_spatial_ear_adaptive_and_tap_frames() {
    use Command::*;
    // Wire bytes from docs/models/astro-x-protocol.md and
    // analysis/i7_sender_commands.json (33/38/3A/3B/3D); frames packed at seq 0.
    let right_triple = slot(Side::Right, Gesture::Triple);
    let left_double = slot(Side::Left, Gesture::Double);
    let cases: Vec<(Command, &str)> = vec![
        (SetSpatialAudio(true), "ff0002330135aa"),
        (SetSpatialMode(SpatialMode::Off), "ff0002380039aa"),
        (SetSpatialMode(SpatialMode::HeadTracking), "ff000238013aaa"),
        (SetSpatialMode(SpatialMode::Fixed), "ff000238023baa"),
        (SetSpatialContent(SpatialContent::Tv), "ff00023d003eaa"),
        (SetSpatialContent(SpatialContent::Music), "ff00023d013faa"),
        (SetSpatialContent(SpatialContent::Movie), "ff00023d0240aa"),
        (SetSpatialContent(SpatialContent::Game), "ff00023d0341aa"),
        (SetEarAdaptive(true), "ff00023a013caa"),
        (SetEarAdaptive(false), "ff00023a003baa"),
        (SetTapEnabled(true), "ff00023b013daa"),
        (SetTapEnabled(false), "ff00023b003caa"),
        (SetTapAction { slot: left_double, action: 1 }, "ff00033c020141aa"),
        (SetTapAction { slot: right_triple, action: 4 }, "ff00033c130455aa"),
    ];
    for (command, expected) in cases {
        let mut c = codec(&ASTROX);
        assert_eq!(first(c.encode(&command)), hex(expected), "{command:?}");
    }
}

#[test]
fn tap_accepts_only_double_and_triple_and_model_actions() {
    let mut c = codec(&ASTROX);
    for gesture in [Gesture::Single, Gesture::Long] {
        assert!(matches!(
            c.encode(&Command::SetTapAction { slot: slot(Side::Left, gesture), action: 1 }),
            Err(EncodeError::InvalidValue(_))
        ));
    }
    assert!(matches!(
        c.encode(&Command::SetTapAction { slot: slot(Side::Left, Gesture::Double), action: 8 }),
        Err(EncodeError::InvalidValue(_))
    ));
    assert_eq!(c.encode(&Command::SetTapEnabled(true)).unwrap()[0][1], 0);
    // I7 has no tap control.
    assert_eq!(
        codec(&I7).encode(&Command::SetTapEnabled(true)),
        Err(EncodeError::NotOffered(C::TapControl))
    );
}

#[test]
fn time_sync_matches_documented_body_and_is_gated() {
    use crate::LocalTime;
    // astro-x-protocol.md: 2026-11-20 09:05:08 → BODY 35 14 1a 0b 14 09 05 08.
    let t = LocalTime { year: 2026, month: 11, day: 20, hour: 9, minute: 5, second: 8 };
    assert_eq!(
        first(codec(&ASTROX).encode(&Command::SyncTime(t))),
        hex("ff000835141a0b140905089faa")
    );
    assert_eq!(codec(&I7).encode(&Command::SyncTime(t)), Err(EncodeError::NotOffered(C::TimeSync)));
    for bad in [
        LocalTime { month: 13, ..t },
        LocalTime { month: 0, ..t },
        LocalTime { day: 0, ..t },
        LocalTime { hour: 24, ..t },
        LocalTime { minute: 60, ..t },
        LocalTime { second: 60, ..t },
        LocalTime { year: 30000, ..t },
    ] {
        let mut c = codec(&ASTROX);
        assert!(matches!(c.encode(&Command::SyncTime(bad)), Err(EncodeError::InvalidValue(_))));
        assert_eq!(c.encode(&Command::SetEarAdaptive(true)).unwrap()[0][1], 0);
    }
}

#[test]
fn independent_mic_frames_and_bass_levels_from_spec() {
    // analysis/i7_sender_commands.json: 49 00 01 / 49 01 01 at seq 0.
    let mut c = codec(&SPEAKFEEL2);
    assert_eq!(first(c.encode(&Command::SetIndependentMicActive(true))), hex("ff00034900014caa"));
    assert_eq!(
        first(codec(&SPEAKFEEL2).encode(&Command::SetIndependentMicMode(true))),
        hex("ff00034901014daa")
    );
    assert_eq!(first(c.encode(&Command::SetIndependentMicActive(false)))[5], 0);
    // SpeakFeel 2 draws two bass segments (2A 05 00/01).
    assert_eq!(first(c.encode(&Command::SetBassBoost(2)))[5], 1);
    assert!(matches!(c.encode(&Command::SetBassBoost(3)), Err(EncodeError::InvalidValue(_))));
    // A model without any bass levels does not offer the control.
    assert_eq!(
        codec(&I7).encode(&Command::SetBassBoost(1)),
        Err(EncodeError::NotOffered(C::BassBoost))
    );
}

static ONE_SLOT: ModelSpec = ModelSpec {
    id: "ONE_SLOT",
    capabilities: &[C::TouchActions],
    touch_slots: &[slot(Side::Left, Gesture::Single)],
    touch_actions: options![("none", 0), ("play-pause", 1)],
    ..BASE
};

#[test]
fn touch_slots_are_validated_against_the_model() {
    let mut c = codec(&ONE_SLOT);
    assert!(
        c.encode(&Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 1 })
            .is_ok()
    );
    assert!(matches!(
        c.encode(&Command::SetTouchAction { slot: slot(Side::Right, Gesture::Single), action: 1 }),
        Err(EncodeError::InvalidValue(_))
    ));
}

#[test]
fn tap_enabled_and_tap_bindings_rx() {
    assert_eq!(one(&ASTROX, "02 3b 01"), vec![Event::TapEnabled(true)]);
    assert_eq!(one(&ASTROX, "02 3b 00"), vec![Event::TapEnabled(false)]);
    assert!(matches!(one(&ASTROX, "02 3b 02")[0], Event::Unknown { .. }));
    // 02/03 left double/triple, 12/13 right; shuffled input comes out in slot order.
    assert_eq!(
        one(&ASTROX, "09 3c 13 04 02 01 12 03 03 02"),
        vec![Event::TapActions(vec![
            (slot(Side::Left, Gesture::Double), 1),
            (slot(Side::Left, Gesture::Triple), 2),
            (slot(Side::Right, Gesture::Double), 3),
            (slot(Side::Right, Gesture::Triple), 4),
        ])]
    );
    // Single-tap ids are not tap slots.
    assert!(matches!(one(&ASTROX, "03 3c 01 00")[0], Event::Unknown { .. }));
    assert!(matches!(one(&ASTROX, "04 3c 02 00 03")[0], Event::Malformed { .. }));
}

#[test]
fn independent_mic_snapshot_rx() {
    // analysis/v2-spatial-and-microphone.md: two bytes = (active, mode); mode is
    // read back as off while not active.
    assert_eq!(
        one(&SPEAKFEEL2, "03 49 01 01"),
        vec![Event::IndependentMicActive(true), Event::IndependentMicMode(true)]
    );
    assert_eq!(
        one(&SPEAKFEEL2, "03 49 01 00"),
        vec![Event::IndependentMicActive(true), Event::IndependentMicMode(false)]
    );
    assert_eq!(
        one(&SPEAKFEEL2, "03 49 00 01"),
        vec![Event::IndependentMicActive(false), Event::IndependentMicMode(false)]
    );
    // Four- and six-byte 49 records are extended firmware data.
    assert!(matches!(one(&SPEAKFEEL2, "05 49 01 02 03 04")[0], Event::Unknown { .. }));
    assert!(matches!(one(&SPEAKFEEL2, "04 49 01 02 03")[0], Event::Malformed { .. }));
    assert!(matches!(one(&SPEAKFEEL2, "03 49 02 01")[0], Event::Unknown { .. }));
}
