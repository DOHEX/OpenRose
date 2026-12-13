use super::*;
use crate::adv::{self, unhex};
use crate::models::{EARFREE_I3 as I3, EARFREE_I5 as I5, HEADFREE as HF};

use Capability as C;

fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    crate::codec_for(model)
}

fn hex(s: &str) -> Vec<u8> {
    unhex(s).expect("hex")
}

fn rx(group: u8, op: u8, payload: &[u8]) -> Vec<u8> {
    wire::device_frame((group, op), payload)
}

/// Like [`rx`] but `tail` already includes the trailing checksum byte
/// (the `0602` match covers byte 13 too).
fn rx_bare(group: u8, op: u8, tail: &[u8]) -> Vec<u8> {
    let (&sum, payload) = tail.split_last().expect("tail ends with the checksum");
    let frame = rx(group, op, payload);
    assert_eq!(frame.last(), Some(&sum));
    frame
}

fn enc(c: &mut Box<dyn Codec>, cmd: Command) -> Vec<String> {
    c.encode(&cmd).unwrap().iter().map(|f| adv::hex(f)).collect()
}

fn one(c: &mut Box<dyn Codec>, cmd: Command) -> String {
    let mut frames = enc(c, cmd);
    assert_eq!(frames.len(), 1);
    frames.remove(0)
}

fn feed1(c: &mut Box<dyn Codec>, raw: &[u8]) -> Event {
    let mut events = c.feed(raw);
    assert_eq!(events.len(), 1, "{events:?}");
    events.remove(0)
}

fn cell(raw: u8, in_case: Option<bool>) -> Option<BatteryCell> {
    Some(BatteryCell {
        raw,
        percent: (1..=100).contains(&raw).then_some(raw),
        charging: in_case,
        in_case,
    })
}

fn slot(side: Side, gesture: Gesture) -> TouchSlot {
    TouchSlot { side, gesture }
}

#[test]
fn transport_is_the_family_default_and_spp_comes_from_the_model() {
    let t = codec(&I5).transport();
    assert_eq!(t.service, "011bf5da-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write, "00007777-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.notify, "00008888-0000-1000-8000-00805f9b34fb");
    assert_eq!(t.write_gap_ms, 100);
    assert_eq!(t.spp_uuid, None);
    assert_eq!(codec(&HF).transport().spp_uuid, Some("0cf12d31-fac3-4553-bd80-d6832e7b3931"));
    assert_eq!(codec(&I3).model().id, "EARFREE_I3");
}

fn init_hex(model: &'static ModelSpec) -> Vec<String> {
    let steps = codec(model).init_sequence();
    assert!(steps.iter().all(|s| s.delay_ms == 0));
    steps.iter().map(|s| adv::hex(&s.frame)).collect()
}

#[test]
fn i5_init_sequence_matches_the_live_capture_tx_lines() {
    assert_eq!(
        init_hex(&I5),
        [
            "08ee00000001010a0002",
            "08ee00000006020a0008",
            "08ee00000002010a0003",
            "08ee00000006030a0009",
            "08ee00000008010a0009",
            "08ee0000000d010a000e",
            "08ee00000004010a0005",
            "08ee0000000a010a000b",
            "08ee00000006050a000b",
            "08ee0000000c010a000d",
            "08ee00000006070a000d",
            "08ee00000006040a000a",
            "08ee0000000e030a0011",
        ]
    );
}

#[test]
fn i3_init_sequence_matches_the_doc_table() {
    assert_eq!(
        init_hex(&I3),
        [
            "08ee00000001010a0002",
            "08ee00000006020a0008",
            "08ee00000002010a0003",
            "08ee00000006030a0009",
            "08ee00000008010a0009",
            "08ee00000004010a0005",
            "08ee0000000a010a000b",
            "08ee0000000b010a000c",
        ]
    );
}

#[test]
fn headfeel_init_sequence_matches_the_doc_table() {
    assert_eq!(
        init_hex(&HF),
        [
            "08ee00000001010a0002",
            "08ee00000006020a0008",
            "08ee00000002010a0003",
            "08ee00000002020a0004",
            "08ee00000002030a0005",
            "08ee00000006030a0009",
            "08ee00000008010a0009",
            "08ee0000000d010a000e",
            "08ee00000004010a0005",
            "08ee0000000a010a000b",
            "08ee00000001030a0004",
            "08ee00000008010a0009",
            "08ee00000008020a000a",
            "08ee00000008030a000b",
            "08ee00000006070a000d",
            "08ee0000000e060a0014",
            "08ee00000006050a000b",
        ]
    );
}

fn hexes(frames: Vec<Frame>) -> Vec<String> {
    frames.iter().map(|f| adv::hex(f)).collect()
}

#[test]
fn query_picks_the_model_specific_frame_and_dedups() {
    let mut i5 = codec(&I5);
    assert_eq!(hexes(i5.query(&[C::Multipoint, C::AudioMode]).unwrap()), ["08ee00000008010a0009"]);
    assert_eq!(hexes(i5.query(&[C::Battery]).unwrap()), ["08ee00000001010a0002"]);
    assert_eq!(
        hexes(i5.query(&[C::Firmware, C::NoiseMode]).unwrap()),
        ["08ee0000000d010a000e", "08ee00000006020a0008"]
    );

    let mut hf = codec(&HF);
    assert_eq!(
        hexes(hf.query(&[C::Multipoint, C::AudioMode]).unwrap()),
        ["08ee00000008020a000a", "08ee00000008010a0009"]
    );
    assert_eq!(hexes(hf.query(&[C::Battery]).unwrap()), ["08ee00000001030a0004"]);
    assert_eq!(hexes(hf.query(&[C::CustomEq]).unwrap()), ["08ee00000002020a0004"]);
    assert_eq!(hexes(hf.query(&[C::GainLevel]).unwrap()), ["08ee00000002030a0005"]);

    assert_eq!(hexes(codec(&I3).query(&[C::HideSearch]).unwrap()), ["08ee0000000b010a000c"]);
}

#[test]
fn find_device_has_no_query() {
    assert!(matches!(codec(&I5).query(&[C::FindDevice]), Err(EncodeError::NoEncoding(_))));
}

#[test]
fn i5_encode_matches_doc_and_python_vectors() {
    let mut c = codec(&I5);
    assert_eq!(one(&mut c, Command::SetNoiseMode(NoiseMode::Anc)), "08ee00000006820e00010000008d");
    assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008810b00018b");
    assert_eq!(one(&mut c, Command::SetAncLevel(5)), "08ee00000006870b000290");
    assert_eq!(
        one(&mut c, Command::SetTouchAction { slot: slot(Side::Left, Gesture::Double), action: 5 }),
        "08ee00000004810d000001058e"
    );
    assert_eq!(
        one(&mut c, Command::SetAncCycle(vec![NoiseMode::Normal, NoiseMode::Anc])),
        "08ee00000006850e000100000191"
    );
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Stop)), "08ee0000000e820c00030095");
    assert_eq!(
        one(&mut c, Command::SetTouchAction { slot: slot(Side::Right, Gesture::Long), action: 7 }),
        "08ee00000004810d0001030793"
    );
    assert_eq!(one(&mut c, Command::SetTransparencyLevel(3)), "08ee00000006840b00018c");
    assert_eq!(one(&mut c, Command::SetPromptVolume(5)), "08ee0000000e830b000496");
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Left)), "08ee0000000e820c00000193");
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Right)), "08ee0000000e820c00010194");
    assert_eq!(
        one(&mut c, Command::FindDevice(FindTarget::Both)),
        one(&mut c, Command::FindDevice(FindTarget::Left))
    );
}

#[test]
fn i5_remaining_setters() {
    let mut c = codec(&I5);
    assert_eq!(
        one(&mut c, Command::SetNoiseMode(NoiseMode::Normal)),
        "08ee00000006820e00000100008d"
    );
    assert_eq!(one(&mut c, Command::SetNoiseMode(NoiseMode::Wind)), "08ee00000006820e00000001008d");
    assert_eq!(
        one(&mut c, Command::SetNoiseMode(NoiseMode::Transparency)),
        "08ee00000006820e00000000018d"
    );
    assert_eq!(one(&mut c, Command::SetEqPreset(1)), "08ee00000002810b000185");
    assert_eq!(one(&mut c, Command::SetEqPreset(3)), "08ee00000002810b000387");
    assert_eq!(one(&mut c, Command::SetGameMode(true)), "08ee00000006830b00008a");
    assert_eq!(one(&mut c, Command::SetGameMode(false)), "08ee00000006830b00018b");
    assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008810b00008a");
    assert_eq!(one(&mut c, Command::SetAudioMode(0)), "08ee00000008810b00008a");
    assert_eq!(one(&mut c, Command::SetAudioMode(1)), "08ee00000008810b00018b");
    assert_eq!(one(&mut c, Command::SetTouchEnabled(true)), "08ee0000000a810b00008c");
    assert_eq!(one(&mut c, Command::SetTouchEnabled(false)), "08ee0000000a810b00018d");
    assert_eq!(one(&mut c, Command::SetEarDetection(true)), "08ee0000000c810b00008e");
    assert_eq!(one(&mut c, Command::SetEarDetection(false)), "08ee0000000c810b00018f");
    assert_eq!(one(&mut c, Command::SetAncLevel(1)), "08ee00000006870b00008e");
    assert_eq!(one(&mut c, Command::SetTransparencyLevel(5)), "08ee00000006840b00028d");
    assert_eq!(one(&mut c, Command::SetPromptVolume(1)), "08ee0000000e830b000092");
    assert_eq!(
        one(&mut c, Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 0 }),
        "08ee00000004810d0000000088"
    );
}

#[test]
fn i3_encode_uses_three_byte_noise_payload_and_coupled_multipoint() {
    let mut c = codec(&I3);
    assert_eq!(one(&mut c, Command::SetNoiseMode(NoiseMode::Anc)), "08ee00000006820d000100008c");
    assert_eq!(
        one(&mut c, Command::SetNoiseMode(NoiseMode::Transparency)),
        "08ee00000006820d000001008c"
    );
    assert_eq!(one(&mut c, Command::SetNoiseMode(NoiseMode::Normal)), "08ee00000006820d000000018c");
    assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008810b00008a");
    assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008810b00018b");
    assert_eq!(one(&mut c, Command::SetHideSearch(true)), "08ee0000000b810b00018e");
    assert_eq!(one(&mut c, Command::SetHideSearch(false)), "08ee0000000b810b00008d");
    assert_eq!(
        one(
            &mut c,
            Command::SetTouchAction { slot: slot(Side::Right, Gesture::Triple), action: 3 }
        ),
        "08ee00000004810d000102038e"
    );
}

#[test]
fn headfeel_quirks() {
    let mut c = codec(&HF);
    assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008820b00018c");
    assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008820b00008b");
    assert_eq!(one(&mut c, Command::SetAudioMode(2)), "08ee00000008810b00028c");
    assert_eq!(one(&mut c, Command::SetAudioMode(8)), "08ee00000008810b00038d");
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Stop)), "08ee0000000e020c00030015");
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Left)), "08ee0000000e020c00000113");
    assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Right)), "08ee0000000e020c00010114");
    assert_eq!(one(&mut c, Command::SetPromptVolume(5)), "08ee0000000e030b000517");
    assert_eq!(one(&mut c, Command::SetPromptVolume(1)), "08ee0000000e030b000113");
    assert_eq!(one(&mut c, Command::SetAncLevel(5)), "08ee00000006870b000391");
    assert_eq!(one(&mut c, Command::SetAncLevel(3)), "08ee00000006870b000290");
    assert_eq!(one(&mut c, Command::SetAncLevel(1)), "08ee00000006870b00018f");
    assert_eq!(one(&mut c, Command::SetTransparencyLevel(1)), "08ee00000006840b00018c");
    assert_eq!(one(&mut c, Command::SetTransparencyLevel(5)), "08ee00000006840b00038e");
    assert_eq!(one(&mut c, Command::SetGainLevel(0)), "08ee00000002830b000187");
    assert_eq!(one(&mut c, Command::SetGainLevel(2)), "08ee00000002830b000389");
    assert_eq!(
        c.encode(&Command::SetGainLevel(3)),
        Err(EncodeError::InvalidValue("gain level must be 0..=2"))
    );
}

#[test]
fn headfeel_custom_eq_selects_custom_then_sends_a_20_byte_data_frame() {
    let mut c = codec(&HF);
    let frames = c.encode(&Command::SetCustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1])).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!(hexes(vec![frames[0].clone()]), ["08ee00000002810b000387"]);
    assert_eq!(hexes(c.encode(&Command::SetEqPreset(3)).unwrap()), ["08ee00000002810b000387"]);
    assert_eq!(frames[1].len(), 20);
    assert_eq!(hexes(vec![frames[1].clone()]), ["08ee0000000282140000810286830506000181a7"]);
    assert_eq!(
        c.encode(&Command::SetCustomEq(vec![0; 9])),
        Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"))
    );
    assert_eq!(
        c.encode(&Command::SetCustomEq(vec![7, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
        Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"))
    );
}

#[test]
fn levels_outside_1_3_5_are_invalid() {
    let mut c = codec(&I5);
    assert_eq!(
        c.encode(&Command::SetAncLevel(2)),
        Err(EncodeError::InvalidValue("level must be 1, 3 or 5"))
    );
    assert_eq!(
        c.encode(&Command::SetAncLevel(0)),
        Err(EncodeError::InvalidValue("level must be 1, 3 or 5"))
    );
}

#[test]
fn commands_without_a_zt_wire_format_are_no_encoding() {
    let mut c = codec(&I5);
    let time = crate::LocalTime { year: 2026, month: 11, day: 30, hour: 1, minute: 2, second: 3 };
    for cmd in [
        Command::SetBassBoost(1),
        Command::SetPromptLanguage(crate::PromptLanguage::English),
        Command::SetHearingProtection(1),
        Command::SetGainLevel(1),
        Command::SetHideSearch(true),
        Command::SetCustomEq(vec![0; 10]),
        Command::SetSpatialAudio(true),
        Command::SetSpatialMode(crate::SpatialMode::Fixed),
        Command::SetSpatialContent(crate::SpatialContent::Music),
        Command::SetEarAdaptive(true),
        Command::SetTapEnabled(true),
        Command::SetTapAction { slot: slot(Side::Left, Gesture::Single), action: 0 },
        Command::SetIndependentMicActive(true),
        Command::SetIndependentMicMode(true),
        Command::SyncTime(time),
    ] {
        assert!(matches!(c.encode(&cmd), Err(EncodeError::NoEncoding(_))), "{cmd:?}");
    }
}

#[test]
fn decodes_every_live_i5_notification_to_the_recorded_values() {
    let mut c = codec(&I5);
    let battery =
        Event::Battery { left: cell(100, Some(false)), right: cell(98, Some(false)), case: None };
    let live: Vec<(&str, Vec<Event>)> = vec![
        ("09ff00000101011100000164620000ffe2", vec![battery]),
        ("09ff00000106020e000000010020", vec![Event::NoiseMode(NoiseMode::Wind)]),
        ("09ff00000102010b000118", vec![Event::EqPreset(1)]),
        ("09ff00000106030b00011e", vec![Event::GameMode(false)]),
        ("09ff00000108010b00011e", vec![Event::AudioMode(1), Event::Multipoint(false)]),
        (
            "09ff0000010d010e00010205002d",
            vec![Event::Firmware { raw: vec![1, 2, 5], display: "125".into() }],
        ),
        (
            "09ff00000104011200060502040605030746",
            vec![Event::TouchActions(vec![
                (slot(Side::Left, Gesture::Single), 6),
                (slot(Side::Left, Gesture::Double), 5),
                (slot(Side::Left, Gesture::Triple), 2),
                (slot(Side::Left, Gesture::Long), 4),
                (slot(Side::Right, Gesture::Single), 6),
                (slot(Side::Right, Gesture::Double), 5),
                (slot(Side::Right, Gesture::Triple), 3),
                (slot(Side::Right, Gesture::Long), 7),
            ])],
        ),
        ("09ff0000010a010b00001f", vec![Event::TouchEnabled(true)]),
        (
            "09ff00000106050e000101010126",
            vec![Event::AncCycle(vec![
                NoiseMode::Normal,
                NoiseMode::Transparency,
                NoiseMode::Wind,
                NoiseMode::Anc,
            ])],
        ),
        ("09ff0000010c010b000122", vec![Event::EarDetection(false)]),
        ("09ff00000106070b000223", vec![Event::AncLevel(5)]),
        ("09ff00000106040b00001e", vec![Event::TransparencyLevel(1)]),
        ("09ff0000010e030b000126", vec![Event::PromptVolume(2)]),
    ];
    for (raw, expected) in live {
        assert_eq!(c.feed(&hex(raw)), expected, "{raw}");
    }
}

#[test]
fn rx_rejects_bad_checksum_and_invalid_length() {
    let mut c = codec(&I5);
    let mut bad_sum = hex("09ff00000106030b00011e");
    *bad_sum.last_mut().unwrap() ^= 0xFF;
    assert_eq!(
        c.feed(&bad_sum),
        [Event::Malformed { raw: bad_sum, reason: "bad ZT frame checksum" }]
    );
    let bad_len = hex("09ff0000010603050000");
    assert_eq!(
        c.feed(&bad_len),
        [Event::Malformed { raw: bad_len, reason: "invalid ZT frame length" }]
    );
    let mut with_junk = hex("09ff00000106030b00011e");
    with_junk.extend_from_slice(&[0xAA, 0xBB]);
    assert_eq!(
        c.feed(&with_junk),
        [
            Event::GameMode(false),
            Event::Malformed { raw: vec![0xAA, 0xBB], reason: "no 09 FF frame start" },
        ]
    );
}

#[test]
fn battery_slots_and_charging_flags() {
    let mut c = codec(&I5);
    let raw = rx(0x01, 0x01, &[0xAA, 0xBB, 0x64, 0x32, 0x01, 0x00, 0x50]);
    assert_eq!(
        c.feed(&raw),
        [Event::Battery {
            left: cell(100, Some(true)),
            right: cell(50, Some(false)),
            case: cell(80, None)
        }]
    );
    let ff = rx(0x01, 0x01, &[0xAA, 0xBB, 0x64, 0x32, 0x01, 0x00, 0xFF]);
    assert_eq!(
        c.feed(&ff),
        [Event::Battery { left: cell(100, Some(true)), right: cell(50, Some(false)), case: None }]
    );
    let out_of_case = rx(0x01, 0x01, &[0xAA, 0xBB, 0x64, 0x32, 0x00, 0x00, 0x50]);
    assert_eq!(
        c.feed(&out_of_case),
        [Event::Battery { left: cell(100, Some(false)), right: cell(50, Some(false)), case: None }]
    );
    let odd = rx(0x01, 0x01, &[0xAA, 0xBB, 0, 101, 0x01, 0x02, 0x50]);
    let Event::Battery { left, right, .. } = feed1(&mut c, &odd) else { panic!() };
    assert_eq!(
        left,
        Some(BatteryCell { raw: 0, percent: None, charging: Some(true), in_case: Some(true) })
    );
    assert_eq!(
        right,
        Some(BatteryCell { raw: 101, percent: None, charging: Some(true), in_case: Some(true) })
    );
    assert_eq!(
        codec(&I3).feed(&raw),
        [Event::Battery {
            left: cell(100, Some(true)),
            right: cell(50, Some(false)),
            case: cell(80, None)
        }]
    );
}

#[test]
fn headfeel_battery_is_a_single_cell_in_the_case_slot() {
    let mut c = codec(&HF);
    assert_eq!(
        c.feed(&rx(0x01, 0x03, &[0x55, 0, 0, 0, 0, 0, 0, 0])),
        [Event::Battery { left: None, right: None, case: cell(0x55, None) }]
    );
    let hf_0101 = rx(0x01, 0x01, &[0, 0, 1, 0x64, 0x62, 0, 0, 0xFF]);
    assert_eq!(c.feed(&hf_0101), [Event::Unknown { key: vec![1, 1], raw: hf_0101.clone() }]);
    let i5_0103 = rx(0x01, 0x03, &[0x55, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        codec(&I5).feed(&i5_0103),
        [Event::Unknown { key: vec![1, 3], raw: i5_0103.clone() }]
    );
}

#[test]
fn firmware_display_concatenates_low_nibbles_as_decimals() {
    let mut c = codec(&I5);
    assert_eq!(
        c.feed(&rx(0x0D, 0x01, &[0x9A, 0x0B, 0x0C, 0xFF])),
        [Event::Firmware { raw: vec![10, 11, 12], display: "101112".into() }]
    );
}

#[test]
fn noise_tail_is_matched_exactly() {
    let mut c = codec(&I5);
    let table: [(&[u8], NoiseMode); 5] = [
        (&[1, 0, 0, 0, 0x20], NoiseMode::Anc),
        (&[0, 1, 0, 0, 0x20], NoiseMode::Normal),
        (&[0, 0, 1, 0, 0x20], NoiseMode::Wind),
        (&[0, 0, 0, 1, 0x20], NoiseMode::Transparency),
        (&[2, 0, 0, 0, 0x21], NoiseMode::AutoAnc),
    ];
    for (tail, mode) in table {
        let raw = rx_bare(0x06, 0x02, tail);
        assert_eq!(c.feed(&raw), [Event::NoiseMode(mode)]);
    }
    for payload in [&[1u8, 0, 0, 0, 0x20][..], &[1, 1, 0, 0], &[0, 0, 0, 0]] {
        let raw = rx(0x06, 0x02, payload);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 2], raw }]);
    }
    let short = rx(0x06, 0x02, &[1, 0, 0]);
    assert!(matches!(c.feed(&short)[..], [Event::Malformed { .. }]));
}

#[test]
fn find_status_follows_the_i5_cross_assignment_table() {
    let mut c = codec(&I5);
    let table = [
        ([0u8, 1u8], (true, false)),
        ([0, 0], (false, false)),
        ([1, 1], (false, true)),
        ([1, 0], (true, false)),
        ([2, 1], (true, true)),
        ([2, 0], (false, false)),
    ];
    for (payload, (left, right)) in table {
        assert_eq!(
            c.feed(&rx(0x0E, 0x02, &payload)),
            [Event::FindStatus { left: Some(left), right: Some(right) }],
            "{payload:?}"
        );
    }
    for payload in [[3u8, 0u8], [3, 1], [0, 2], [4, 1]] {
        let raw = rx(0x0E, 0x02, &payload);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0x0E, 0x02], raw }]);
    }
    let raw = rx(0x0E, 0x02, &[0, 1]);
    assert_eq!(codec(&HF).feed(&raw), [Event::Unknown { key: vec![0x0E, 0x02], raw }]);
}

#[test]
fn prompt_volume_plus_one_on_i5_but_not_on_headfeel() {
    let mut i5 = codec(&I5);
    for (wire, level) in [(0u8, 1u8), (1, 2), (4, 5)] {
        assert_eq!(i5.feed(&rx(0x0E, 0x03, &[wire])), [Event::PromptVolume(level)]);
    }
    let raw = rx(0x0E, 0x03, &[5]);
    assert_eq!(i5.feed(&raw), [Event::Unknown { key: vec![0x0E, 3], raw }]);
    let mut hf = codec(&HF);
    for level in 1..=5u8 {
        assert_eq!(hf.feed(&rx(0x0E, 0x06, &[0xA0 | level])), [Event::PromptVolume(level)]);
        assert_eq!(hf.feed(&rx(0x0E, 0x06, &[level, 0])), [Event::PromptVolume(level)]);
    }
    let raw = rx(0x0E, 0x06, &[0]);
    assert_eq!(hf.feed(&raw), [Event::Unknown { key: vec![0x0E, 6], raw }]);
    let raw = rx(0x0E, 0x03, &[3]);
    assert_eq!(hf.feed(&raw), [Event::Unknown { key: vec![0x0E, 3], raw }]);
}

#[test]
fn nibble_tags_ignore_the_high_nibble_but_level_tags_do_not() {
    let mut c = codec(&I5);
    assert_eq!(c.feed(&rx(0x06, 0x03, &[0xA0])), [Event::GameMode(true)]);
    assert_eq!(c.feed(&rx(0x0A, 0x01, &[0xA1])), [Event::TouchEnabled(false)]);
    assert_eq!(c.feed(&rx(0x0C, 0x01, &[0xA0])), [Event::EarDetection(true)]);
    assert_eq!(c.feed(&rx(0x02, 0x01, &[0xA3])), [Event::EqPreset(3)]);
    assert_eq!(c.feed(&rx(0x08, 0x01, &[0xA0])), [Event::AudioMode(0), Event::Multipoint(true)]);
    let raw = rx(0x06, 0x07, &[0xA0]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 7], raw }]);
    assert_eq!(c.feed(&rx(0x06, 0x04, &[1])), [Event::TransparencyLevel(3)]);
    let raw = rx(0x06, 0x03, &[2]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 3], raw }]);
    let raw = rx(0x02, 0x01, &[4]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![2, 1], raw }]);
}

#[test]
fn touch_actions_keep_the_record_when_a_slot_is_not_an_action() {
    let mut c = codec(&I5);
    let raw = rx(0x04, 0x01, &[0, 1, 2, 3, 4, 5, 6, 0x0F]);
    let events = c.feed(&raw);
    assert_eq!(events.len(), 2);
    let Event::TouchActions(slots) = &events[0] else { panic!("{events:?}") };
    assert_eq!(slots.len(), 7);
    assert_eq!(slots[6], (slot(Side::Right, Gesture::Triple), 6));
    assert_eq!(events[1], Event::Unknown { key: vec![4, 1], raw });
    assert_eq!(
        c.feed(&rx(0x04, 0x01, &[0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x07])),
        [Event::TouchActions(vec![
            (slot(Side::Left, Gesture::Single), 0),
            (slot(Side::Left, Gesture::Double), 1),
            (slot(Side::Left, Gesture::Triple), 2),
            (slot(Side::Left, Gesture::Long), 3),
            (slot(Side::Right, Gesture::Single), 4),
            (slot(Side::Right, Gesture::Double), 5),
            (slot(Side::Right, Gesture::Triple), 6),
            (slot(Side::Right, Gesture::Long), 7),
        ])]
    );
}

#[test]
fn anc_cycle_flags_use_wire_order_normal_trans_wind_anc() {
    let mut c = codec(&I5);
    assert_eq!(
        c.feed(&rx(0x06, 0x05, &[0x01, 0x00, 0x01, 0x00])),
        [Event::AncCycle(vec![NoiseMode::Normal, NoiseMode::Wind])]
    );
    assert_eq!(c.feed(&rx(0x06, 0x05, &[0, 0, 0, 0])), [Event::AncCycle(vec![])]);
    let raw = rx(0x06, 0x05, &[0, 2, 0, 0]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 5], raw }]);
}

#[test]
fn headfeel_audio_multipoint_gain_and_custom_eq() {
    let mut c = codec(&HF);
    assert_eq!(c.feed(&rx(0x08, 0x01, &[0])), [Event::AudioMode(0)]);
    assert_eq!(c.feed(&rx(0x08, 0x01, &[1])), [Event::AudioMode(1)]);
    assert_eq!(c.feed(&rx(0x08, 0x01, &[2])), [Event::AudioMode(2)]);
    assert_eq!(c.feed(&rx(0x08, 0x01, &[3])), [Event::AudioMode(8)]);
    let raw = rx(0x08, 0x01, &[4]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![8, 1], raw }]);
    assert_eq!(c.feed(&rx(0x08, 0x02, &[1])), [Event::Multipoint(true)]);
    assert_eq!(c.feed(&rx(0x08, 0x02, &[0])), [Event::Multipoint(false)]);
    let raw = rx(0x08, 0x02, &[1]);
    assert_eq!(codec(&I5).feed(&raw), [Event::Unknown { key: vec![8, 2], raw }]);
    assert_eq!(c.feed(&rx(0x02, 0x03, &[1])), [Event::GainLevel(0)]);
    assert_eq!(c.feed(&rx(0x02, 0x03, &[3])), [Event::GainLevel(2)]);
    let raw = rx(0x02, 0x03, &[0]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![2, 3], raw }]);
    let eq = rx(0x02, 0x02, &[0, 0x81, 2, 0x86, 0x83, 5, 6, 0, 1, 0x81]);
    assert_eq!(eq.len(), 20);
    assert_eq!(c.feed(&eq), [Event::CustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1])]);
    assert!(matches!(codec(&I5).feed(&eq)[..], [Event::Unknown { .. }]));
    assert!(matches!(c.feed(&rx(0x02, 0x02, &[0; 9]))[..], [Event::Malformed { .. }]));
}

#[test]
fn i3_hide_search_uses_the_apps_read_polarity() {
    let mut c = codec(&I3);
    assert_eq!(c.feed(&rx(0x0B, 0x01, &[0])), [Event::HideSearch(true)]);
    assert_eq!(c.feed(&rx(0x0B, 0x01, &[1])), [Event::HideSearch(false)]);
    let raw = rx(0x0B, 0x01, &[2]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0x0B, 1], raw }]);
    let raw = rx(0x0B, 0x01, &[0]);
    assert_eq!(codec(&I5).feed(&raw), [Event::Unknown { key: vec![0x0B, 1], raw }]);
}

#[test]
fn headfeel_shares_the_common_tags() {
    let mut c = codec(&HF);
    assert_eq!(c.feed(&rx(0x06, 0x04, &[2])), [Event::TransparencyLevel(5)]);
    assert_eq!(c.feed(&rx(0x06, 0x07, &[0, 2])), [Event::AncLevel(1), Event::TransparencyLevel(5)]);
    assert_eq!(
        c.feed(&rx(0x06, 0x07, &[0, 2, 0])),
        [Event::AncLevel(5), Event::TransparencyLevel(1)]
    );
    assert_eq!(
        c.feed(&rx_bare(0x06, 0x02, &[0, 0, 0, 1, 0x20])),
        [Event::NoiseMode(NoiseMode::Transparency)]
    );
    assert_eq!(c.feed(&rx(0x02, 0x01, &[2])), [Event::EqPreset(2)]);
    let raw = rx(0x08, 0x03, &[1, 2, 3]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![8, 3], raw }]);
}

#[test]
fn unknown_tags_and_short_reports_are_never_dropped() {
    let mut c = codec(&I5);
    let raw = rx(0xFF, 0xFF, &[0x01]);
    assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0xFF, 0xFF], raw }]);
    for key in [(0x0C, 0x00), (0x0E, 0x06), (0x0B, 0x00)] {
        let raw = rx(key.0, key.1, &[0, 0, 0]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![key.0, key.1], raw }]);
    }
    assert!(matches!(c.feed(&[0x08])[..], [Event::Malformed { .. }]));
    assert!(c.feed(&[]).is_empty());
    let short_batt = rx(0x01, 0x01, &[0x00, 0x01, 0x64, 0x62, 0x00]);
    assert_eq!(
        c.feed(&short_batt),
        [Event::Malformed { raw: short_batt, reason: "shorter than the fields this tag reads" }]
    );
}

/// Captured from an i5 (fw 125) on 2026-11-30 during live writes.
#[test]
fn setter_acknowledgements_and_empty_reports_from_a_live_i5() {
    let mut c = codec(&I5);
    assert_eq!(
        c.feed(&hex("09ff00000102810a0096")),
        [Event::Acknowledged { key: vec![0x02, 0x81] }]
    );
    assert_eq!(
        c.feed(&hex("09ff00000106830a009c")),
        [Event::Acknowledged { key: vec![0x06, 0x83] }]
    );
    let empty = hex("09ff00000106020e001f");
    assert_eq!(c.feed(&empty), [Event::Unknown { key: vec![0x06, 0x02], raw: empty.clone() }]);
    assert_eq!(c.feed(&hex("09ff00000106020e000100000020")), [Event::NoiseMode(NoiseMode::Anc)]);
    assert!(!matches!(c.feed(&hex("09ff00000102810a0097"))[..], [Event::Acknowledged { .. }]));
}

#[test]
fn stream_reassembly_handles_splits_coalescing_quirk_resync_and_reset() {
    let mut c = codec(&I5);
    let game = hex("09ff00000106030b00011e");
    let eq = hex("09ff00000102010b000118");
    let empty_noise = hex("09ff00000106020e001f");
    let full_noise = hex("09ff00000106020e000100000020");

    assert!(c.feed(&game[..1]).is_empty());
    assert!(c.feed(&game[1..8]).is_empty());
    assert_eq!(c.feed(&game[8..]), [Event::GameMode(false)]);

    let mut combined = game.clone();
    combined.extend_from_slice(&eq);
    let mut got = Vec::new();
    for &b in &combined {
        got.extend(c.feed(&[b]));
    }
    assert_eq!(got, [Event::GameMode(false), Event::EqPreset(1)]);

    let mut pair = empty_noise.clone();
    pair.extend_from_slice(&full_noise);
    assert_eq!(
        c.feed(&pair),
        [
            Event::Unknown { key: vec![0x06, 0x02], raw: empty_noise },
            Event::NoiseMode(NoiseMode::Anc),
        ]
    );

    let mut resync = game[..6].to_vec();
    resync.extend_from_slice(&eq);
    assert_eq!(
        c.feed(&resync),
        [
            Event::Malformed {
                raw: game[..6].to_vec(),
                reason: "discarded bytes before a valid frame"
            },
            Event::EqPreset(1),
        ]
    );

    assert!(c.feed(&game[..5]).is_empty());
    c.reset();
    assert_eq!(c.feed(&eq), [Event::EqPreset(1)]);

    let mut big = vec![0x09, 0xFF, 0x00, 0x00, 0x01, 0x01, 0x01, 0x01, 0x10];
    big.resize(wire::MAX_BUFFER + 1, 0x00);
    assert!(matches!(
        c.feed(&big)[..],
        [Event::Malformed { reason: "invalid ZT frame length", .. }]
    ));
}

#[test]
fn headfeel_touch_actions_carry_slot_and_action_bytes() {
    let mut hf = codec(&HF);
    assert_eq!(
        one(
            &mut hf,
            Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 7 }
        ),
        "08ee00000004810d000000078f"
    );
    let frame = hf
        .encode(&Command::SetTouchAction { slot: slot(Side::Right, Gesture::Double), action: 7 })
        .unwrap();
    assert_eq!(&frame[0][9..12], &[1, 1, 7]);
    let raw = rx(0x04, 0x01, &[6, 5, 2, 0, 6, 5, 3, 0]);
    let [Event::TouchActions(slots)] = &hf.feed(&raw)[..] else { panic!() };
    assert_eq!(slots.len(), 8);
}

#[test]
fn wire_builders_reproduce_captured_frames_and_parse_host_frames() {
    assert_eq!(wire::i5_empty_noise_report(), hex("09ff00000106020e001f"));
    assert_eq!(wire::device_frame(wire::EQ_PRESET, &[1]), hex("09ff00000102010b000118"));
    assert_eq!(wire::device_frame(wire::SET_EQ_PRESET, &[]), hex("09ff00000102810a0096"));

    let frame = wire::host_frame(wire::SET_TOUCH_ACTION, &[1, 1, 7]);
    assert_eq!(wire::parse_host_frame(&frame), Some((wire::SET_TOUCH_ACTION, &[1u8, 1, 7][..])));
    assert_eq!(wire::parse_host_frame(&frame[..frame.len() - 1]), None);
    let mut bad_sum = frame;
    *bad_sum.last_mut().unwrap() ^= 1;
    assert_eq!(wire::parse_host_frame(&bad_sum), None);
    assert_eq!(wire::parse_host_frame(&wire::device_frame(wire::EQ_PRESET, &[1])), None);
    assert_eq!(wire::parse_host_frame(&[]), None);
}
