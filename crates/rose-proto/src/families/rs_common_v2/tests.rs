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

use super::wire::{self, Checksum};
use crate::adv::unhex;
use crate::families::sum8;
use crate::models::{
    ASTROX, BUDSFEEL_AE_NEO, BUDSFEEL_MK2, CERAMICS_MK2, CORAL, EARFEEL_I7 as I7, EARFEEL_IE_NEO,
    FIRST_ANGEL, JASMINE, MAGICIAN, MOKA, OPENFEEL_MK2, RS1, SPEAKFEEL2, SPEAKFREE,
    SPORTFEEL_8912F, SWIFT2,
};
use crate::{
    BatteryCell, Capability as C, Codec, Command, EncodeError, Event, FindTarget, Gesture,
    ModelSpec, NoiseMode, PromptLanguage, Side, SpatialContent, SpatialMode, TouchSlot,
};

fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    crate::codec_for(model)
}

fn hex(s: &str) -> Vec<u8> {
    unhex(s).expect("hex")
}

const ALL_GESTURES: &[Gesture] =
    &[Gesture::Single, Gesture::Double, Gesture::Triple, Gesture::Long];

const fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

fn first(frames: Result<Vec<Vec<u8>>, EncodeError>) -> Vec<u8> {
    let mut frames = frames.unwrap();
    assert_eq!(frames.len(), 1);
    frames.remove(0)
}

fn dd_frame(ltvs: &[u8], whole_prefix: bool) -> Vec<u8> {
    let checksum = if whole_prefix { Checksum::Whole } else { Checksum::Records };
    wire::rx_frame(ltvs, checksum)
}

#[test]
fn documented_seq0_frames_for_i7() {
    use Command::*;
    let cases: Vec<(Command, &str)> = vec![
        (SetNoiseMode(NoiseMode::Anc), "ff 00 02 09 01 0b aa"),
        (SetNoiseMode(NoiseMode::Normal), "ff 00 02 09 02 0c aa"),
        (SetNoiseMode(NoiseMode::Transparency), "ff 00 02 09 03 0d aa"),
        (SetNoiseMode(NoiseMode::Wind), "ff 00 02 09 04 0e aa"),
        (SetNoiseMode(NoiseMode::AutoAnc), "ff 00 02 09 05 0f aa"),
        (SetNoiseMode(NoiseMode::DynamicAnc), "ff 00 02 09 07 11 aa"),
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
        (SetEqPreset(0), "ff 00 02 2a 01 2c aa"),
        (SetEqPreset(1), "ff 00 02 2a 00 2b aa"),
        (SetEqPreset(2), "ff 00 02 2a 02 2d aa"),
        (SetEqPreset(3), "ff 00 02 2a 03 2e aa"),
        (SetEqPreset(6), "ff 00 02 2a 06 31 aa"),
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
    assert_eq!(frames, vec![hex("ff00022a042faa"), hex("ff010b3e86838100010203040506e8aa")]);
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
        assert_eq!(sum8(&f[..f.len() - 2]), f[f.len() - 2]);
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
        Command::SetAncLevel(6),
        Command::SetTransparencyLevel(0),
        Command::SetPromptVolume(6),
        Command::SetHearingProtection(7),
        Command::SetBassBoost(0),
        Command::SetCustomEq(vec![0; 9]),
        Command::SetAncCycle(vec![NoiseMode::AutoAnc]),
    ] {
        assert!(
            matches!(c.encode(&bad), Err(EncodeError::InvalidValue(_))),
            "{bad:?} should be InvalidValue"
        );
    }
    assert_eq!(c.encode(&Command::SetGameMode(true)).unwrap()[0][1], 0);
}

#[test]
fn language_frames_match_documented_bytes() {
    let mut c = codec(&JASMINE);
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
    let mut c = codec(&MOKA);
    assert_eq!(first(c.encode(&Command::SetEqPreset(0)))[4], 0x01);
    assert_eq!(first(c.encode(&Command::SetEqPreset(1)))[4], 0x00);
    assert_eq!(first(c.encode(&Command::SetEqPreset(2)))[4], 0x02);
    let mut c = codec(&ASTROX);
    assert_eq!(first(c.encode(&Command::SetEqPreset(0)))[4], 0x01);
    assert_eq!(first(c.encode(&Command::SetEqPreset(1)))[4], 0x00);
    assert_eq!(first(c.encode(&Command::SetEqPreset(2)))[4], 0x02);
    let mut c = codec(&FIRST_ANGEL);
    assert_eq!(first(c.encode(&Command::SetEqPreset(160))), hex("ff00022aa0cbaa"));
}

#[test]
fn bass_boost_levels_are_one_based_ui_segments() {
    let mut c = codec(&OPENFEEL_MK2);
    assert_eq!(first(c.encode(&Command::SetBassBoost(1))), hex("ff00032a050031aa"));
    assert_eq!(first(c.encode(&Command::SetBassBoost(3)))[5], 0x02);
    assert!(matches!(c.encode(&Command::SetBassBoost(0)), Err(EncodeError::InvalidValue(_))));
    assert!(matches!(c.encode(&Command::SetEqPreset(5)), Err(EncodeError::NoEncoding(_))));
}

#[test]
fn bass_boost_sample_frame_from_family_doc() {
    let mut c = codec(&BUDSFEEL_MK2);
    assert_eq!(first(c.encode(&Command::SetBassBoost(3))), hex("ff00032a050233aa"));
    assert_eq!(first(c.encode(&Command::SetBassBoost(5)))[5], 4);
}

#[test]
fn single_unit_models_find_the_whole_device_only() {
    assert_eq!(SWIFT2.find_targets, [FindTarget::Both, FindTarget::Stop]);
    let mut c = codec(&SWIFT2);
    assert_eq!(first(c.encode(&Command::FindDevice(FindTarget::Both))), hex("ff00022f0333aa"));
    assert_eq!(first(c.encode(&Command::FindDevice(FindTarget::Stop)))[1], 1);
}

#[test]
fn init_frames_follow_per_model_id_lists() {
    let cases: [(&'static ModelSpec, &str); 8] = [
        (&I7, "ff0012fa0d0c092c2d2a45460e322b01072f082e3649aa"),
        (&CERAMICS_MK2, "ff0010fa0d0c092c2d2a0e322b2f0107312e36e5aa"),
        (&ASTROX, "ff0013fa0d0c383d2a45460e322b01073b3c2f082e3ad8aa"),
        (&MOKA, "ff0008fa0d0c2a0e322b2eddaa"),
        (&SWIFT2, "ff0009fa0d0c0e3201072f2ec0aa"),
        (&SPORTFEEL_8912F, "ff000bfa0d0c2a0e322b2f01072e17aa"),
        (&BUDSFEEL_AE_NEO, "ff000cfa0d0c2a45460e3201072f2e78aa"),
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
    assert_eq!(c.query(&[C::EqPreset]).unwrap(), vec![hex("ff 00 02 fa 2a 25 aa")]);
    let frames = c.query(&[C::Battery, C::EqPreset, C::Firmware, C::EqPreset]).unwrap();
    assert_eq!(frames, vec![hex("ff 01 04 fa 0c 2a 0d 41 aa")]);
}

#[test]
fn query_body_and_checksum() {
    let mut c = codec(&I7);
    for _ in 0..7 {
        c.encode(&Command::SetGameMode(true)).unwrap();
    }
    assert_eq!(
        c.query(&[C::EqPreset, C::AudioMode, C::AncLevel]).unwrap(),
        vec![hex("ff0704fa2a2b2c85aa")]
    );
}

#[test]
fn query_maps_extended_capabilities_and_rejects_an_empty_list() {
    let mut c = codec(&ASTROX);
    let f = c.query(&[C::SpatialAudio, C::TapControl, C::EarAdaptive]).unwrap();
    assert_eq!(&f[0][3..3 + 1 + 6], &hex("fa 33 38 3d 3b 3c 3a")[..]);
    let mut c = codec(&I7);
    assert!(c.query(&[]).is_err());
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

#[test]
fn both_checksum_variants_and_multiple_records() {
    let mut c = codec(&I7);
    let expected = vec![Event::NoiseMode(NoiseMode::Anc), Event::GameMode(true)];
    assert_eq!(c.feed(&hex("dd00020901020e01faaa")), expected, "whole-frame sum");
    assert_eq!(c.feed(&hex("dd00020901020e011daa")), expected, "LTV-only sum");
}

#[test]
fn bad_checksum_frame_is_held_then_reported_malformed() {
    let mut c = codec(&I7);
    let bad = hex("dd00020901020e0100aa");
    assert_eq!(c.feed(&bad), vec![]);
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
    chunk.extend(hex("dd00020901e9aa"));
    chunk.extend(hex("dd00020e"));
    let events = c.feed(&chunk);
    assert_eq!(
        events,
        vec![
            Event::Unknown { key: vec![0x99], raw: hex("0599aadd0100") },
            Event::NoiseMode(NoiseMode::Anc),
        ]
    );
    assert_eq!(c.feed(&hex("01 11 aa")), vec![Event::GameMode(true)]);
}

#[test]
fn leading_garbage_is_reported_and_stream_resynchronizes() {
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
    assert_eq!(
        c.feed(&hex("0102")),
        vec![Event::Malformed { raw: hex("0102"), reason: "no DD frame start" }]
    );
}

#[test]
fn ff_prefixed_frame_is_not_a_response() {
    let mut c = codec(&I7);
    let raw = hex("ff00020901e9aa");
    assert_eq!(c.feed(&raw), vec![Event::Malformed { raw, reason: "no DD frame start" }]);
}

#[test]
fn zero_length_record_absorbs_value_up_to_checksum() {
    let mut c = codec(&I7);
    assert_eq!(c.feed(&hex("dd00002a012baa")), vec![Event::EqPreset(0)]);
    assert_eq!(c.feed(&hex("dd00002a042eaa")), vec![Event::EqPreset(4)]);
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

fn one(model: &'static ModelSpec, ltvs: &str) -> Vec<Event> {
    codec(model).feed(&dd_frame(&hex(ltvs), true))
}

#[test]
fn eq_single_and_double_byte_formats() {
    assert_eq!(one(&I7, "02 2a 00"), vec![Event::EqPreset(1)]);
    assert_eq!(one(&I7, "02 2a 01"), vec![Event::EqPreset(0)]);
    assert_eq!(one(&I7, "02 2a 02"), vec![Event::EqPreset(2)]);
    assert_eq!(one(&I7, "02 2a 04"), vec![Event::EqPreset(4)]);
    assert_eq!(
        one(&I7, "03 2a 00 00"),
        vec![Event::EqPreset(0), Event::Unknown { key: vec![0x2a], raw: hex("032a0000") }]
    );
    assert_eq!(one(&FIRST_ANGEL, "02 2a a0"), vec![Event::EqPreset(160)]);
    assert!(matches!(one(&I7, "01 2a")[0], Event::Malformed { .. }));
}

#[test]
fn eq_bass_boost_two_byte_format() {
    assert_eq!(one(&OPENFEEL_MK2, "03 2a 05 02"), vec![Event::EqPreset(5), Event::BassBoost(3)]);
    assert_eq!(one(&CORAL, "03 2a 05 00"), vec![Event::BassBoost(1)]);
}

#[test]
fn custom_eq_is_sign_magnitude() {
    assert_eq!(one(&I7, "06 3e 86 81 00 01 80"), vec![Event::CustomEq(vec![-6, -1, 0, 1, 0])]);
    assert_eq!(
        one(&I7, "0b 3e 86 83 81 00 01 02 03 04 05 06"),
        vec![Event::CustomEq(vec![-6, -3, -1, 0, 1, 2, 3, 4, 5, 6])]
    );
}

#[test]
fn battery_flags_ff_and_case_validity() {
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
    let Event::Battery { left, .. } = &one(&I7, "04 0c 65 00 00")[0] else { panic!() };
    assert_eq!(left.unwrap().percent, None);
}

#[test]
fn case_updates_require_a_valid_in_case_earbud_and_case_level() {
    for (record, expected) in [
        ("04 0c e5 32 50", None),
        ("04 0c 32 fe 50", None),
        ("04 0c ff ff 50", None),
        ("04 0c e4 32 50", Some(80)),
        ("04 0c e5 81 01", Some(1)),
        ("04 0c e4 ff 64", Some(100)),
        ("04 0c e4 32 00", None),
        ("04 0c e4 32 65", None),
        ("04 0c e4 32 ff", None),
    ] {
        let Event::Battery { case, .. } = &one(&I7, record)[0] else { panic!() };
        assert_eq!(case.unwrap().percent, expected, "{record}");
    }
}

#[test]
fn battery_layout_follows_model_slots() {
    assert_eq!(
        one(&SWIFT2, "04 0c 00 00 55"),
        vec![Event::Battery {
            left: None,
            right: None,
            case: Some(BatteryCell { raw: 0x55, percent: Some(85), charging: None, in_case: None }),
        }]
    );
    let Event::Battery { left, right, case } = &one(&JASMINE, "04 0c 10 11 12")[0] else {
        panic!()
    };
    assert!(left.is_some() && right.is_some() && case.is_none());
    assert!(matches!(one(&I7, "03 0c 01 02")[0], Event::Malformed { .. }));
}

#[test]
fn firmware_display_concatenates_decimal_digits() {
    assert_eq!(
        one(&I7, "04 0d 01 05 02"),
        vec![Event::Firmware { raw: hex("010502"), display: "152".into() }]
    );
    assert_eq!(
        one(&I7, "04 0d 03 00 04"),
        vec![Event::Firmware { raw: hex("030004"), display: "304".into() }]
    );
    assert_eq!(
        one(&I7, "04 0d 01 12 03"),
        vec![Event::Firmware { raw: hex("011203"), display: "1123".into() }]
    );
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
    assert_eq!(one(&I7, "02 07 02"), vec![Event::Unknown { key: vec![7], raw: hex("020702") }]);
    assert!(matches!(one(&I7, "03 07 00 00")[0], Event::Malformed { .. }));
}

#[test]
fn spatial_audio_and_ear_adaptive_replies() {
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
    let ev = one(&I7, "05 01 01 00 01 02");
    assert_eq!(ev, vec![Event::TouchActions(vec![(l(Gesture::Single), 2)])]);
    assert!(matches!(one(&I7, "04 01 01 00 02")[0], Event::Malformed { .. }));
    assert_eq!(
        one(&I7, "03 01 01 63"),
        vec![Event::TouchActions(vec![(l(Gesture::Single), 0x63)])]
    );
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
    for (ltv, tag) in [
        ("0d 34 01 02 03 04 05 06 11 12 13 14 15 16", 0x34u8),
        ("01 35", 0x35),
        ("02 fe 01", 0xfe),
        ("03 fe 77 01", 0xfe),
        ("03 99 aa dd", 0x99),
    ] {
        let raw = hex(ltv);
        assert_eq!(one(&I7, ltv), vec![Event::Unknown { key: vec![tag], raw }], "{ltv}");
    }
}

#[test]
fn empty_fe_ack_is_decoded_as_acknowledged() {
    let mut c = codec(&BUDSFEEL_MK2);
    for frame in ["dd0001fedcaa", "dd0101feddaa", "dd0601fee2aa"] {
        assert_eq!(c.feed(&hex(frame)), vec![Event::Acknowledged { key: vec![0xfe] }], "{frame}");
    }
}

#[test]
fn budsfeel_mk2_live_handshake_frame_decodes() {
    let mut c = codec(&BUDSFEEL_MK2);
    let init = hex("dd00040d020003040c605cff020901032a0502020e00023200022b01\
         15010100020003000408050011001200130014081500020700022f00022e03053601010000aeaa");
    let events = c.feed(&init);
    assert!(events.contains(&Event::Firmware { raw: hex("020003"), display: "203".into() }));
    assert!(events.contains(&Event::Battery {
        left: Some(BatteryCell {
            raw: 0x60,
            percent: Some(96),
            charging: None,
            in_case: Some(false)
        }),
        right: Some(BatteryCell {
            raw: 0x5c,
            percent: Some(92),
            charging: None,
            in_case: Some(false)
        }),
        case: Some(BatteryCell { raw: 0xff, percent: None, charging: None, in_case: None }),
    }));
    assert!(events.contains(&Event::NoiseMode(NoiseMode::Anc)));
    assert!(events.contains(&Event::BassBoost(3)));
    assert!(events.contains(&Event::GameMode(false)));
    assert!(events.contains(&Event::Multipoint(false)));
    assert!(events.contains(&Event::AudioMode(1)));
    assert!(events.contains(&Event::TouchEnabled(true)));
    assert!(events.contains(&Event::PromptVolume(3)));
    assert!(events.contains(&Event::AncCycle(vec![NoiseMode::Anc, NoiseMode::Wind])));
    assert!(events.contains(&Event::Unknown { key: vec![0x01, 0x05], raw: hex("0500") }));
    assert!(events.contains(&Event::Unknown { key: vec![0x01, 0x15], raw: hex("1500") }));
    assert!(events.contains(&Event::Unknown { key: vec![0x2f], raw: hex("022f00") }));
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
    let mut c = codec(&I7);
    let bad = dd_frame(&hex("02 09 01 05 2c 03"), true);
    let events = c.feed(&bad);
    assert!(events.iter().all(|e| !matches!(e, Event::NoiseMode(_) | Event::AncLevel(_))));
}

#[test]
fn astrox_spatial_ear_adaptive_and_tap_frames() {
    use Command::*;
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
fn tap_accepts_only_double_and_triple() {
    let mut c = codec(&ASTROX);
    for gesture in [Gesture::Single, Gesture::Long] {
        assert!(matches!(
            c.encode(&Command::SetTapAction { slot: slot(Side::Left, gesture), action: 1 }),
            Err(EncodeError::InvalidValue(_))
        ));
    }
    assert_eq!(c.encode(&Command::SetTapEnabled(true)).unwrap()[0][1], 0);
}

#[test]
fn time_sync_matches_documented_body_and_validates_the_date() {
    use crate::LocalTime;
    let t = LocalTime { year: 2026, month: 11, day: 20, hour: 9, minute: 5, second: 8 };
    assert_eq!(
        first(codec(&ASTROX).encode(&Command::SyncTime(t))),
        hex("ff000835141a0b140905089faa")
    );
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
fn independent_mic_and_bass_boost_frames() {
    let mut c = codec(&SPEAKFEEL2);
    assert_eq!(first(c.encode(&Command::SetIndependentMicActive(true))), hex("ff00034900014caa"));
    assert_eq!(
        first(codec(&SPEAKFEEL2).encode(&Command::SetIndependentMicMode(true))),
        hex("ff00034901014daa")
    );
    assert_eq!(first(c.encode(&Command::SetIndependentMicActive(false)))[5], 0);
    assert_eq!(first(c.encode(&Command::SetBassBoost(2)))[5], 1);
}

#[test]
fn tap_enabled_and_tap_bindings_rx() {
    assert_eq!(one(&ASTROX, "02 3b 01"), vec![Event::TapEnabled(true)]);
    assert_eq!(one(&ASTROX, "02 3b 00"), vec![Event::TapEnabled(false)]);
    assert!(matches!(one(&ASTROX, "02 3b 02")[0], Event::Unknown { .. }));
    assert_eq!(
        one(&ASTROX, "09 3c 13 04 02 01 12 03 03 02"),
        vec![Event::TapActions(vec![
            (slot(Side::Left, Gesture::Double), 1),
            (slot(Side::Left, Gesture::Triple), 2),
            (slot(Side::Right, Gesture::Double), 3),
            (slot(Side::Right, Gesture::Triple), 4),
        ])]
    );
    assert!(matches!(one(&ASTROX, "03 3c 01 00")[0], Event::Unknown { .. }));
    assert!(matches!(one(&ASTROX, "04 3c 02 00 03")[0], Event::Malformed { .. }));
}

#[test]
fn independent_mic_snapshot_rx() {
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
    assert!(matches!(one(&SPEAKFEEL2, "05 49 01 02 03 04")[0], Event::Unknown { .. }));
    assert!(matches!(one(&SPEAKFEEL2, "04 49 01 02 03")[0], Event::Malformed { .. }));
    assert!(matches!(one(&SPEAKFEEL2, "03 49 02 01")[0], Event::Unknown { .. }));
}

#[test]
fn tx_frames_parse_back_and_corrupt_ones_are_rejected() {
    let mut c = codec(&I7);
    let frames = c.encode(&Command::SetAncLevel(3)).unwrap();
    assert_eq!(wire::parse_tx(&frames[0]), Some((0, &[0x2c, 0x03][..])));
    let next = c.encode(&Command::SetAncLevel(4)).unwrap();
    assert_eq!(wire::parse_tx(&next[0]).map(|(seq, _)| seq), Some(1));

    let mut bad_sum = frames[0].clone();
    bad_sum[3] ^= 0x01;
    assert_eq!(wire::parse_tx(&bad_sum), None);
    let mut bad_len = frames[0].clone();
    bad_len[2] = 3;
    assert_eq!(wire::parse_tx(&bad_len), None);
    assert_eq!(wire::parse_tx(&frames[0][..frames[0].len() - 1]), None);
    assert_eq!(wire::parse_tx(&[]), None);
}

#[test]
fn built_records_feed_back_through_the_receive_path() {
    let records = [wire::record(0x2c, &[0x03]), wire::record(0x0e, &[0x01])].concat();
    for checksum in [Checksum::Whole, Checksum::Records] {
        let events = codec(&I7).feed(&wire::rx_frame(&records, checksum));
        assert_eq!(events, vec![Event::AncLevel(3), Event::GameMode(true)]);
    }
}

mod simulator {
    use super::super::wire::{self, field};
    use super::hex;
    use crate::models::MODELS;
    use crate::models::{EARFEEL_I7 as I7, OPENFEEL_MK2};
    use crate::sim::{Behavior, SimHeadphone};
    use crate::{
        Capability as C, Codec, Command, Event, Family, FindTarget, Gesture, LocalTime, ModelSpec,
        NoiseMode, PromptLanguage, Side, SpatialContent, SpatialMode, TouchSlot,
    };

    fn v2_models() -> impl Iterator<Item = &'static ModelSpec> {
        MODELS.iter().filter(|m| matches!(m.family, Family::RsCommonV2(_)))
    }

    struct Rig {
        sim: SimHeadphone,
        codec: Box<dyn Codec>,
    }

    impl Rig {
        fn new(model: &'static ModelSpec) -> Self {
            Self { sim: SimHeadphone::new(model), codec: super::codec(model) }
        }

        fn send(&mut self, frames: &[Vec<u8>]) -> Vec<Event> {
            let mut events = Vec::new();
            for frame in frames {
                for notification in self.sim.write(frame) {
                    events.extend(self.codec.feed(&notification));
                }
            }
            events
        }

        fn command(&mut self, command: &Command) -> Vec<Event> {
            let frames = self.codec.encode(command).unwrap();
            self.send(&frames)
        }

        fn query(&mut self, capabilities: &[C]) -> Vec<Event> {
            let frames = self.codec.query(capabilities).unwrap();
            self.send(&frames)
        }

        fn handshake(&mut self) -> Vec<Event> {
            let frames: Vec<Vec<u8>> =
                self.codec.init_sequence().into_iter().map(|step| step.frame).collect();
            self.send(&frames)
        }
    }

    fn readable(model: &ModelSpec) -> Vec<C> {
        model
            .capabilities
            .iter()
            .copied()
            .filter(|&c| c != C::FindDevice && !wire::query_ids(c).is_empty())
            .collect()
    }

    fn clean(events: &[Event]) -> bool {
        events.iter().all(|e| !matches!(e, Event::Unknown { .. } | Event::Malformed { .. }))
    }

    fn reports(event: &Event, capability: C) -> bool {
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
                | (C::BassBoost, Event::BassBoost(_))
                | (C::GameMode, Event::GameMode(_))
                | (C::Multipoint, Event::Multipoint(_))
                | (C::AudioMode, Event::AudioMode(_))
                | (C::TouchEnabled, Event::TouchEnabled(_))
                | (C::TouchActions, Event::TouchActions(_))
                | (C::EarDetection, Event::EarDetection(_))
                | (C::PromptVolume, Event::PromptVolume(_))
                | (C::PromptLanguage, Event::PromptLanguage(_))
                | (C::FindDevice, Event::FindStatus { .. })
                | (C::GainLevel, Event::GainLevel(_))
                | (C::HearingProtection, Event::HearingProtection(_))
                | (C::SpatialAudio, Event::SpatialAudio(_))
                | (C::SpatialAudio, Event::SpatialMode(_))
                | (C::SpatialAudio, Event::SpatialContent(_))
                | (C::EarAdaptive, Event::EarAdaptive(_))
                | (C::TapControl, Event::TapEnabled(_))
                | (C::TapControl, Event::TapActions(_))
                | (C::IndependentMic, Event::IndependentMicActive(_))
                | (C::IndependentMic, Event::IndependentMicMode(_))
        )
    }

    fn capability_of(command: &Command) -> C {
        match command {
            Command::SetNoiseMode(_) => C::NoiseMode,
            Command::SetAncLevel(_) => C::AncLevel,
            Command::SetTransparencyLevel(_) => C::TransparencyLevel,
            Command::SetAncCycle(_) => C::AncCycle,
            Command::SetEqPreset(_) => C::EqPreset,
            Command::SetCustomEq(_) => C::CustomEq,
            Command::SetBassBoost(_) => C::BassBoost,
            Command::SetGameMode(_) => C::GameMode,
            Command::SetMultipoint(_) => C::Multipoint,
            Command::SetAudioMode(_) => C::AudioMode,
            Command::SetTouchEnabled(_) => C::TouchEnabled,
            Command::SetTouchAction { .. } => C::TouchActions,
            Command::SetEarDetection(_) => C::EarDetection,
            Command::SetPromptVolume(_) => C::PromptVolume,
            Command::SetPromptLanguage(_) => C::PromptLanguage,
            Command::FindDevice(_) => C::FindDevice,
            Command::SetGainLevel(_) => C::GainLevel,
            Command::SetHearingProtection(_) => C::HearingProtection,
            Command::SetHideSearch(_) => C::HideSearch,
            Command::SetSpatialAudio(_)
            | Command::SetSpatialMode(_)
            | Command::SetSpatialContent(_) => C::SpatialAudio,
            Command::SetEarAdaptive(_) => C::EarAdaptive,
            Command::SetTapEnabled(_) | Command::SetTapAction { .. } => C::TapControl,
            Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
                C::IndependentMic
            }
            Command::SyncTime(_) => C::TimeSync,
        }
    }

    fn confirmed(command: &Command, events: &[Event]) -> bool {
        let has = |event: Event| events.contains(&event);
        let slot_bound = |slot: &TouchSlot, action: &u8| {
            events.iter().any(|e| match e {
                Event::TouchActions(list) | Event::TapActions(list) => {
                    list.contains(&(*slot, *action))
                }
                _ => false,
            })
        };
        match command {
            Command::SetNoiseMode(m) => has(Event::NoiseMode(*m)),
            Command::SetAncLevel(l) => has(Event::AncLevel(*l)),
            Command::SetTransparencyLevel(l) => has(Event::TransparencyLevel(*l)),
            Command::SetAncCycle(modes) => has(Event::AncCycle(
                wire::ANC_CYCLE_ORDER.iter().filter(|m| modes.contains(m)).copied().collect(),
            )),
            Command::SetEqPreset(v) => has(Event::EqPreset(*v)),
            Command::SetCustomEq(gains) => has(Event::CustomEq(gains.clone())),
            Command::SetBassBoost(l) => has(Event::BassBoost(*l)),
            Command::SetGameMode(on) => has(Event::GameMode(*on)),
            Command::SetMultipoint(on) => has(Event::Multipoint(*on)),
            Command::SetAudioMode(v) => has(Event::AudioMode(*v)),
            Command::SetTouchEnabled(on) => has(Event::TouchEnabled(*on)),
            Command::SetTouchAction { slot, action } | Command::SetTapAction { slot, action } => {
                slot_bound(slot, action)
            }
            Command::SetEarDetection(on) => has(Event::EarDetection(*on)),
            Command::SetPromptVolume(l) => has(Event::PromptVolume(*l)),
            Command::SetPromptLanguage(l) => has(Event::PromptLanguage(*l)),
            Command::FindDevice(target) => {
                let (left, right) = match target {
                    FindTarget::Left => (Some(true), None),
                    FindTarget::Right => (None, Some(true)),
                    FindTarget::Both => (Some(true), Some(true)),
                    FindTarget::Stop => (Some(false), Some(false)),
                };
                has(Event::FindStatus { left, right })
            }
            Command::SetGainLevel(l) => has(Event::GainLevel(*l)),
            Command::SetHearingProtection(l) => has(Event::HearingProtection(*l)),
            Command::SetSpatialAudio(on) => has(Event::SpatialAudio(*on)),
            Command::SetSpatialMode(m) => has(Event::SpatialMode(*m)),
            Command::SetSpatialContent(c) => has(Event::SpatialContent(*c)),
            Command::SetEarAdaptive(on) => has(Event::EarAdaptive(*on)),
            Command::SetTapEnabled(on) => has(Event::TapEnabled(*on)),
            Command::SetIndependentMicActive(on) => has(Event::IndependentMicActive(*on)),
            Command::SetIndependentMicMode(on) => has(Event::IndependentMicMode(*on)),
            Command::SetHideSearch(_) | Command::SyncTime(_) => false,
        }
    }

    /// Mode is only reported on while the microphone is active.
    fn prelude(rig: &mut Rig, command: &Command) {
        if matches!(command, Command::SetIndependentMicMode(_)) {
            rig.command(&Command::SetIndependentMicActive(true));
        }
    }

    type Toggle = (C, fn(bool) -> Command);

    /// Every command the model offers, with every value its lists name.
    fn setters(m: &ModelSpec) -> Vec<Command> {
        let mut c: Vec<Command> = Vec::new();
        c.extend(m.noise_modes.iter().map(|&x| Command::SetNoiseMode(x)));
        c.extend(m.anc_levels.iter().map(|&l| Command::SetAncLevel(l)));
        c.extend(m.transparency_levels.iter().map(|&l| Command::SetTransparencyLevel(l)));
        if m.has(C::AncCycle) {
            let modes: Vec<NoiseMode> = m
                .noise_modes
                .iter()
                .copied()
                .filter(|n| wire::ANC_CYCLE_ORDER.contains(n))
                .collect();
            c.push(Command::SetAncCycle(modes[..1].to_vec()));
            c.push(Command::SetAncCycle(modes));
        }
        c.extend(
            m.eq_presets
                .iter()
                .filter(|o| o.value != wire::EQ_BASS_BOOST)
                .map(|o| Command::SetEqPreset(o.value)),
        );
        if m.has(C::CustomEq) {
            c.push(Command::SetCustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1]));
        }
        c.extend(m.bass_boost_levels.iter().map(|&l| Command::SetBassBoost(l)));
        c.extend(m.audio_modes.iter().map(|o| Command::SetAudioMode(o.value)));
        let toggles: [Toggle; 9] = [
            (C::GameMode, Command::SetGameMode),
            (C::Multipoint, Command::SetMultipoint),
            (C::TouchEnabled, Command::SetTouchEnabled),
            (C::EarDetection, Command::SetEarDetection),
            (C::SpatialAudio, Command::SetSpatialAudio),
            (C::EarAdaptive, Command::SetEarAdaptive),
            (C::TapControl, Command::SetTapEnabled),
            (C::IndependentMic, Command::SetIndependentMicActive),
            (C::IndependentMic, Command::SetIndependentMicMode),
        ];
        for (capability, command) in toggles {
            if m.has(capability) {
                c.extend([command(true), command(false)]);
            }
        }
        for &slot in m.touch_slots {
            c.extend(
                m.touch_actions.iter().map(|o| Command::SetTouchAction { slot, action: o.value }),
            );
        }
        c.extend(m.prompt_volume_levels.iter().map(|&l| Command::SetPromptVolume(l)));
        if m.has(C::PromptLanguage) {
            c.push(Command::SetPromptLanguage(PromptLanguage::Chinese));
            c.push(Command::SetPromptLanguage(PromptLanguage::English));
        }
        c.extend(m.find_targets.iter().map(|&t| Command::FindDevice(t)));
        if m.has(C::GainLevel) {
            c.extend((0..=2).map(Command::SetGainLevel));
        }
        if m.has(C::HearingProtection) {
            c.extend((0..=6).map(Command::SetHearingProtection));
        }
        if m.has(C::SpatialAudio) {
            c.extend(
                [SpatialMode::Off, SpatialMode::HeadTracking, SpatialMode::Fixed]
                    .map(Command::SetSpatialMode),
            );
            c.extend(
                [
                    SpatialContent::Tv,
                    SpatialContent::Music,
                    SpatialContent::Movie,
                    SpatialContent::Game,
                ]
                .map(Command::SetSpatialContent),
            );
        }
        if m.has(C::TapControl) {
            for side in [Side::Left, Side::Right] {
                for gesture in [Gesture::Double, Gesture::Triple] {
                    let slot = TouchSlot { side, gesture };
                    c.extend(
                        m.touch_actions
                            .iter()
                            .map(|o| Command::SetTapAction { slot, action: o.value }),
                    );
                }
            }
        }
        c
    }

    fn universe() -> Vec<Command> {
        let slot = TouchSlot { side: Side::Left, gesture: Gesture::Double };
        let time = LocalTime { year: 2026, month: 11, day: 20, hour: 9, minute: 5, second: 8 };
        vec![
            Command::SetNoiseMode(NoiseMode::Anc),
            Command::SetAncLevel(3),
            Command::SetTransparencyLevel(3),
            Command::SetAncCycle(vec![NoiseMode::Anc, NoiseMode::Normal]),
            Command::SetEqPreset(2),
            Command::SetCustomEq(vec![0; 10]),
            Command::SetBassBoost(1),
            Command::SetGameMode(true),
            Command::SetMultipoint(true),
            Command::SetAudioMode(1),
            Command::SetTouchEnabled(false),
            Command::SetTouchAction { slot, action: 0 },
            Command::SetEarDetection(true),
            Command::SetPromptVolume(3),
            Command::SetPromptLanguage(PromptLanguage::English),
            Command::FindDevice(FindTarget::Both),
            Command::SetGainLevel(1),
            Command::SetHearingProtection(1),
            Command::SetSpatialAudio(true),
            Command::SetSpatialMode(SpatialMode::Fixed),
            Command::SetSpatialContent(SpatialContent::Game),
            Command::SetEarAdaptive(true),
            Command::SetTapEnabled(true),
            Command::SetTapAction { slot, action: 0 },
            Command::SetIndependentMicActive(true),
            Command::SetIndependentMicMode(true),
            Command::SyncTime(time),
        ]
    }

    #[test]
    fn handshake_reports_what_the_model_offers() {
        for model in v2_models() {
            let mut rig = Rig::new(model);
            let events = rig.handshake();
            assert!(clean(&events), "{}: {events:?}", model.id);
            let asked = model.init_query_ids;
            for c in readable(model) {
                let events = rig.query(&[c]);
                assert!(clean(&events), "{} {c:?}: {events:?}", model.id);
                assert!(events.iter().any(|e| reports(e, c)), "{} {c:?}: {events:?}", model.id);
            }
            let mut rig = Rig::new(model);
            let handshake = rig.handshake();
            for c in readable(model) {
                if wire::query_ids(c).iter().all(|id| asked.contains(id)) {
                    assert!(handshake.iter().any(|e| reports(e, c)), "{} {c:?}", model.id);
                }
            }
        }
    }

    #[test]
    fn accepted_setters_are_reported_and_then_queried() {
        for model in v2_models() {
            for command in setters(model) {
                let mut rig = Rig::new(model);
                prelude(&mut rig, &command);
                let events = rig.command(&command);
                assert!(clean(&events), "{} {command:?}: {events:?}", model.id);
                assert!(confirmed(&command, &events), "{} {command:?}: {events:?}", model.id);
                let capability = capability_of(&command);
                if capability == C::FindDevice {
                    continue;
                }
                let queried = rig.query(&[capability]);
                assert!(confirmed(&command, &queried), "{} {command:?}: {queried:?}", model.id);
            }
        }
    }

    #[test]
    fn silent_applies_the_setter_but_reports_nothing() {
        for model in v2_models() {
            for command in setters(model) {
                let capability = capability_of(&command);
                let mut rig = Rig::new(model);
                prelude(&mut rig, &command);
                rig.sim.set(capability, Behavior::Silent);
                let events: Vec<Event> =
                    rig.command(&command).into_iter().filter(|e| reports(e, capability)).collect();
                assert!(events.is_empty(), "{} {command:?}: {events:?}", model.id);
                if capability == C::FindDevice {
                    continue;
                }
                let queried = rig.query(&[capability]);
                assert!(queried.is_empty(), "{} {command:?}: {queried:?}", model.id);
                rig.sim.set(capability, Behavior::Normal);
                let queried = rig.query(&[capability]);
                assert!(confirmed(&command, &queried), "{} {command:?}: {queried:?}", model.id);
            }
        }
    }

    #[test]
    fn ignored_reports_the_old_value() {
        for model in v2_models() {
            for command in setters(model) {
                let capability = capability_of(&command);
                if capability == C::FindDevice {
                    continue;
                }
                let mut rig = Rig::new(model);
                prelude(&mut rig, &command);
                let of_capability = |events: Vec<Event>| -> Vec<Event> {
                    events.into_iter().filter(|e| reports(e, capability)).collect()
                };
                let before = of_capability(rig.query(&[capability]));
                rig.sim.set(capability, Behavior::Ignored);
                let reported = of_capability(rig.command(&command));
                let after = of_capability(rig.query(&[capability]));
                assert!(!reported.is_empty(), "{} {command:?}", model.id);
                assert!(reported.iter().all(|e| before.contains(e)), "{} {command:?}", model.id);
                assert_eq!(after, before, "{} {command:?}", model.id);
            }
        }
    }

    #[test]
    fn find_is_only_reported_after_a_command_and_never_for_a_query() {
        for model in v2_models().filter(|m| m.has(C::FindDevice)) {
            let mut rig = Rig::new(model);
            let query = [vec![wire::QUERY, field::FIND_DEVICE]];
            let frames = [wire::tx_frame(0, &query[0])];
            assert!(rig.send(&frames).is_empty(), "{}", model.id);
            rig.sim.set(C::FindDevice, Behavior::Ignored);
            let command = Command::FindDevice(model.find_targets[0]);
            assert!(rig.command(&command).is_empty(), "{}", model.id);
        }
    }

    #[test]
    fn a_record_shared_by_two_capabilities_follows_the_strictest_behavior() {
        let mut rig = Rig::new(&OPENFEEL_MK2);
        rig.sim.set(C::EqPreset, Behavior::Silent);
        let preset = Command::SetEqPreset(4);
        assert!(rig.command(&preset).is_empty());
        assert!(rig.query(&[C::BassBoost]).is_empty());

        rig.sim.set(C::EqPreset, Behavior::Ignored);
        rig.sim.set(C::BassBoost, Behavior::Silent);
        assert!(rig.command(&Command::SetBassBoost(2)).is_empty());
        rig.sim.set(C::EqPreset, Behavior::Normal);
        rig.sim.set(C::BassBoost, Behavior::Normal);
        let events = rig.query(&[C::BassBoost]);
        assert_eq!(events, vec![Event::EqPreset(5), Event::BassBoost(2)]);

        rig.sim.set(C::BassBoost, Behavior::Ignored);
        let events = rig.command(&preset);
        assert_eq!(events, vec![Event::EqPreset(5), Event::BassBoost(2)]);
    }

    #[test]
    fn silence_drops_only_that_capabilitys_part_of_a_batch_query() {
        let mut rig = Rig::new(&I7);
        rig.sim.set(C::Battery, Behavior::Silent);
        let events = rig.query(&[C::Battery, C::Firmware]);
        assert!(matches!(events.as_slice(), [Event::Firmware { .. }]), "{events:?}");
    }

    fn corruptions(frame: &[u8]) -> Vec<Vec<u8>> {
        let mut out: Vec<Vec<u8>> = (0..frame.len()).map(|len| frame[..len].to_vec()).collect();
        for index in 0..frame.len() {
            let mut flipped = frame.to_vec();
            flipped[index] ^= 0x01;
            out.push(flipped);
        }
        out.push([frame, &[0x00]].concat());
        out.push([&[0x00], frame].concat());
        out.push([frame, frame].concat());
        out
    }

    fn untouched(model: &'static ModelSpec, frames: &[Vec<u8>]) {
        let mut rig = Rig::new(model);
        let capabilities = readable(model);
        let before = rig.query(&capabilities);
        for frame in frames {
            let replies = rig.sim.write(frame);
            assert!(replies.is_empty(), "{} {frame:02x?}: {replies:02x?}", model.id);
        }
        assert_eq!(rig.query(&capabilities), before, "{}", model.id);
    }

    #[test]
    fn broken_frames_change_nothing() {
        for model in v2_models() {
            let mut codec = super::codec(model);
            let mut valid: Vec<Vec<u8>> =
                setters(model).iter().flat_map(|c| codec.encode(c).unwrap()).collect();
            valid.extend(codec.query(&readable(model)).unwrap());
            valid.extend(codec.init_sequence().into_iter().map(|step| step.frame));
            let broken: Vec<Vec<u8>> = valid.iter().flat_map(|f| corruptions(f)).collect();
            untouched(model, &broken);
        }
    }

    #[test]
    fn unknown_keys_and_unusable_values_change_nothing() {
        use field::*;
        let bodies: Vec<Vec<u8>> = vec![
            vec![NOISE_MODE, 0],
            vec![NOISE_MODE, 9],
            vec![NOISE_MODE],
            vec![ANC_LEVEL, 2],
            vec![TRANSPARENCY_LEVEL, 4],
            vec![PROMPT_VOLUME, 6],
            vec![GAME_MODE, 2],
            vec![GAME_MODE],
            vec![GAME_MODE, 1, 1],
            vec![MULTIPOINT, 2],
            vec![TOUCH_ENABLED, 2],
            vec![EAR_DETECTION, 0xff],
            vec![EQ, 0x7f],
            vec![EQ, 5],
            vec![EQ, 5, 9],
            vec![EQ, 4, 0],
            vec![EQ],
            vec![CUSTOM_EQ, 1, 2, 3],
            vec![CUSTOM_EQ, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f],
            vec![ANC_CYCLE, 1, 1, 1],
            vec![ANC_CYCLE, 2, 0, 0, 0],
            vec![AUDIO_MODE, 0x42],
            vec![PROMPT_LANGUAGE, 2],
            vec![TOUCH_ACTIONS, 0x55, 0],
            vec![TOUCH_ACTIONS, 0x01],
            vec![TOUCH_ACTIONS, 0x01, 0xee],
            vec![TAP_ACTIONS, 0x01, 0],
            vec![TAP_ACTIONS, 0x02, 0xee],
            vec![GAIN_LEVEL, 3],
            vec![HEARING_PROTECTION, 7],
            vec![SPATIAL_MODE, 3],
            vec![SPATIAL_CONTENT, 4],
            vec![INDEPENDENT_MIC, 2, 1],
            vec![INDEPENDENT_MIC, 0, 2],
            vec![EAR_ADAPTIVE, 2],
            vec![TAP_ENABLED, 2],
            vec![FIND_DEVICE, 0],
            vec![FIND_DEVICE, 5],
            vec![FIND_DEVICE],
            vec![0x12, 1],
            vec![0x77, 1, 2, 3],
            vec![0xfe],
            vec![BATTERY, 1, 2, 3],
            vec![FIRMWARE, 1, 2, 3],
            vec![TIME_SYNC, 0x14, 0x1a, 0x0b, 0x14, 0x09, 0x05, 0x08],
            vec![wire::QUERY],
            vec![wire::QUERY, 0x12, 0x77],
            vec![wire::QUERY, FIND_DEVICE],
        ];
        let mut frames: Vec<Vec<u8>> = bodies.iter().map(|body| wire::tx_frame(7, body)).collect();
        frames.push(vec![0xff, 0x00, 0x00, 0xff, 0xaa]);
        for model in v2_models() {
            untouched(model, &frames);
        }
    }

    #[test]
    fn commands_of_capabilities_the_model_lacks_change_nothing() {
        for model in v2_models() {
            let mut codec = super::codec(model);
            let frames: Vec<Vec<u8>> = universe()
                .iter()
                .filter(|c| !model.has(capability_of(c)))
                .flat_map(|c| codec.encode(c).unwrap())
                .collect();
            untouched(model, &frames);
        }
    }

    #[test]
    fn documented_noise_mode_vector() {
        let mut sim = SimHeadphone::new(&I7);
        let replies = sim.write(&hex("ff 00 02 09 01 0b aa"));
        assert_eq!(replies, vec![hex("dd 00 02 09 01 e9 aa")]);
    }
}
