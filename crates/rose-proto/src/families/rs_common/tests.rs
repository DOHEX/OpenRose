//! Vectors come from the research repository (`~/Projects/rose_reverse`):
//! `analysis/rs_common_sender_commands.json` (TX frames, init sequences),
//! `analysis/rs_common_receiver_layouts.json` and `docs/families/rs-common.md`
//! (RX character offsets) and the per-model docs under `docs/models/`.
//! No RS Common RX capture exists, so RX frames are built from RoseLink's
//! documented character offsets; the tests assert those offsets on the hex
//! string before decoding it.

use super::codec;
use crate::adv::hex;
use crate::{
    BatteryCell, BatterySlot, Capability, Command, EarType, EncodeError, Event, Family, FindTarget,
    Gesture, ModelSpec, NoiseMode, OptionValue, PromptLanguage, Side, TouchSlot,
};

const fn opt(name: &'static str, value: u8) -> OptionValue {
    OptionValue { name, value }
}

const POP_HIFI_ROCK: &[OptionValue] = &[opt("POP", 0), opt("HIFI", 1), opt("ROCK", 2)];
const BASS_BALANCE: &[OptionValue] = &[opt("BASS", 0), opt("BALANCE", 1)];
const ACTIONS_0_5: &[OptionValue] = &[
    opt("touch-none", 0),
    opt("touch-play-pause", 1),
    opt("touch-pre-music", 2),
    opt("touch-next-music", 3),
    opt("touch-up-volume", 4),
    opt("touch-down-volume", 5),
];
/// BudsFree i: volume up/down are IntValueModel 5/6 and there is no 4.
const ACTIONS_BUDSFREE: &[OptionValue] = &[
    opt("touch-none", 0),
    opt("touch-play-pause", 1),
    opt("touch-pre-music", 2),
    opt("touch-next-music", 3),
    opt("touch-up-volume", 5),
    opt("touch-down-volume", 6),
];
/// OpenFeel 0b0a0a0b / 0b0a0a0c: the list without "none".
const ACTIONS_1_5: &[OptionValue] = &[
    opt("touch-play-pause", 1),
    opt("touch-pre-music", 2),
    opt("touch-next-music", 3),
    opt("touch-up-volume", 4),
    opt("touch-down-volume", 5),
];
const AAC_LDAC: &[OptionValue] = &[opt("aacSbc", 0), opt("ldac", 1)];
const OPENFEEL_LDAC: &[OptionValue] =
    &[opt("aacSbc", 0), opt("ldac", 1), opt("lc3", 3), opt("mulDevice", 7)];
const OPENFEEL_LHDC: &[OptionValue] =
    &[opt("aacSbc", 0), opt("lhdc", 2), opt("lc3", 3), opt("mulDevice", 7)];
const OPENFEEL_BOTH: &[OptionValue] =
    &[opt("aacSbc", 0), opt("ldac", 1), opt("lhdc", 2), opt("lc3", 3), opt("mulDevice", 7)];
const fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

const TRIPLE_SLOTS: &[TouchSlot] = &[
    slot(Side::Left, Gesture::Single),
    slot(Side::Left, Gesture::Double),
    slot(Side::Left, Gesture::Triple),
    slot(Side::Right, Gesture::Single),
    slot(Side::Right, Gesture::Double),
    slot(Side::Right, Gesture::Triple),
];
const LEFT_ONLY_SLOTS: &[TouchSlot] = &[
    slot(Side::Left, Gesture::Single),
    slot(Side::Left, Gesture::Double),
    slot(Side::Left, Gesture::Triple),
];
const SLOTS_WITH_LONG: &[TouchSlot] = &[
    slot(Side::Left, Gesture::Single),
    slot(Side::Left, Gesture::Double),
    slot(Side::Left, Gesture::Triple),
    slot(Side::Left, Gesture::Long),
    slot(Side::Right, Gesture::Single),
    slot(Side::Right, Gesture::Double),
    slot(Side::Right, Gesture::Triple),
    slot(Side::Right, Gesture::Long),
];
const SPP_UUID: &str = "0cf12d31-fac3-4553-bd80-d6832e7b3931";

const BASE: ModelSpec = ModelSpec {
    id: "RS_COMMON",
    branch: None,
    display_name: "RS-Common",
    internal_name: "RS-Common",
    family: Family::RsCommon,
    ear_type: EarType::Tws,
    prefixes: &[],
    spp_allowed: false,
    spp_uuid: None,
    battery_slots: &[BatterySlot::Left, BatterySlot::Right],
    single_battery: false,
    capabilities: &[],
    noise_modes: &[],
    anc_levels: &[],
    transparency_levels: &[],
    prompt_volume_levels: &[],
    eq_presets: &[],
    bass_boost_levels: &[],
    audio_modes: &[],
    touch_slots: TRIPLE_SLOTS,
    touch_actions: ACTIONS_0_5,
    thresholds: &[],
    init_query_ids: &[],
    seen_in: &["3.8.6"],
    audio_multipoint_coupled: false,
};

/// The generic configuration: the widest capability set of the family.
static GENERIC: ModelSpec = ModelSpec {
    battery_slots: &[BatterySlot::Left, BatterySlot::Right, BatterySlot::Case],
    capabilities: &[
        Capability::Battery,
        Capability::Firmware,
        Capability::NoiseMode,
        Capability::AncLevel,
        Capability::TransparencyLevel,
        Capability::EqPreset,
        Capability::GameMode,
        Capability::TouchEnabled,
        Capability::TouchActions,
        Capability::EarDetection,
        Capability::PromptVolume,
        Capability::PromptLanguage,
        Capability::FindDevice,
        Capability::SpatialAudio,
        Capability::AncCycle,
    ],
    noise_modes: &[NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency],
    anc_levels: &[1, 2, 3],
    transparency_levels: &[1, 2, 3],
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    eq_presets: POP_HIFI_ROCK,
    ..BASE
};

static BUDSFREE: ModelSpec = ModelSpec {
    id: "BUDSFREE",
    display_name: "BudsFree i",
    internal_name: "budsfree",
    capabilities: &[
        Capability::Battery,
        Capability::NoiseMode,
        Capability::EqPreset,
        Capability::GameMode,
        Capability::AudioMode,
        Capability::TouchEnabled,
        Capability::TouchActions,
    ],
    noise_modes: &[NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency],
    eq_presets: POP_HIFI_ROCK,
    audio_modes: AAC_LDAC,
    touch_actions: ACTIONS_BUDSFREE,
    ..BASE
};

static SWIFT: ModelSpec = ModelSpec {
    id: "SWIFT",
    display_name: "SWIFT",
    internal_name: "swift",
    ear_type: EarType::Head,
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    // The touch switch is hidden in RoseLink's SWIFT configuration.
    capabilities: &[
        Capability::Battery,
        Capability::GameMode,
        Capability::FindDevice,
        Capability::TouchActions,
    ],
    ..BASE
};

static CAMBRIAN: ModelSpec = ModelSpec {
    id: "CAMBRIAN",
    display_name: "Cambrian",
    internal_name: "cambrian",
    ear_type: EarType::Head,
    spp_allowed: true,
    spp_uuid: Some(SPP_UUID),
    battery_slots: &[BatterySlot::Case],
    single_battery: true,
    capabilities: &[
        Capability::Battery,
        Capability::NoiseMode,
        Capability::TransparencyLevel,
        Capability::EqPreset,
        Capability::GameMode,
        Capability::Multipoint,
        Capability::AudioMode,
        Capability::FindDevice,
        Capability::TouchEnabled,
        Capability::TouchActions,
        Capability::PromptVolume,
    ],
    noise_modes: &[NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency],
    transparency_levels: &[1, 2, 3],
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    eq_presets: POP_HIFI_ROCK,
    audio_modes: AAC_LDAC,
    ..BASE
};

static CAMBRIAN_S: ModelSpec = ModelSpec {
    id: "CAMBRIAN_S",
    display_name: "ROSE CAMBRIAN S",
    internal_name: "cambrian-s",
    ..CAMBRIAN
};

const OPENFEEL_CAPS: &[Capability] = &[
    Capability::Battery,
    Capability::EqPreset,
    Capability::GameMode,
    Capability::Multipoint,
    Capability::AudioMode,
    Capability::TouchEnabled,
    Capability::TouchActions,
];

/// 0b0a0a0d: LDAC + LHDC and the six-entry action list.
static OPENFEEL_D: ModelSpec = ModelSpec {
    id: "OPENFREE",
    display_name: "OpenFeel",
    internal_name: "OpenFree",
    battery_slots: &[BatterySlot::Left, BatterySlot::Right, BatterySlot::Case],
    capabilities: OPENFEEL_CAPS,
    eq_presets: BASS_BALANCE,
    audio_modes: OPENFEEL_BOTH,
    touch_actions: ACTIONS_0_5,
    ..BASE
};

/// 0b0a0a0b: LDAC, five actions.
static OPENFEEL_B: ModelSpec =
    ModelSpec { audio_modes: OPENFEEL_LDAC, touch_actions: ACTIONS_1_5, ..OPENFEEL_D };

/// 0b0a0a0c: LHDC, five actions.
static OPENFEEL_C: ModelSpec =
    ModelSpec { audio_modes: OPENFEEL_LHDC, touch_actions: ACTIONS_1_5, ..OPENFEEL_D };

const SIDE_CAPS: &[Capability] = &[
    Capability::Battery,
    Capability::GameMode,
    Capability::Multipoint,
    Capability::FindDevice,
    Capability::TouchEnabled,
    Capability::TouchActions,
    Capability::PromptVolume,
];

static OPENFUN: ModelSpec = ModelSpec {
    id: "OPENFUN",
    display_name: "OpenFun",
    internal_name: "openfun",
    spp_allowed: true,
    spp_uuid: Some(SPP_UUID),
    capabilities: SIDE_CAPS,
    prompt_volume_levels: &[1, 2, 3, 4, 5],
    ..BASE
};

static SPORTFREE: ModelSpec =
    ModelSpec { id: "SPORTFREE", display_name: "SportFeel", internal_name: "sportfree", ..OPENFUN };

const OPENLINK_CAPS: &[Capability] = &[
    Capability::Battery,
    Capability::GameMode,
    Capability::Multipoint,
    Capability::FindDevice,
    Capability::TouchEnabled,
    Capability::TouchActions,
    Capability::PromptVolume,
    Capability::GainLevel,
];

static OPENLINK: ModelSpec = ModelSpec {
    id: "OPENLINK",
    display_name: "ROSESELSA OPENLINK",
    internal_name: "openlink",
    capabilities: OPENLINK_CAPS,
    ..OPENFUN
};

fn bytes(s: &str) -> Vec<u8> {
    s.split_whitespace().map(|b| u8::from_str_radix(b, 16).expect("hex byte")).collect()
}

fn enc(model: &'static ModelSpec, command: Command) -> Result<Vec<u8>, EncodeError> {
    let mut frames = codec(model).encode(&command)?;
    assert_eq!(frames.len(), 1, "RS Common setters are single-frame");
    Ok(frames.remove(0))
}

fn ok(model: &'static ModelSpec, command: Command) -> Vec<u8> {
    enc(model, command).expect("encodes")
}

fn feed(model: &'static ModelSpec, rx: &str) -> Vec<Event> {
    codec(model).feed(&bytes(rx))
}

fn left(gesture: Gesture) -> TouchSlot {
    TouchSlot { side: Side::Left, gesture }
}

fn right(gesture: Gesture) -> TouchSlot {
    TouchSlot { side: Side::Right, gesture }
}

fn touch(slot: TouchSlot, action: u8) -> Command {
    Command::SetTouchAction { slot, action }
}

// ---------------------------------------------------------------- init / query

const GET_INFO: &str = "FF 00 0F FA 01 07 08 09 0C 0D 0E 12 2A 2B 2C 2D 2E 33 AA";

#[test]
fn shared_init_is_a_single_get_info() {
    // rs-common.md: SWIFT, OpenFun, SportFeel and RS-Common share the closure
    // that only calls getInfo.
    for model in [&SWIFT, &OPENFUN, &SPORTFREE, &GENERIC] {
        let init = codec(model).init_sequence();
        assert_eq!(init.len(), 1, "{}", model.id);
        assert_eq!(init[0].frame, bytes(GET_INFO), "{}", model.id);
        assert_eq!(init[0].delay_ms, 0);
    }
}

#[test]
fn budsfree_init_adds_the_hard_coded_ss_05_frame() {
    let init = codec(&BUDSFREE).init_sequence();
    assert_eq!(init.len(), 2);
    assert_eq!(init[0].frame, bytes(GET_INFO));
    // budsfree-i-protocol.md: BODY FA 2A 09 0C 0E 07 01 2B (8 bytes), SS = 05.
    assert_eq!(init[1].frame, bytes("FF 05 08 FA 2A 09 0C 0E 07 01 2B AA"));
    assert_eq!(init[1].frame[2] as usize, init[1].frame.len() - 4);
    assert_eq!(init[1].delay_ms, 0);
}

#[test]
fn cambrian_family_resends_get_info_after_500_ms() {
    for model in [&CAMBRIAN, &CAMBRIAN_S] {
        let init = codec(model).init_sequence();
        assert_eq!(init.len(), 2, "{}", model.id);
        assert_eq!(init[0].frame, bytes(GET_INFO));
        assert_eq!(init[0].delay_ms, 0);
        assert_eq!(init[1].frame, bytes(GET_INFO));
        assert_eq!(init[1].delay_ms, 500);
    }
}

#[test]
fn openfeel_init_adds_the_audio_query_in_every_branch() {
    for model in [&OPENFEEL_B, &OPENFEEL_C, &OPENFEEL_D] {
        let init = codec(model).init_sequence();
        assert_eq!(init.len(), 2);
        assert_eq!(init[0].frame, bytes(GET_INFO));
        assert_eq!(init[1].frame, bytes("FF 00 02 FA 2B AA"));
        assert_eq!(init[1].delay_ms, 0);
    }
}

#[test]
fn openlink_init_adds_the_gain_query() {
    // RoseLink 3.8.7 `OpenlinkDeviceConfig.sendInitCommands`.
    let init = codec(&OPENLINK).init_sequence();
    assert_eq!(init.len(), 2);
    assert_eq!(init[0].frame, bytes(GET_INFO));
    assert_eq!(init[1].frame, bytes("FF 00 02 FA 45 AA"));
    assert_eq!(init[1].delay_ms, 0);
}

#[test]
fn openlink_gain_level() {
    assert_eq!(ok(&OPENLINK, Command::SetGainLevel(0)), bytes("FF 00 02 45 00 AA"));
    assert_eq!(ok(&OPENLINK, Command::SetGainLevel(2)), bytes("FF 00 02 45 02 AA"));
    assert_eq!(
        enc(&OPENLINK, Command::SetGainLevel(3)),
        Err(EncodeError::InvalidValue("gain level (0..=2)"))
    );
    assert_eq!(
        enc(&OPENFUN, Command::SetGainLevel(1)),
        Err(EncodeError::NotOffered(Capability::GainLevel))
    );
    assert_eq!(
        codec(&OPENLINK).query(&[Capability::GainLevel]).unwrap(),
        vec![bytes("FF 00 02 FA 45 AA")]
    );
    assert_eq!(feed(&OPENLINK, "DD 05 02 45 01 AA"), vec![Event::GainLevel(1)]);
    assert_eq!(
        feed(&OPENLINK, "DD 05 02 45 03 AA"),
        vec![Event::Unknown { key: vec![0x45], raw: bytes("DD 05 02 45 03 AA") }]
    );
}

#[test]
fn init_does_not_consume_state() {
    let mut c = codec(&BUDSFREE);
    assert_eq!(c.init_sequence(), c.init_sequence());
}

#[test]
fn transport_uses_the_default_fe_f1_f2_endpoints() {
    let t = codec(&OPENFUN).transport();
    assert_eq!(t.service, "000000fe-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write, "000000f1-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.notify, "000000f2-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write_gap_ms, 100);
    assert_eq!(t.spp_uuid, Some(SPP_UUID));
}

#[test]
fn spp_uuid_is_hidden_when_the_model_forbids_spp() {
    // RS-Common carries the UUID although sppSupport="false".
    assert_eq!(codec(&GENERIC_WITH_SPP_UUID).transport().spp_uuid, None);
    assert_eq!(codec(&BUDSFREE).transport().spp_uuid, None);
}

#[test]
fn query_batches_ids_into_one_frame() {
    let mut c = codec(&GENERIC);
    assert_eq!(
        c.query(&[Capability::Battery, Capability::Firmware]).unwrap(),
        vec![bytes("FF 00 03 FA 0C 0D AA")]
    );
    // Order is preserved, duplicates are dropped.
    assert_eq!(
        c.query(&[Capability::EqPreset, Capability::NoiseMode, Capability::EqPreset]).unwrap(),
        vec![bytes("FF 00 03 FA 2A 09 AA")]
    );
    assert_eq!(c.query(&[Capability::PromptLanguage]).unwrap(), vec![bytes("FF 00 02 FA 31 AA")]);
}

#[test]
fn audio_mode_and_multipoint_share_the_2b_query() {
    let mut c = codec(&CAMBRIAN);
    assert_eq!(
        c.query(&[Capability::AudioMode, Capability::Multipoint]).unwrap(),
        vec![bytes("FF 00 02 FA 2B AA")]
    );
}

#[test]
fn query_rejects_what_the_model_does_not_offer_or_cannot_read_back() {
    let mut c = codec(&SWIFT);
    assert_eq!(
        c.query(&[Capability::Battery, Capability::NoiseMode]),
        Err(EncodeError::NotOffered(Capability::NoiseMode))
    );
    assert!(matches!(c.query(&[Capability::FindDevice]), Err(EncodeError::NoEncoding(_))));
    assert_eq!(c.query(&[]).unwrap(), Vec::<Vec<u8>>::new());
}

// -------------------------------------------------------------------- setters

#[test]
fn noise_modes_match_the_catalog() {
    // RoseLink 3.8.7 setNoiseModeAnc/Normal/Trans/Wind.
    let table = [
        (NoiseMode::Normal, "FF 00 02 09 02 AA"),
        (NoiseMode::Anc, "FF 00 02 09 01 AA"),
        (NoiseMode::Transparency, "FF 00 02 09 03 AA"),
        (NoiseMode::Wind, "FF 00 02 09 04 AA"),
    ];
    for (mode, frame) in table {
        assert_eq!(ok(&CAMBRIAN, Command::SetNoiseMode(mode)), bytes(frame));
    }
}

#[test]
fn noise_mode_must_be_in_the_model_list_and_in_the_family() {
    // BudsFree has no wind mode.
    assert_eq!(
        enc(&BUDSFREE, Command::SetNoiseMode(NoiseMode::Wind)),
        Err(EncodeError::InvalidValue("noise mode not offered by model"))
    );
    assert!(matches!(
        enc(&GENERIC, Command::SetNoiseMode(NoiseMode::AutoAnc)),
        Err(EncodeError::InvalidValue(_))
    ));
    assert_eq!(
        enc(&SWIFT, Command::SetNoiseMode(NoiseMode::Anc)),
        Err(EncodeError::NotOffered(Capability::NoiseMode))
    );
}

#[test]
fn eq_app_values_map_to_the_swapped_wire_bytes() {
    // POP = 2A 01, HIFI = 2A 00, ROCK = 2A 02 (setEqPop / setEqHifi / setEqRock).
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(0)), bytes("FF 00 02 2A 01 AA"));
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(1)), bytes("FF 00 02 2A 00 AA"));
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(2)), bytes("FF 00 02 2A 02 AA"));
    // OpenFeel: BASS(0) calls setEqPop, BALANCE(1) calls setEqHifi.
    assert_eq!(ok(&OPENFEEL_D, Command::SetEqPreset(0)), bytes("FF 00 02 2A 01 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetEqPreset(1)), bytes("FF 00 02 2A 00 AA"));
    assert_eq!(
        enc(&OPENFEEL_D, Command::SetEqPreset(2)),
        Err(EncodeError::InvalidValue("EQ preset not offered by model"))
    );
}

#[test]
fn game_mode_is_0e_and_touch_switch_is_07() {
    // Issue #18: SportFeel took `0E 02` as game mode off.
    assert_eq!(ok(&CAMBRIAN, Command::SetGameMode(true)), bytes("FF 00 02 0E 01 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetGameMode(false)), bytes("FF 00 02 0E 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetTouchEnabled(true)), bytes("FF 00 02 07 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetTouchEnabled(false)), bytes("FF 00 02 07 01 AA"));
}

#[test]
fn touch_switch_is_not_offered_on_swift() {
    assert_eq!(
        enc(&SWIFT, Command::SetTouchEnabled(false)),
        Err(EncodeError::NotOffered(Capability::TouchEnabled))
    );
}

#[test]
fn multipoint_off_is_the_aac_sbc_frame() {
    assert_eq!(ok(&OPENFUN, Command::SetMultipoint(true)), bytes("FF 00 02 2B 04 AA"));
    assert_eq!(ok(&OPENFUN, Command::SetMultipoint(false)), bytes("FF 00 02 2B 00 AA"));
    assert_eq!(
        enc(&BUDSFREE, Command::SetMultipoint(true)),
        Err(EncodeError::NotOffered(Capability::Multipoint))
    );
}

#[test]
fn audio_modes_map_app_values_to_wire_bytes() {
    assert_eq!(ok(&CAMBRIAN, Command::SetAudioMode(0)), bytes("FF 00 02 2B 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetAudioMode(1)), bytes("FF 00 02 2B 01 AA"));
    // OpenFeel 0b0a0a0d: aacSbc, ldac, lhdc, lc3, mulDevice(7).
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(2)), bytes("FF 00 02 2B 02 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(3)), bytes("FF 00 02 2B 03 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(7)), bytes("FF 00 02 2B 04 AA"));
}

#[test]
fn openfeel_branches_offer_different_audio_modes() {
    // 0b0a0a0b has LDAC but not LHDC; 0b0a0a0c is the other way round.
    assert!(enc(&OPENFEEL_B, Command::SetAudioMode(1)).is_ok());
    assert_eq!(
        enc(&OPENFEEL_B, Command::SetAudioMode(2)),
        Err(EncodeError::InvalidValue("audio mode not offered by model"))
    );
    assert!(enc(&OPENFEEL_C, Command::SetAudioMode(2)).is_ok());
    assert_eq!(
        enc(&OPENFEEL_C, Command::SetAudioMode(1)),
        Err(EncodeError::InvalidValue("audio mode not offered by model"))
    );
    assert_eq!(
        enc(&CAMBRIAN, Command::SetAudioMode(7)),
        Err(EncodeError::InvalidValue("audio mode not offered by model"))
    );
}

#[test]
fn touch_actions_use_the_slot_catalog() {
    // Catalog example `ff 00 03 01 01 01 aa`.
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Single), 1)), bytes("FF 00 03 01 01 01 AA"));
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Double), 2)), bytes("FF 00 03 01 02 02 AA"));
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Triple), 3)), bytes("FF 00 03 01 03 03 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Single), 4)), bytes("FF 00 03 01 11 04 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Double), 5)), bytes("FF 00 03 01 12 05 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Triple), 0)), bytes("FF 00 03 01 13 00 AA"));
}

#[test]
fn touch_long_press_uses_slot_04_and_14_when_a_model_offers_it() {
    // Catalog example `ff 00 03 01 14 01 aa`; no current model lists Long.
    let with_long = &SPORTFREE_WITH_LONG;
    assert_eq!(ok(with_long, touch(right(Gesture::Long), 1)), bytes("FF 00 03 01 14 01 AA"));
    assert_eq!(ok(with_long, touch(left(Gesture::Long), 1)), bytes("FF 00 03 01 04 01 AA"));
    assert_eq!(
        enc(&SPORTFREE, touch(left(Gesture::Long), 1)),
        Err(EncodeError::InvalidValue("touch slot not offered by model"))
    );
}

#[test]
fn touch_actions_are_checked_against_the_model_list() {
    // BudsFree: volume up/down are 5/6 on the wire, 4 does not exist.
    assert_eq!(ok(&BUDSFREE, touch(left(Gesture::Single), 5)), bytes("FF 00 03 01 01 05 AA"));
    assert_eq!(ok(&BUDSFREE, touch(left(Gesture::Single), 6)), bytes("FF 00 03 01 01 06 AA"));
    assert_eq!(
        enc(&BUDSFREE, touch(left(Gesture::Single), 4)),
        Err(EncodeError::InvalidValue("touch action not offered by model"))
    );
    // OpenFeel 0b0a0a0b has no "none" entry; 0b0a0a0d does.
    assert!(enc(&OPENFEEL_B, touch(left(Gesture::Single), 0)).is_err());
    assert!(enc(&OPENFEEL_D, touch(left(Gesture::Single), 0)).is_ok());
}

#[test]
fn two_digit_touch_actions_are_rejected_instead_of_breaking_the_frame() {
    let wide = &SPORTFREE_WIDE_ACTION;
    assert_eq!(
        enc(wide, touch(left(Gesture::Single), 10)),
        Err(EncodeError::InvalidValue("touch action needs more than one digit"))
    );
}

#[test]
fn levels_are_sent_as_the_ui_value() {
    assert_eq!(ok(&GENERIC, Command::SetAncLevel(1)), bytes("FF 00 02 2C 01 AA"));
    assert_eq!(ok(&GENERIC, Command::SetAncLevel(3)), bytes("FF 00 02 2C 03 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetTransparencyLevel(2)), bytes("FF 00 02 2D 02 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetPromptVolume(1)), bytes("FF 00 02 2E 01 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetPromptVolume(5)), bytes("FF 00 02 2E 05 AA"));
}

#[test]
fn levels_outside_the_model_list_are_invalid() {
    assert!(matches!(
        enc(&CAMBRIAN, Command::SetPromptVolume(0)),
        Err(EncodeError::InvalidValue(_))
    ));
    assert!(matches!(
        enc(&CAMBRIAN, Command::SetPromptVolume(6)),
        Err(EncodeError::InvalidValue(_))
    ));
    // Cambrian's transparency control has three levels.
    assert!(matches!(
        enc(&CAMBRIAN, Command::SetTransparencyLevel(4)),
        Err(EncodeError::InvalidValue(_))
    ));
    // Cambrian exposes no ANC level.
    assert_eq!(
        enc(&CAMBRIAN, Command::SetAncLevel(1)),
        Err(EncodeError::NotOffered(Capability::AncLevel))
    );
}

#[test]
fn find_device_targets() {
    // 2F 01 left, 02 right, 03 both, 04 off.
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Left)), bytes("FF 00 02 2F 01 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Right)), bytes("FF 00 02 2F 02 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Both)), bytes("FF 00 02 2F 03 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Stop)), bytes("FF 00 02 2F 04 AA"));
}

#[test]
fn cambrian_s_finds_the_whole_device_only() {
    assert_eq!(ok(&CAMBRIAN_S, Command::FindDevice(FindTarget::Both)), bytes("FF 00 02 2F 03 AA"));
    assert_eq!(ok(&CAMBRIAN_S, Command::FindDevice(FindTarget::Stop)), bytes("FF 00 02 2F 04 AA"));
    assert!(matches!(
        enc(&CAMBRIAN_S, Command::FindDevice(FindTarget::Left)),
        Err(EncodeError::InvalidValue(_))
    ));
    // Plain Cambrian lists left/right too.
    assert!(enc(&CAMBRIAN, Command::FindDevice(FindTarget::Left)).is_ok());
}

#[test]
fn ear_detection_and_language() {
    assert_eq!(ok(&GENERIC, Command::SetEarDetection(true)), bytes("FF 00 02 08 00 AA"));
    assert_eq!(ok(&GENERIC, Command::SetEarDetection(false)), bytes("FF 00 02 08 01 AA"));
    assert_eq!(
        ok(&GENERIC, Command::SetPromptLanguage(PromptLanguage::Chinese)),
        bytes("FF 00 02 2F 00 AA")
    );
    assert_eq!(
        ok(&GENERIC, Command::SetPromptLanguage(PromptLanguage::English)),
        bytes("FF 00 02 2F 01 AA")
    );
    assert_eq!(
        enc(&CAMBRIAN, Command::SetEarDetection(true)),
        Err(EncodeError::NotOffered(Capability::EarDetection))
    );
}

#[test]
fn offered_but_unencodable_capabilities_report_no_encoding() {
    // The generic spec offers an ANC cycle, which RS Common does not have.
    assert!(matches!(
        enc(&GENERIC, Command::SetAncCycle(vec![NoiseMode::Anc])),
        Err(EncodeError::NoEncoding(_))
    ));
    assert_eq!(
        enc(&BUDSFREE, Command::SetCustomEq(vec![0; 10])),
        Err(EncodeError::NotOffered(Capability::CustomEq))
    );
}

#[test]
fn every_setter_frame_is_well_formed() {
    // FF 00 LL BODY AA with LL = len(BODY), for a broad command sample.
    let commands = [
        Command::SetNoiseMode(NoiseMode::Anc),
        Command::SetAncLevel(2),
        Command::SetTransparencyLevel(3),
        Command::SetEqPreset(2),
        Command::SetGameMode(true),
        Command::SetTouchEnabled(true),
        touch(right(Gesture::Triple), 3),
        Command::SetEarDetection(false),
        Command::SetPromptVolume(4),
        Command::FindDevice(FindTarget::Both),
    ];
    for command in commands {
        let f = ok(&GENERIC, command.clone());
        assert_eq!(f[0], 0xFF, "{command:?}");
        assert_eq!(f[1], 0x00, "{command:?}");
        assert_eq!(usize::from(f[2]), f.len() - 4, "{command:?}");
        assert_eq!(*f.last().unwrap(), 0xAA, "{command:?}");
    }
}

// ------------------------------------------------------------------------ RX

/// Asserts RoseLink's character-offset view of a hex frame.
fn roselink_view(frame: &str) -> String {
    bytes(frame).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn battery_with_left_right_and_case() {
    // BudsFree: left 0xE4 = flag + 100 %, right 0x32 = 50 %, case 0xFF = none.
    let rx = "FF 00 04 0C E4 32 FF AA";
    let s = roselink_view(rx);
    assert_eq!(&s[6..8], "0c");
    assert_eq!((&s[8..10], &s[10..12], &s[12..14]), ("e4", "32", "ff"));
    assert_eq!(
        feed(&BUDSFREE, rx),
        vec![Event::Battery {
            left: Some(BatteryCell {
                raw: 0xE4,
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
            case: Some(BatteryCell { raw: 0xFF, percent: None, charging: None, in_case: None }),
        }]
    );
}

#[test]
fn single_battery_models_report_only_the_third_byte_as_case() {
    for model in [&SWIFT, &CAMBRIAN, &CAMBRIAN_S] {
        assert_eq!(
            feed(model, "FF 00 04 0C 5A 5B 4D AA"),
            vec![Event::Battery {
                left: None,
                right: None,
                case: Some(BatteryCell {
                    raw: 0x4D,
                    percent: Some(77),
                    charging: None,
                    in_case: None
                }),
            }],
            "{}",
            model.id
        );
    }
}

#[test]
fn battery_percentages_outside_1_to_100_are_unavailable() {
    let events = feed(&OPENFEEL_D, "FF 00 04 0C 00 65 65 AA");
    assert_eq!(
        events,
        vec![Event::Battery {
            left: Some(BatteryCell { raw: 0, percent: None, charging: None, in_case: Some(false) }),
            right: Some(BatteryCell {
                raw: 0x65,
                percent: None,
                charging: None,
                in_case: Some(false)
            }),
            case: Some(BatteryCell { raw: 0x65, percent: None, charging: None, in_case: None }),
        }]
    );
}

#[test]
fn firmware_is_three_low_nibbles() {
    let rx = "FF 00 04 0D 01 02 05 AA";
    let s = roselink_view(rx);
    // input[9,14) = "10205": value[0,1) value[2,3) value[4,5).
    assert_eq!(&s[9..14], "10205");
    assert_eq!(
        feed(&OPENFUN, rx),
        vec![Event::Firmware { raw: vec![1, 2, 5], display: "1 2 5".to_string() }]
    );
    // Hex digits are shown as numbers, like int.parse(radix: 16).
    assert_eq!(
        feed(&OPENFUN, "FF 00 04 0D 0A 0B 0C AA"),
        vec![Event::Firmware { raw: vec![0x0A, 0x0B, 0x0C], display: "10 11 12".to_string() }]
    );
}

#[test]
fn noise_mode_reports_use_1_to_4() {
    // cambrian-protocol.md: 1 = ANC, 2 = off, 3 = transparency, 4 = wind.
    let table = [
        ("FF 00 02 09 01 AA", NoiseMode::Anc),
        ("FF 00 02 09 02 AA", NoiseMode::Normal),
        ("FF 00 02 09 03 AA", NoiseMode::Transparency),
        ("FF 00 02 09 04 AA", NoiseMode::Wind),
    ];
    for (rx, mode) in table {
        assert_eq!(feed(&CAMBRIAN, rx), vec![Event::NoiseMode(mode)], "{rx}");
    }
    // 0 and 5 are no mode: kept as Unknown with the full frame.
    assert_eq!(
        feed(&CAMBRIAN, "FF 00 02 09 05 AA"),
        vec![Event::Unknown { key: vec![0x09], raw: bytes("FF 00 02 09 05 AA") }]
    );
}

#[test]
fn eq_reports_are_swapped_back_to_app_values() {
    // rs-common.md: wire 0 → HIFI/BALANCE (1), wire 1 → POP/BASS (0), wire 2 → ROCK (2).
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 00 AA"), vec![Event::EqPreset(1)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 01 AA"), vec![Event::EqPreset(0)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 02 AA"), vec![Event::EqPreset(2)]);
    assert_eq!(feed(&OPENFEEL_D, "FF 00 02 2A 00 AA"), vec![Event::EqPreset(1)]);
    // OpenFeel offers no ROCK, so a wire 2 report is kept raw.
    assert_eq!(
        feed(&OPENFEEL_D, "FF 00 02 2A 02 AA"),
        vec![Event::Unknown { key: vec![0x2A], raw: bytes("FF 00 02 2A 02 AA") }]
    );
}

#[test]
fn eq_report_round_trips_with_the_setter() {
    for app in 0..=2u8 {
        let tx = ok(&CAMBRIAN, Command::SetEqPreset(app));
        // The device echoes the wire value under the same tag.
        let rx = [0xFF, 0x00, 0x02, tx[3], tx[4], 0xAA];
        assert_eq!(codec(&CAMBRIAN).feed(&rx), vec![Event::EqPreset(app)]);
    }
}

#[test]
fn switch_reports() {
    // Game mode: '1' = on. Touch / ear detection: '0' = on (same polarity as 0E 00 / 10 00).
    assert_eq!(feed(&SWIFT, "FF 00 02 0E 01 AA"), vec![Event::GameMode(true)]);
    assert_eq!(feed(&SWIFT, "FF 00 02 0E 00 AA"), vec![Event::GameMode(false)]);
    assert_eq!(feed(&SWIFT, "FF 00 02 07 00 AA"), vec![Event::TouchEnabled(true)]);
    assert_eq!(feed(&SWIFT, "FF 00 02 07 02 AA"), vec![Event::TouchEnabled(false)]);
    assert_eq!(feed(&GENERIC, "FF 00 02 08 00 AA"), vec![Event::EarDetection(true)]);
    assert_eq!(feed(&GENERIC, "FF 00 02 08 02 AA"), vec![Event::EarDetection(false)]);
}

#[test]
fn level_reports() {
    assert_eq!(feed(&GENERIC, "FF 00 02 2C 03 AA"), vec![Event::AncLevel(3)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2D 02 AA"), vec![Event::TransparencyLevel(2)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2E 05 AA"), vec![Event::PromptVolume(5)]);
    // 0 and hex letters are not levels.
    assert!(matches!(feed(&CAMBRIAN, "FF 00 02 2E 00 AA").as_slice(), [Event::Unknown { .. }]));
    assert!(matches!(feed(&CAMBRIAN, "FF 00 02 2E 0A AA").as_slice(), [Event::Unknown { .. }]));
}

#[test]
fn audio_mode_reports_per_model() {
    // Cambrian handler: 0 = AAC/SBC (multipoint off), 1 = LDAC (off), 4 = multipoint, 2/3 ignored.
    assert_eq!(
        feed(&CAMBRIAN, "FF 00 02 2B 00 AA"),
        vec![Event::AudioMode(0), Event::Multipoint(false)]
    );
    assert_eq!(
        feed(&CAMBRIAN, "FF 00 02 2B 01 AA"),
        vec![Event::AudioMode(1), Event::Multipoint(false)]
    );
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2B 04 AA"), vec![Event::Multipoint(true)]);
    for rx in ["FF 00 02 2B 02 AA", "FF 00 02 2B 03 AA"] {
        assert_eq!(feed(&CAMBRIAN, rx), vec![Event::Unknown { key: vec![0x2B], raw: bytes(rx) }]);
    }
    // OpenFeel handler: 4 → mulDevice (app 7).
    assert_eq!(
        feed(&OPENFEEL_D, "FF 00 02 2B 04 AA"),
        vec![Event::AudioMode(7), Event::Multipoint(true)]
    );
    assert_eq!(
        feed(&OPENFEEL_D, "FF 00 02 2B 02 AA"),
        vec![Event::AudioMode(2), Event::Multipoint(false)]
    );
    assert_eq!(
        feed(&OPENFEEL_B, "FF 00 02 2B 03 AA"),
        vec![Event::AudioMode(3), Event::Multipoint(false)]
    );
    // 0b0a0a0c offers no LDAC: wire 1 stays raw.
    assert!(matches!(feed(&OPENFEEL_C, "FF 00 02 2B 01 AA").as_slice(), [Event::Unknown { .. }]));
    // Multipoint-only models just report the switch.
    assert_eq!(feed(&OPENFUN, "FF 00 02 2B 04 AA"), vec![Event::Multipoint(true)]);
    assert_eq!(feed(&OPENFUN, "FF 00 02 2B 00 AA"), vec![Event::Multipoint(false)]);
}

/// Key frame: payload bytes b0..b15 with actions in b1, b3, b5 (left) and
/// b11, b13, b15 (right).
const KEY_FRAME: &str = "FF 00 11 01 01 01 02 03 03 05 00 00 00 00 11 02 12 04 13 00 AA";

#[test]
fn key_actions_are_read_from_roselink_character_offsets() {
    let s = roselink_view(KEY_FRAME);
    assert_eq!(&s[6..8], "01");
    // The single characters RoseLink reads: 11, 15, 19, 31, 35, 39.
    let digits: Vec<char> =
        [11, 15, 19, 31, 35, 39].iter().map(|&i| s.as_bytes()[i] as char).collect();
    assert_eq!(digits, ['1', '3', '5', '2', '4', '0']);
    assert_eq!(
        feed(&SPORTFREE, KEY_FRAME),
        vec![Event::TouchActions(vec![
            (left(Gesture::Single), 1),
            (left(Gesture::Double), 3),
            (left(Gesture::Triple), 5),
            (right(Gesture::Single), 2),
            (right(Gesture::Double), 4),
            (right(Gesture::Triple), 0),
        ])]
    );
}

#[test]
fn short_key_records_report_what_they_cover() {
    // Left group only.
    assert_eq!(
        feed(&SPORTFREE, "FF 00 07 01 01 01 02 03 03 05 AA"),
        vec![Event::TouchActions(vec![
            (left(Gesture::Single), 1),
            (left(Gesture::Double), 3),
            (left(Gesture::Triple), 5),
        ])]
    );
    // Not even the left group.
    assert!(matches!(
        feed(&SPORTFREE, "FF 00 04 01 01 01 02 AA").as_slice(),
        [Event::Malformed { .. }]
    ));
}

#[test]
fn key_actions_that_are_not_decimal_digits_keep_the_record_raw() {
    let rx = "FF 00 11 01 01 0A 02 03 03 05 00 00 00 00 11 02 12 04 13 00 AA";
    assert_eq!(feed(&SPORTFREE, rx), vec![Event::Unknown { key: vec![0x01], raw: bytes(rx) }]);
}

#[test]
fn tags_without_a_semantic_event_stay_unknown() {
    // 12 (queried, never handled by RoseLink), 5E find (no status tag), and an unmapped tag.
    for rx in ["FF 00 02 12 04 AA", "FF 00 02 5E 03 AA", "FF 00 03 7F 01 02 AA"] {
        assert_eq!(
            feed(&SPORTFREE, rx),
            vec![Event::Unknown { key: vec![bytes(rx)[3]], raw: bytes(rx) }],
            "{rx}"
        );
    }
}

#[test]
fn several_frames_in_one_notification_decode_in_wire_order() {
    let events = feed(&SWIFT, "FF 00 02 0E 01 AA FF 00 04 0C 00 00 32 AA FF 00 02 07 02 AA");
    assert_eq!(
        events,
        vec![
            Event::GameMode(true),
            Event::Battery {
                left: None,
                right: None,
                case: Some(BatteryCell {
                    raw: 0x32,
                    percent: Some(50),
                    charging: None,
                    in_case: None
                }),
            },
            Event::TouchEnabled(false),
        ]
    );
}

#[test]
fn stream_reassembly_handles_splits_coalescing_resync_and_reset() {
    let mut c = codec(&SWIFT);
    let game_on = bytes("FF 00 02 0E 01 AA");
    let game_off = bytes("FF 00 02 0E 00 AA");

    // Split across reads, including before the trailing AA.
    assert!(c.feed(&game_on[..2]).is_empty());
    assert!(c.feed(&game_on[2..5]).is_empty());
    assert_eq!(c.feed(&game_on[5..]), vec![Event::GameMode(true)]);

    // Byte-by-byte stream of two back-to-back frames.
    let mut two = game_on.clone();
    two.extend_from_slice(&game_off);
    let mut got = Vec::new();
    for &b in &two {
        got.extend(c.feed(&[b]));
    }
    assert_eq!(got, vec![Event::GameMode(true), Event::GameMode(false)]);

    // A frame without AA ends where the next complete frame begins.
    assert_eq!(
        c.feed(&bytes("FF 00 02 0E 01 FF 00 02 0E 00 AA")),
        vec![Event::GameMode(true), Event::GameMode(false)]
    );

    // A length byte that misses the AA: read at RoseLink's offsets once the
    // next frame arrives.
    let mut bad = bytes("FF 00 09 0E 01 AA");
    bad.extend_from_slice(&game_off);
    assert_eq!(c.feed(&bad), vec![Event::GameMode(true), Event::GameMode(false)]);

    // reset() drops a buffered half-frame.
    assert!(c.feed(&game_on[..4]).is_empty());
    c.reset();
    assert_eq!(c.feed(&game_off), vec![Event::GameMode(false)]);
}

#[test]
fn undecodable_bytes_are_reported_not_dropped() {
    // Junk before a frame.
    let events = feed(&SWIFT, "12 34 FF 00 02 0E 01 AA");
    assert_eq!(
        events,
        vec![
            Event::Malformed {
                raw: bytes("12 34"),
                reason: "discarded bytes before a valid frame"
            },
            Event::GameMode(true),
        ]
    );
    // Empty body.
    assert_eq!(
        feed(&SWIFT, "FF 00 00 AA"),
        vec![Event::Malformed { raw: bytes("FF 00 00 AA"), reason: "frame with empty body" }]
    );
    // Records that end before their payload.
    assert_eq!(
        feed(&SWIFT, "FF 00 03 0C 01 02 AA"),
        vec![Event::Malformed {
            raw: bytes("FF 00 03 0C 01 02 AA"),
            reason: "battery record shorter than 3 bytes",
        }]
    );
    assert!(matches!(feed(&SWIFT, "FF 00 03 0D 01 02 AA").as_slice(), [Event::Malformed { .. }]));
    assert!(matches!(feed(&SWIFT, "FF 00 01 0E AA").as_slice(), [Event::Malformed { .. }]));
}

#[test]
fn any_head_byte_is_accepted() {
    // Issue #17: SportFeel replies `DD SS LL TAG VALUE.. AA`; RoseLink never
    // reads byte 0.
    let events = feed(&SPORTFREE, "DD 7F 04 0C 50 64 00 AA DD 80 04 0D 00 01 02 AA DD 7C 01 FE AA");
    assert_eq!(
        events,
        vec![
            Event::Battery {
                left: Some(BatteryCell {
                    raw: 0x50,
                    percent: Some(80),
                    charging: None,
                    in_case: Some(false)
                }),
                right: Some(BatteryCell {
                    raw: 0x64,
                    percent: Some(100),
                    charging: None,
                    in_case: Some(false)
                }),
                case: Some(BatteryCell { raw: 0x00, percent: None, charging: None, in_case: None }),
            },
            Event::Firmware { raw: vec![0x00, 0x01, 0x02], display: "0 1 2".into() },
            Event::Unknown { key: vec![0xFE], raw: bytes("DD 7C 01 FE AA") },
        ]
    );
    assert_eq!(feed(&SWIFT, "00 01 02 0E 01 AA"), vec![Event::GameMode(true)]);
}

#[test]
fn reset_keeps_the_codec_usable() {
    let mut c = codec(&SWIFT);
    assert_eq!(c.feed(&bytes("FF 00 02 0E 01 AA")), vec![Event::GameMode(true)]);
    c.reset();
    assert_eq!(c.feed(&bytes("FF 00 02 0E 00 AA")), vec![Event::GameMode(false)]);
    assert_eq!(hex(&c.encode(&Command::SetGameMode(true)).unwrap()[0]), "ff00020e01aa");
}

static GENERIC_WITH_SPP_UUID: ModelSpec = ModelSpec { spp_uuid: Some(SPP_UUID), ..GENERIC };

static SPORTFREE_WITH_LONG: ModelSpec = ModelSpec { touch_slots: SLOTS_WITH_LONG, ..SPORTFREE };

static SPORTFREE_WIDE_ACTION: ModelSpec =
    ModelSpec { touch_actions: &[opt("ten", 10)], ..SPORTFREE };

#[test]
fn spatial_audio_switch() {
    // setSpatialAudioSwitchOn/Off: 33 01 / 33 00.
    assert_eq!(ok(&SPORTFREE_SPATIAL, Command::SetSpatialAudio(true)), bytes("FF 00 02 33 01 AA"));
    assert_eq!(ok(&SPORTFREE_SPATIAL, Command::SetSpatialAudio(false)), bytes("FF 00 02 33 00 AA"));
    assert_eq!(
        enc(&OPENFUN, Command::SetSpatialAudio(true)),
        Err(EncodeError::NotOffered(Capability::SpatialAudio))
    );
    // RS Common has the switch only.
    assert!(matches!(
        enc(&SPORTFREE_SPATIAL, Command::SetSpatialMode(crate::SpatialMode::Fixed)),
        Err(EncodeError::NoEncoding(_))
    ));
    assert_eq!(
        codec(&SPORTFREE_SPATIAL).query(&[Capability::SpatialAudio]).unwrap(),
        vec![bytes("FF 00 02 FA 33 AA")]
    );
    // Report: value == '1' is on.
    assert_eq!(feed(&SPORTFREE_SPATIAL, "FF 00 02 33 01 AA"), vec![Event::SpatialAudio(true)]);
    assert_eq!(feed(&SPORTFREE_SPATIAL, "FF 00 02 33 00 AA"), vec![Event::SpatialAudio(false)]);
}

#[test]
fn contract_commands_without_an_rs_common_encoding() {
    assert_eq!(
        enc(&OPENFUN, Command::SetEarAdaptive(true)),
        Err(EncodeError::NotOffered(Capability::EarAdaptive))
    );
    assert_eq!(
        enc(&OPENFUN, Command::SetTapEnabled(true)),
        Err(EncodeError::NotOffered(Capability::TapControl))
    );
    assert_eq!(
        enc(&OPENFUN, Command::SetIndependentMicActive(true)),
        Err(EncodeError::NotOffered(Capability::IndependentMic))
    );
    let time = crate::LocalTime { year: 2026, month: 11, day: 30, hour: 1, minute: 2, second: 3 };
    assert_eq!(
        enc(&OPENFUN, Command::SyncTime(time)),
        Err(EncodeError::NotOffered(Capability::TimeSync))
    );
}

#[test]
fn touch_slots_are_validated_per_key_group() {
    // A model that binds only the left key group cannot bind the right one.
    assert!(enc(&SPORTFREE_LEFT_ONLY, touch(left(Gesture::Single), 1)).is_ok());
    assert_eq!(
        enc(&SPORTFREE_LEFT_ONLY, touch(right(Gesture::Single), 1)),
        Err(EncodeError::InvalidValue("touch slot not offered by model"))
    );
}

static SPORTFREE_SPATIAL: ModelSpec =
    ModelSpec { capabilities: &[Capability::Battery, Capability::SpatialAudio], ..SPORTFREE };

static SPORTFREE_LEFT_ONLY: ModelSpec = ModelSpec { touch_slots: LEFT_ONLY_SLOTS, ..SPORTFREE };
