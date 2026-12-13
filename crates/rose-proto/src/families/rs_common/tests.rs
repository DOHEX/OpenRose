//! Vectors come from the research repository (`~/Projects/rose_reverse`):
//! `analysis/rs_common_sender_commands.json` (TX frames, init sequences),
//! `analysis/rs_common_receiver_layouts.json` and `docs/families/rs-common.md`
//! (RX character offsets) and the per-model docs under `docs/models/`.
//! No RS Common RX capture exists, so RX frames are built from RoseLink's
//! documented character offsets; the tests assert those offsets on the hex
//! string before decoding it.

use super::wire;
use crate::adv::{hex, unhex};
use crate::models::{
    BUDSFREE, CAMBRIAN, CAMBRIAN_S, OPENFREE_0B0A0A0B as OPENFEEL_B,
    OPENFREE_0B0A0A0C as OPENFEEL_C, OPENFREE_0B0A0A0D as OPENFEEL_D, OPENFUN_0B0A0A10 as OPENFUN,
    OPENLINK, SPORTFREE, SWIFT,
};
use crate::{
    BatteryCell, BatterySlot, Capability, Codec, Command, EncodeError, Event, FindTarget, Gesture,
    ModelSpec, NoiseMode, OptionValue, PromptLanguage, Side, TouchSlot,
};

fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    crate::codec_for(model)
}

const fn opt(name: &'static str, value: u8) -> OptionValue {
    OptionValue { name, value }
}

const SPP_UUID: &str = "0cf12d31-fac3-4553-bd80-d6832e7b3931";

/// RoseLink's unregistered generic `RS_COMMON` configuration: the widest
/// capability set of the family.
static GENERIC: ModelSpec = ModelSpec {
    id: "RS_COMMON",
    display_name: "RS-Common",
    internal_name: "RS-Common",
    prefixes: &[],
    spp_allowed: false,
    spp_uuid: None,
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
    eq_presets: &[opt("POP", 0), opt("HIFI", 1), opt("ROCK", 2)],
    audio_multipoint_coupled: false,
    ..SPORTFREE
};

fn bytes(s: &str) -> Vec<u8> {
    unhex(s).expect("hex")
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

const GET_INFO: &str = "FF 00 0F FA 01 07 08 09 0C 0D 0E 12 2A 2B 2C 2D 2E 33 AA";

#[test]
fn shared_init_is_a_single_get_info() {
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
fn find_device_has_no_query() {
    let mut c = codec(&SWIFT);
    assert!(matches!(c.query(&[Capability::FindDevice]), Err(EncodeError::NoEncoding(_))));
    assert_eq!(c.query(&[]).unwrap(), Vec::<Vec<u8>>::new());
}

#[test]
fn noise_modes_match_the_catalog() {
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
fn eq_app_values_map_to_the_swapped_wire_bytes() {
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(0)), bytes("FF 00 02 2A 01 AA"));
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(1)), bytes("FF 00 02 2A 00 AA"));
    assert_eq!(ok(&BUDSFREE, Command::SetEqPreset(2)), bytes("FF 00 02 2A 02 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetEqPreset(0)), bytes("FF 00 02 2A 01 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetEqPreset(1)), bytes("FF 00 02 2A 00 AA"));
}

#[test]
fn game_mode_is_0e_and_touch_switch_is_07() {
    assert_eq!(ok(&CAMBRIAN, Command::SetGameMode(true)), bytes("FF 00 02 0E 01 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetGameMode(false)), bytes("FF 00 02 0E 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetTouchEnabled(true)), bytes("FF 00 02 07 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetTouchEnabled(false)), bytes("FF 00 02 07 01 AA"));
}

#[test]
fn multipoint_off_is_the_aac_sbc_frame() {
    assert_eq!(ok(&OPENFUN, Command::SetMultipoint(true)), bytes("FF 00 02 2B 04 AA"));
    assert_eq!(ok(&OPENFUN, Command::SetMultipoint(false)), bytes("FF 00 02 2B 00 AA"));
}

#[test]
fn audio_modes_map_app_values_to_wire_bytes() {
    assert_eq!(ok(&CAMBRIAN, Command::SetAudioMode(0)), bytes("FF 00 02 2B 00 AA"));
    assert_eq!(ok(&CAMBRIAN, Command::SetAudioMode(1)), bytes("FF 00 02 2B 01 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(2)), bytes("FF 00 02 2B 02 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(3)), bytes("FF 00 02 2B 03 AA"));
    assert_eq!(ok(&OPENFEEL_D, Command::SetAudioMode(7)), bytes("FF 00 02 2B 04 AA"));
}

#[test]
fn touch_actions_use_the_slot_catalog() {
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Single), 1)), bytes("FF 00 03 01 01 01 AA"));
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Double), 2)), bytes("FF 00 03 01 02 02 AA"));
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Triple), 3)), bytes("FF 00 03 01 03 03 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Single), 4)), bytes("FF 00 03 01 11 04 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Double), 5)), bytes("FF 00 03 01 12 05 AA"));
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Triple), 0)), bytes("FF 00 03 01 13 00 AA"));
}

#[test]
fn touch_long_press_uses_slot_04_and_14() {
    assert_eq!(ok(&SPORTFREE, touch(right(Gesture::Long), 1)), bytes("FF 00 03 01 14 01 AA"));
    assert_eq!(ok(&SPORTFREE, touch(left(Gesture::Long), 1)), bytes("FF 00 03 01 04 01 AA"));
}

#[test]
fn touch_actions_carry_the_app_value() {
    assert_eq!(ok(&BUDSFREE, touch(left(Gesture::Single), 5)), bytes("FF 00 03 01 01 05 AA"));
    assert_eq!(ok(&BUDSFREE, touch(left(Gesture::Single), 6)), bytes("FF 00 03 01 01 06 AA"));
    assert!(enc(&OPENFEEL_D, touch(left(Gesture::Single), 0)).is_ok());
}

#[test]
fn two_digit_touch_actions_are_rejected_instead_of_breaking_the_frame() {
    assert_eq!(
        enc(&SPORTFREE, touch(left(Gesture::Single), 10)),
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
fn levels_outside_1_to_5_are_invalid() {
    assert!(matches!(
        enc(&CAMBRIAN, Command::SetPromptVolume(0)),
        Err(EncodeError::InvalidValue(_))
    ));
    assert!(matches!(
        enc(&CAMBRIAN, Command::SetPromptVolume(6)),
        Err(EncodeError::InvalidValue(_))
    ));
}

#[test]
fn find_device_targets() {
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Left)), bytes("FF 00 02 2F 01 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Right)), bytes("FF 00 02 2F 02 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Both)), bytes("FF 00 02 2F 03 AA"));
    assert_eq!(ok(&SWIFT, Command::FindDevice(FindTarget::Stop)), bytes("FF 00 02 2F 04 AA"));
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
}

#[test]
fn offered_but_unencodable_capabilities_report_no_encoding() {
    assert!(matches!(
        enc(&GENERIC, Command::SetAncCycle(vec![NoiseMode::Anc])),
        Err(EncodeError::NoEncoding(_))
    ));
}

#[test]
fn every_setter_frame_is_well_formed() {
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

/// Asserts RoseLink's character-offset view of a hex frame.
fn roselink_view(frame: &str) -> String {
    hex(&bytes(frame))
}

#[test]
fn battery_with_left_right_and_case() {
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
            case: None,
        }]
    );
    let in_case_with_level = "FF 00 04 0C E4 32 5A AA";
    let Event::Battery { case, .. } = &feed(&OPENFEEL_D, in_case_with_level)[0] else { panic!() };
    assert_eq!(
        *case,
        Some(BatteryCell { raw: 0x5A, percent: Some(90), charging: None, in_case: None })
    );
    assert_eq!(
        feed(&OPENFEEL_D, "FF 00 04 0C 64 32 5A AA"),
        vec![Event::Battery {
            left: Some(BatteryCell {
                raw: 0x64,
                percent: Some(100),
                charging: None,
                in_case: Some(false)
            }),
            right: Some(BatteryCell {
                raw: 0x32,
                percent: Some(50),
                charging: None,
                in_case: Some(false)
            }),
            case: None,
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
            case: None,
        }]
    );
}

#[test]
fn firmware_is_three_low_nibbles() {
    let rx = "FF 00 04 0D 01 02 05 AA";
    let s = roselink_view(rx);
    assert_eq!(&s[9..14], "10205");
    assert_eq!(
        feed(&OPENFUN, rx),
        vec![Event::Firmware { raw: vec![1, 2, 5], display: "1 2 5".to_string() }]
    );
    assert_eq!(
        feed(&OPENFUN, "FF 00 04 0D 0A 0B 0C AA"),
        vec![Event::Firmware { raw: vec![0x0A, 0x0B, 0x0C], display: "10 11 12".to_string() }]
    );
}

#[test]
fn noise_mode_reports_use_1_to_4() {
    let table = [
        ("FF 00 02 09 01 AA", NoiseMode::Anc),
        ("FF 00 02 09 02 AA", NoiseMode::Normal),
        ("FF 00 02 09 03 AA", NoiseMode::Transparency),
        ("FF 00 02 09 04 AA", NoiseMode::Wind),
    ];
    for (rx, mode) in table {
        assert_eq!(feed(&CAMBRIAN, rx), vec![Event::NoiseMode(mode)], "{rx}");
    }
    assert_eq!(
        feed(&CAMBRIAN, "FF 00 02 09 05 AA"),
        vec![Event::Unknown { key: vec![0x09], raw: bytes("FF 00 02 09 05 AA") }]
    );
}

#[test]
fn eq_reports_are_swapped_back_to_app_values() {
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 00 AA"), vec![Event::EqPreset(1)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 01 AA"), vec![Event::EqPreset(0)]);
    assert_eq!(feed(&CAMBRIAN, "FF 00 02 2A 02 AA"), vec![Event::EqPreset(2)]);
    assert_eq!(feed(&OPENFEEL_D, "FF 00 02 2A 00 AA"), vec![Event::EqPreset(1)]);
    assert_eq!(
        feed(&OPENFEEL_D, "FF 00 02 2A 02 AA"),
        vec![Event::Unknown { key: vec![0x2A], raw: bytes("FF 00 02 2A 02 AA") }]
    );
}

#[test]
fn eq_report_round_trips_with_the_setter() {
    for app in 0..=2u8 {
        let tx = ok(&CAMBRIAN, Command::SetEqPreset(app));
        let rx = wire::device_frame(0, &tx[3..5]);
        assert_eq!(codec(&CAMBRIAN).feed(&rx), vec![Event::EqPreset(app)]);
    }
}

#[test]
fn host_frames_parse_back_into_sequence_and_body() {
    let frame = ok(&GENERIC, touch(right(Gesture::Long), 3));
    assert_eq!(wire::parse_host_frame(&frame), Some((0, &frame[3..6])));
    assert_eq!(wire::touch_slot(frame[4]), Some(right(Gesture::Long)));
    assert_eq!(wire::parse_host_frame(&wire::device_frame(0, &frame[3..6])), None);
    assert_eq!(wire::parse_host_frame(&frame[..frame.len() - 1]), None);
}

#[test]
fn switch_reports() {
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
    assert!(matches!(feed(&CAMBRIAN, "FF 00 02 2E 00 AA").as_slice(), [Event::Unknown { .. }]));
    assert!(matches!(feed(&CAMBRIAN, "FF 00 02 2E 0A AA").as_slice(), [Event::Unknown { .. }]));
}

#[test]
fn audio_mode_reports_per_model() {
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
    assert!(matches!(feed(&OPENFEEL_C, "FF 00 02 2B 01 AA").as_slice(), [Event::Unknown { .. }]));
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
    assert_eq!(
        feed(&SPORTFREE, "FF 00 07 01 01 01 02 03 03 05 AA"),
        vec![Event::TouchActions(vec![
            (left(Gesture::Single), 1),
            (left(Gesture::Double), 3),
            (left(Gesture::Triple), 5),
        ])]
    );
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

    assert!(c.feed(&game_on[..2]).is_empty());
    assert!(c.feed(&game_on[2..5]).is_empty());
    assert_eq!(c.feed(&game_on[5..]), vec![Event::GameMode(true)]);

    let mut two = game_on.clone();
    two.extend_from_slice(&game_off);
    let mut got = Vec::new();
    for &b in &two {
        got.extend(c.feed(&[b]));
    }
    assert_eq!(got, vec![Event::GameMode(true), Event::GameMode(false)]);

    assert_eq!(
        c.feed(&bytes("FF 00 02 0E 01 FF 00 02 0E 00 AA")),
        vec![Event::GameMode(true), Event::GameMode(false)]
    );

    let mut bad = bytes("FF 00 09 0E 01 AA");
    bad.extend_from_slice(&game_off);
    assert_eq!(c.feed(&bad), vec![Event::GameMode(true), Event::GameMode(false)]);

    assert!(c.feed(&game_on[..4]).is_empty());
    c.reset();
    assert_eq!(c.feed(&game_off), vec![Event::GameMode(false)]);
}

#[test]
fn undecodable_bytes_are_reported_not_dropped() {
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
    assert_eq!(
        feed(&SWIFT, "FF 00 00 AA"),
        vec![Event::Malformed { raw: bytes("FF 00 00 AA"), reason: "frame with empty body" }]
    );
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
                case: None,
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

#[test]
fn spatial_audio_switch() {
    assert_eq!(ok(&SPORTFREE, Command::SetSpatialAudio(true)), bytes("FF 00 02 33 01 AA"));
    assert_eq!(ok(&SPORTFREE, Command::SetSpatialAudio(false)), bytes("FF 00 02 33 00 AA"));
    assert!(matches!(
        enc(&SPORTFREE, Command::SetSpatialMode(crate::SpatialMode::Fixed)),
        Err(EncodeError::NoEncoding(_))
    ));
    assert_eq!(
        codec(&SPORTFREE).query(&[Capability::SpatialAudio]).unwrap(),
        vec![bytes("FF 00 02 FA 33 AA")]
    );
    assert_eq!(feed(&SPORTFREE, "FF 00 02 33 01 AA"), vec![Event::SpatialAudio(true)]);
    assert_eq!(feed(&SPORTFREE, "FF 00 02 33 00 AA"), vec![Event::SpatialAudio(false)]);
}

#[test]
fn contract_commands_without_an_rs_common_encoding() {
    let time = crate::LocalTime { year: 2026, month: 11, day: 30, hour: 1, minute: 2, second: 3 };
    for command in [
        Command::SetEarAdaptive(true),
        Command::SetTapEnabled(true),
        Command::SetIndependentMicActive(true),
        Command::SyncTime(time),
    ] {
        assert!(
            matches!(enc(&OPENFUN, command.clone()), Err(EncodeError::NoEncoding(_))),
            "{command:?}"
        );
    }
}
