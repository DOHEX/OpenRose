use std::collections::{BTreeMap, BTreeSet};

use crate::adv::manufacturer_hex;
use crate::{FindTarget, Gesture, NoiseMode, Side};

use super::*;

/// The only spec of a single-branch configuration.
fn model(id: &str) -> &'static ModelSpec {
    match by_id(id) {
        [one] => {
            assert_eq!(one.branch, None, "{id} is a branch spec; use by_key");
            one
        }
        [] => panic!("{id} not registered"),
        many => panic!("{id} has {} branches; use by_key", many.len()),
    }
}

fn branch(id: &str, prefix: &str) -> &'static ModelSpec {
    by_key(id, Some(prefix)).unwrap_or_else(|| panic!("{id}/{prefix} not registered"))
}

fn slots(m: &ModelSpec) -> Vec<(Side, Gesture)> {
    m.touch_slots.iter().map(|s| (s.side, s.gesture)).collect()
}

fn values(list: &[OptionValue]) -> Vec<u8> {
    list.iter().map(|o| o.value).collect()
}

fn all_distinct<T: PartialEq>(items: &[T]) -> bool {
    items.iter().enumerate().all(|(i, a)| items[i + 1..].iter().all(|b| a != b))
}

fn cap_name(c: &Capability) -> String {
    format!("{c:?}")
}

#[test]
fn family_counts() {
    let n = |is: fn(&Family) -> bool| {
        MODELS.iter().filter(|m| is(&m.family)).map(|m| m.id).collect::<BTreeSet<_>>().len()
    };
    assert_eq!(n(|f| matches!(f, Family::F8(_))), 6);
    assert_eq!(n(|f| matches!(f, Family::Zt(_))), 3);
    assert_eq!(n(|f| *f == Family::RsCommon), 8);
    assert_eq!(n(|f| matches!(f, Family::RsCommonV2(_))), 34);
    assert_eq!(MODELS.iter().map(|m| m.id).collect::<BTreeSet<_>>().len(), 51);
    assert_eq!(MODELS.len(), 51 + 2 + 1, "OPENFREE has 3 branches, OPENFUN 2");
}

#[test]
fn ids_unique_and_excluded_configs_absent() {
    let keys: BTreeSet<_> = MODELS.iter().map(|m| (m.id, m.branch)).collect();
    assert_eq!(keys.len(), MODELS.len(), "(id, branch) must be unique");
    let mut closed: BTreeSet<&str> = BTreeSet::new();
    for (i, m) in MODELS.iter().enumerate() {
        if i > 0 && MODELS[i - 1].id != m.id {
            assert!(closed.insert(MODELS[i - 1].id), "{} is split in MODELS", MODELS[i - 1].id);
            assert!(!closed.contains(m.id), "{} is split in MODELS", m.id);
        }
    }
    for m in MODELS {
        let siblings = by_id(m.id);
        assert_eq!(m.branch.is_some(), siblings.len() > 1, "{}", m.id);
        if let Some(b) = m.branch {
            assert_eq!(m.prefixes, [b], "{} branch {b}", m.id);
        }
    }
    for excluded in ["UNKNOWN", "RS_COMMON", "RS_COMMON_V2", "AURAMIC", "RZ_200GT"] {
        assert!(by_id(excluded).is_empty(), "{excluded} must not be registered");
    }
    assert_eq!(by_id("MAGICIAN").len(), 1);
    assert!(by_id("earfree_i5").is_empty(), "ids are case-sensitive enum names");
    assert_eq!(by_id("OPENFREE").len(), 3);
    assert_eq!(by_id("OPENFUN").len(), 2);
    assert!(by_key("OPENFREE", None).is_none());
    assert!(by_key("EARFREE_I5", None).is_some());
}

#[test]
fn seen_in_matches_release_history() {
    for id in [
        "CAMBRIAN_S",
        "OPENLINK",
        "SPORTFEEL_8912F",
        "BUDSFEEL_AE_NEO",
        "EARFEEL_IE_NEO",
        "EARFEEL_IE2",
    ] {
        assert_eq!(model(id).seen_in, ["3.8.6", "3.8.7"], "{id}");
    }
    for id in ["EARFEEL_I7S", "RS1"] {
        assert_eq!(model(id).seen_in, ["3.8.7"], "{id}");
    }
    assert_eq!(model("MAGICIAN").seen_in, ["3.8.0"]);
    assert_eq!(model("EARFREE_I5").seen_in, ["3.8.0", "3.8.6", "3.8.7"]);
    let all = MODELS.iter().filter(|m| m.seen_in.len() == 3).map(|m| m.id).collect::<BTreeSet<_>>();
    assert_eq!(all.len(), 42, "42 configs are registered by all three versions");
}

#[test]
fn prefixes_are_unique_normalized_and_sized() {
    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for m in MODELS {
        assert!(!m.prefixes.is_empty(), "{} has no prefix", m.id);
        for p in m.prefixes {
            assert!(matches!(p.len(), 6 | 8 | 12), "{} prefix {p}", m.id);
            assert!(
                p.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{} prefix {p} is not lowercase hex",
                m.id
            );
            if let Some(prev) = owner.insert(p, m.id) {
                panic!("prefix {p} registered by both {prev} and {}", m.id);
            }
        }
    }
}

#[test]
fn no_prefix_shadows_another_models_longer_prefix() {
    for a in MODELS {
        for pa in a.prefixes {
            for b in MODELS {
                for pb in b.prefixes {
                    if a.id != b.id && pb.len() > pa.len() {
                        assert!(
                            !pb.starts_with(pa),
                            "{pa} ({}) is a prefix of {pb} ({})",
                            a.id,
                            b.id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn every_prefix_identifies_its_own_model() {
    for m in MODELS {
        for p in m.prefixes {
            let padded = format!("{p}00ff1234abcd");
            let hit = identify(&padded).unwrap_or_else(|| panic!("{p} not identified"));
            assert!(
                std::ptr::eq(hit, m),
                "{p}: got {}/{:?}, want {}/{:?}",
                hit.id,
                hit.branch,
                m.id,
                m.branch
            );
            let hit = identify(&padded.to_uppercase()).unwrap();
            assert!(std::ptr::eq(hit, m), "{p} upper");
        }
    }
}

#[test]
fn i5_advertisement_identifies_earfree_i5() {
    let hex = manufacturer_hex(&[(0x5352, &[0x00, 0x01, 0x00, 0x01, 0x12, 0x34])]);
    assert_eq!(hex, "5253000100011234");
    assert_eq!(identify(&hex).map(|m| m.id), Some("EARFREE_I5"));
    assert_eq!(identify("525300010001").map(|m| m.id), Some("EARFREE_I5"));
    assert!(identify("52530001000").is_none());
    assert_eq!(identify("525300020002aa").map(|m| m.id), Some("HEADFREE"));
    assert!(identify("525300030003aa").is_none());
}

#[test]
fn i3_matches_both_six_char_prefixes() {
    assert_eq!(identify("f10203aabbccdd").map(|m| m.id), Some("EARFREE_I3"));
    assert_eq!(identify("010203aabbccdd").map(|m| m.id), Some("EARFREE_I3"));
    assert!(identify("f1020").is_none());
}

#[test]
fn openfeel_three_branches_and_neighbours() {
    for p in ["0b0a0a0b", "0b0a0a0c", "0b0a0a0d"] {
        let hit = identify(&format!("{p}0102")).unwrap();
        assert_eq!((hit.id, hit.branch), ("OPENFREE", Some(p)), "{p}");
    }
    assert_eq!(
        identify("0b0a0a0e00").map(|m| (m.id, m.branch)),
        Some(("OPENFUN", Some("0b0a0a0e")))
    );
    assert_eq!(
        identify("0b0a0a1000").map(|m| (m.id, m.branch)),
        Some(("OPENFUN", Some("0b0a0a10")))
    );
    assert_eq!(identify("0b0a0a0f00").map(|m| m.id), Some("SPORTFREE"));
    assert_eq!(identify("0b0a0a1100").map(|m| m.id), Some("JASMINE"));
    assert!(identify("0b0a0a0a00").is_none());
}

#[test]
fn generic_debug_configs_never_match() {
    assert!(identify("0a0b0a0b0000").is_none());
    assert!(identify("0a0b0a0c0000").is_none());
    assert_eq!(identify("0a0b0a0d0000").map(|m| m.id), Some("KY01"));
    assert_eq!(identify("0b0e0a0d0000").map(|m| m.id), Some("MAGICIAN"));
}

#[test]
fn longest_prefix_wins_over_shorter_ones() {
    const fn spec(id: &'static str, prefixes: &'static [&'static str]) -> ModelSpec {
        ModelSpec { id, prefixes, ..AGATE }
    }
    let models =
        [spec("SHORT", &["aabbcc"]), spec("MID", &["aabbccdd"]), spec("LONG", &["aabbccddeeff"])];
    let id = |h: &str| identify_in(&models, h).map(|m| m.id);
    assert_eq!(id("aabbccddeeff00"), Some("LONG"));
    assert_eq!(id("aabbccddeef000"), Some("MID"));
    assert_eq!(id("aabbccdd"), Some("MID"));
    assert_eq!(id("aabbcc99"), Some("SHORT"));
    assert_eq!(id("aabb"), None);
    assert_eq!(id("AABBCCDDEEFF"), Some("LONG"));
}

#[test]
fn option_values_are_unique_per_list() {
    for m in MODELS {
        for (what, list) in [
            ("eq_presets", m.eq_presets),
            ("audio_modes", m.audio_modes),
            ("touch_actions", m.touch_actions),
        ] {
            let vals = values(list);
            let uniq: BTreeSet<_> = vals.iter().collect();
            assert_eq!(uniq.len(), vals.len(), "{} {what} has duplicate values {vals:?}", m.id);
            let names: BTreeSet<_> = list.iter().map(|o| o.name).collect();
            assert_eq!(names.len(), list.len(), "{} {what} has duplicate names", m.id);
            assert!(list.iter().all(|o| !o.name.is_empty()));
        }
        for (what, levels) in [
            ("anc_levels", m.anc_levels),
            ("transparency_levels", m.transparency_levels),
            ("prompt_volume_levels", m.prompt_volume_levels),
        ] {
            assert!(
                levels.windows(2).all(|w| w[0] < w[1]),
                "{} {what} not strictly ascending",
                m.id
            );
        }
        assert!(all_distinct(m.touch_slots), "{} duplicate touch slots", m.id);
        assert!(all_distinct(m.noise_modes), "{} duplicate noise modes", m.id);
        assert!(all_distinct(m.capabilities), "{} duplicate capabilities", m.id);
    }
}

#[test]
fn capabilities_agree_with_their_option_data() {
    for m in MODELS {
        let id = m.id;
        let has = |c| m.has(c);
        assert!(has(Capability::Battery), "{id}");
        assert_eq!(has(Capability::NoiseMode), !m.noise_modes.is_empty(), "{id} noise");
        assert_eq!(has(Capability::AncLevel), !m.anc_levels.is_empty(), "{id} anc level");
        assert_eq!(
            has(Capability::TransparencyLevel),
            !m.transparency_levels.is_empty(),
            "{id} transparency level"
        );
        if has(Capability::AncLevel) || has(Capability::TransparencyLevel) {
            assert!(has(Capability::NoiseMode), "{id} levels without noise control");
        }
        assert_eq!(has(Capability::EqPreset), !m.eq_presets.is_empty(), "{id} eq");
        assert_eq!(has(Capability::FindDevice), !m.find_targets.is_empty(), "{id} find");
        let resends = matches!(m.family, Family::RsCommon | Family::RsCommonV2(_));
        match m.init_extra {
            InitExtra::None => {}
            InitExtra::Resend { .. } => assert!(resends, "{id} resend"),
            InitExtra::Query(_) | InitExtra::Frame(_) => {
                assert_eq!(m.family, Family::RsCommon, "{id} init extra");
            }
        }
        if has(Capability::CustomEq) {
            assert!(has(Capability::EqPreset), "{id} custom EQ without EQ panel");
            let slot = if matches!(m.family, Family::Zt(_)) { 3 } else { 4 };
            assert!(
                m.eq_presets.iter().any(|o| o.name == "customCurve" && o.value == slot),
                "{id}: custom EQ needs its preset slot {slot}"
            );
        }
        assert_eq!(has(Capability::AudioMode), !m.audio_modes.is_empty(), "{id} audio");
        assert_eq!(
            has(Capability::TouchActions),
            !m.touch_actions.is_empty(),
            "{id} touch actions"
        );
        assert_eq!(has(Capability::TouchActions), !m.touch_slots.is_empty(), "{id} touch slots");
        assert_eq!(has(Capability::BassBoost), !m.bass_boost_levels.is_empty(), "{id} bass boost");
        if has(Capability::TouchEnabled) {
            assert!(has(Capability::TouchActions), "{id} touch switch without touch panel");
        }
        assert_eq!(
            has(Capability::PromptVolume),
            !m.prompt_volume_levels.is_empty(),
            "{id} prompt"
        );
        assert!(!m.battery_slots.is_empty(), "{id}");
        assert_eq!(m.single_battery, m.battery_slots == [BatterySlot::Case], "{id} single battery");
        assert!(all_distinct(m.battery_slots), "{id} duplicate battery slot");
        for t in m.thresholds {
            assert!(has(t.capability), "{id} threshold on missing {:?}", t.capability);
            assert!(t.min_firmware > 0);
            if let Some(v) = t.value {
                let known = match t.capability {
                    Capability::PromptVolume => m.prompt_volume_levels.contains(&v),
                    Capability::EqPreset => m.eq_presets.iter().any(|o| o.value == v),
                    other => panic!("{id}: value threshold on {other:?} is not modeled"),
                };
                assert!(known, "{id} threshold value {v} is not in the option list");
            }
        }
        if matches!(m.family, Family::RsCommonV2(_)) {
            assert!(m.init_query_ids.contains(&0x0d), "{id}: handshake queries firmware (0D)");
            if matches!(id, "MAGICIAN" | "HYACINTH") {
                assert_eq!(m.init_query_ids.len(), 29, "{id}");
                assert!(m.init_query_ids.is_sorted(), "{id}");
            } else {
                assert_eq!(m.init_query_ids.first(), Some(&0x0d), "{id}");
            }
            let uniq: BTreeSet<_> = m.init_query_ids.iter().collect();
            assert_eq!(uniq.len(), m.init_query_ids.len(), "{id} duplicate query ids");
        } else {
            assert!(m.init_query_ids.is_empty(), "{id}");
        }
        assert!(m.spp_uuid.is_some() || !m.spp_allowed, "{id}: SPP allowed without UUID");
    }
}

#[test]
fn i5_matches_the_documented_configuration() {
    let m = model("EARFREE_I5");
    assert_eq!(m.family, Family::Zt(ZtSender::Zt229));
    assert!(!m.spp_allowed);
    assert_eq!(m.battery_slots, [BatterySlot::Left, BatterySlot::Right, BatterySlot::Case]);
    assert_eq!(
        m.noise_modes,
        [NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency]
    );
    assert_eq!((m.anc_levels, m.transparency_levels), (&[1u8, 3, 5][..], &[1u8, 3, 5][..]));
    assert_eq!(m.prompt_volume_levels, [1, 2, 3, 4, 5]);
    assert_eq!(values(m.eq_presets), [0, 1, 2, 3]);
    assert_eq!(values(m.audio_modes), [0, 1]);
    assert!(m.audio_multipoint_coupled);
    let mut want = Vec::new();
    for side in [Side::Left, Side::Right] {
        for g in [Gesture::Single, Gesture::Double, Gesture::Triple, Gesture::Long] {
            want.push((side, g));
        }
    }
    assert_eq!(slots(m), want, "i5: 4 gestures on both earbuds");
    let mut acts = values(m.touch_actions);
    acts.sort_unstable();
    assert_eq!(acts, [0, 1, 2, 3, 4, 5, 6, 7]);
    for c in [
        Capability::AncCycle,
        Capability::EarDetection,
        Capability::FindDevice,
        Capability::Firmware,
    ] {
        assert!(m.has(c), "{c:?}");
    }
    assert!(!m.has(Capability::PromptLanguage) && !m.has(Capability::CustomEq));
    assert!(m.thresholds.is_empty() && m.init_query_ids.is_empty());
}

#[test]
fn i3_has_no_firmware_query_and_a_restricted_touch_set() {
    let m = model("EARFREE_I3");
    assert!(!m.has(Capability::Firmware), "docs: i3 init has no getVersion");
    assert!(m.has(Capability::HideSearch));
    assert_eq!(
        slots(m),
        [
            (Side::Left, Gesture::Single),
            (Side::Left, Gesture::Double),
            (Side::Left, Gesture::Triple),
            (Side::Right, Gesture::Single),
            (Side::Right, Gesture::Double),
            (Side::Right, Gesture::Triple),
        ]
    );
    let mut acts = values(m.touch_actions);
    acts.sort_unstable();
    assert_eq!(acts, [0, 1, 2, 3, 5, 6], "no assistant (4) or ANC cycle (7)");
    assert!(!m.has(Capability::NoiseMode) || m.anc_levels.is_empty());
}

#[test]
fn explorer_levels_and_ceramics_x_without_levels() {
    let e = model("EXPLORER");
    assert_eq!(e.anc_levels, [1, 3, 5]);
    assert_eq!(e.noise_modes, [NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency]);
    for id in ["CERAMICS_X", "CERAMICS_X_7034"] {
        let m = model(id);
        assert!(m.anc_levels.is_empty() && m.transparency_levels.is_empty(), "{id}");
        assert_eq!(values(m.audio_modes), [0, 1, 7], "{id}: AAC/SBC, LDAC, multi-device");
    }
    assert!(model("CERAMICS_X_7034").spp_allowed && !model("CERAMICS_X").spp_allowed);
    assert_eq!(model("AGATE").battery_slots, [BatterySlot::Left, BatterySlot::Right]);
}

#[test]
fn headfeel_is_single_battery_with_thresholds() {
    let m = model("HEADFREE");
    assert_eq!(m.ear_type, EarType::Head);
    assert!(m.single_battery);
    assert_eq!(m.battery_slots, [BatterySlot::Case]);
    assert!(m.has(Capability::CustomEq) && m.has(Capability::GainLevel));
    assert!(!m.has(Capability::EarDetection), "docs: receive handler only, no setting entry");
    let t: Vec<_> = m.thresholds.iter().map(|t| (t.capability, t.min_firmware)).collect();
    assert_eq!(
        t,
        [(Capability::CustomEq, 130), (Capability::GainLevel, 130), (Capability::EqPreset, 130)]
    );
    assert_eq!(
        slots(m),
        [
            (Side::Left, Gesture::Single),
            (Side::Left, Gesture::Double),
            (Side::Left, Gesture::Triple),
            (Side::Right, Gesture::Double),
            (Side::Right, Gesture::Triple),
        ]
    );
}

#[test]
fn rs_common_models() {
    let c = model("CAMBRIAN");
    assert!(c.anc_levels.is_empty());
    assert_eq!(c.transparency_levels, [1, 2, 3]);
    assert_eq!(model("CAMBRIAN_S").transparency_levels, [1, 2, 3]);
    assert!(model("CAMBRIAN").single_battery && model("SWIFT").single_battery);
    assert!(!model("OPENLINK").single_battery);
    assert_eq!(model("OPENLINK").battery_slots, [BatterySlot::Left, BatterySlot::Right]);
    let b = branch("OPENFREE", "0b0a0a0b");
    let c = branch("OPENFREE", "0b0a0a0c");
    let d = branch("OPENFREE", "0b0a0a0d");
    assert_eq!(values(b.audio_modes), [0, 1, 3, 7]);
    assert_eq!(values(c.audio_modes), [0, 2, 3, 7]);
    assert_eq!(values(d.audio_modes), [0, 1, 2, 3, 7]);
    assert_eq!(values(b.touch_actions), [1, 2, 3, 4, 5]);
    assert_eq!(values(c.touch_actions), [1, 2, 3, 4, 5]);
    assert_eq!(values(d.touch_actions), [0, 1, 2, 3, 4, 5]);
    for o in [b, c, d] {
        assert_eq!(values(o.eq_presets), [0, 1]);
        assert_eq!(o.touch_slots.len(), 6, "3 gestures on 2 sides");
        assert!(o.has(Capability::TouchEnabled));
    }
    assert!(!branch("OPENFUN", "0b0a0a0e").has(Capability::TouchEnabled));
    assert!(branch("OPENFUN", "0b0a0a10").has(Capability::TouchEnabled));
    for p in ["0b0a0a0e", "0b0a0a10"] {
        let f = branch("OPENFUN", p);
        assert!(f.has(Capability::TouchActions) && f.has(Capability::FindDevice));
    }
}

#[test]
fn bass_boost_levels_follow_the_docs() {
    let levels = |id: &str| model(id).bass_boost_levels.to_vec();
    assert_eq!(levels("BUDSFEEL_MK2"), [1, 2, 3, 4, 5]);
    assert_eq!(levels("CORAL"), [1, 2, 3]);
    assert_eq!(levels("OPENFEEL_MK2"), [1, 2, 3]);
    assert_eq!(levels("SPEAKFEEL2"), [1, 2]);
    let with: Vec<_> =
        MODELS.iter().filter(|m| m.has(Capability::BassBoost)).map(|m| m.id).collect();
    assert_eq!(with, ["OPENFEEL_MK2", "CORAL", "BUDSFEEL_MK2", "SPEAKFEEL2"]);
}

#[test]
fn time_sync_and_widget_driven_extras() {
    let with = |c: Capability| MODELS.iter().filter(|m| m.has(c)).map(|m| m.id).collect::<Vec<_>>();
    assert_eq!(with(Capability::TimeSync), ["ASTROX"]);
    assert_eq!(with(Capability::TapControl), ["ASTROX"]);
    assert_eq!(with(Capability::EarAdaptive), ["ASTROX"]);
    assert_eq!(with(Capability::IndependentMic), ["SPEAKFEEL2"]);
    assert_eq!(with(Capability::SpatialAudio), ["SPORTFREE", "ASTROX"]);
    assert_eq!(with(Capability::HideSearch), ["EARFREE_I3"]);
}

#[test]
fn touch_slots_for_key_group_models() {
    assert_eq!(model("SWIFT2").touch_slots.len(), 8);
    assert_eq!(model("CAMBRIAN").touch_slots.len(), 6);
    let agate = model("AGATE");
    assert_eq!(agate.touch_slots.len(), 6);
    assert!(agate.touch_slots.iter().all(|s| s.gesture != Gesture::Triple));
}

#[test]
fn v2_thresholds_and_levels() {
    let i7 = model("EARFEEL_I7");
    let t: Vec<_> = i7.thresholds.iter().map(|t| (t.capability, t.value, t.min_firmware)).collect();
    assert_eq!(
        t,
        [
            (Capability::EqPreset, Some(6), 152),
            (Capability::GainLevel, None, 213),
            (Capability::HearingProtection, None, 213),
            (Capability::PromptVolume, Some(0), 304),
        ]
    );
    assert_eq!(i7.prompt_volume_levels, [0, 1, 2, 3, 4, 5]);
    assert_eq!(
        i7.init_query_ids,
        [
            0x0d, 0x0c, 0x09, 0x2c, 0x2d, 0x2a, 0x45, 0x46, 0x0e, 0x32, 0x2b, 0x01, 0x07, 0x2f,
            0x08, 0x2e, 0x36
        ]
    );
    for id in ["CERAMICS_U", "CERAMICS_U_HSC_2710"] {
        assert_eq!(model(id).anc_levels, [1, 3, 5], "{id}");
        assert_eq!(model(id).transparency_levels, [1, 5], "{id}: two transparency levels");
    }
    assert!(model("CERAMICS_U_HSC_2710").thresholds.is_empty());
    assert!(model("CERAMICS_MK2_5736").thresholds.is_empty());
    assert!(model("CERAMICS_MK2_5736").has(Capability::CustomEq));
    assert_eq!(model("CERAMICS_MK2").thresholds.len(), 3);
    assert_eq!(model("FIRST_ANGEL").thresholds[0].min_firmware, 510);
    assert_eq!(model("ASTROX").thresholds.len(), 2);
    assert_eq!(model("CERAMICS_MK2_5736").battery_slots, [BatterySlot::Left, BatterySlot::Right]);
}

#[test]
fn v2_models_without_prompt_off_offer_one_to_five() {
    for id in ["JASMINE", "SWIFT2", "BUDSFEEL_MK2", "HYACINTH", "MOKA", "MAGICIAN"] {
        assert_eq!(model(id).prompt_volume_levels, [1, 2, 3, 4, 5], "{id}");
    }
    for id in ["OPENFEEL_MK2", "SPORTFEEL_8912F", "BUDSFEEL_AE_NEO", "EARFEEL_IE2"] {
        assert_eq!(model(id).prompt_volume_levels, [0, 1, 2, 3, 4, 5], "{id}");
    }
}

#[test]
fn v2_special_models() {
    let coral = model("CORAL");
    assert_eq!(coral.noise_modes, [NoiseMode::Anc, NoiseMode::Normal]);
    assert!(coral.anc_levels.is_empty());
    let i7 = model("EARFEEL_I7");
    assert!(
        i7.noise_modes.contains(&NoiseMode::AutoAnc)
            && i7.noise_modes.contains(&NoiseMode::DynamicAnc)
    );
    assert!(model("FURINA").noise_modes.contains(&NoiseMode::DeepAnc));
    let s = model("SPEAKFEEL2");
    assert!(s.has(Capability::TouchActions) && !s.has(Capability::TouchEnabled));
    assert!(model("EARFEEL_IE2").has(Capability::TouchEnabled));
    assert_eq!(values(model("CERAMICS_MK2").audio_modes), [0, 1]);
    assert!(model("CERAMICS_MK2_5736").audio_modes.is_empty());
    assert_eq!(values(model("FIRST_ANGEL").eq_presets), [160, 1, 0, 4]);
    let mag = model("MAGICIAN");
    assert_eq!(mag.ear_type, EarType::Head);
    assert!(mag.single_battery && !mag.has(Capability::TouchActions));
    assert_eq!(values(mag.audio_modes), [0, 1, 4, 5]);
    assert_eq!(mag.init_query_ids.len(), 29);
    assert_eq!(mag.prefixes, ["0b0e0a0d"]);
}

#[test]
fn init_extras_and_find_targets_follow_roselink() {
    let extra = |id| model(id).init_extra;
    assert!(matches!(extra("BUDSFREE"), InitExtra::Frame([0xFF, 0x05, ..])));
    assert_eq!(extra("CAMBRIAN"), InitExtra::Resend { ms: 500 });
    assert_eq!(extra("CAMBRIAN_S"), InitExtra::Resend { ms: 500 });
    assert_eq!(extra("RS1"), InitExtra::Resend { ms: 500 });
    assert_eq!(extra("OPENLINK"), InitExtra::Query(&[0x45]));
    assert!(by_id("OPENFREE").iter().all(|b| b.init_extra == InitExtra::Query(&[0x2B])));
    let targets = |id| model(id).find_targets;
    assert_eq!(
        targets("EARFREE_I5"),
        [FindTarget::Left, FindTarget::Right, FindTarget::Both, FindTarget::Stop]
    );
    assert_eq!(targets("CAMBRIAN"), [FindTarget::Both, FindTarget::Stop]);
    assert_eq!(targets("CAMBRIAN_S"), [FindTarget::Both, FindTarget::Stop]);
    assert_eq!(targets("SWIFT"), [FindTarget::Left, FindTarget::Stop]);
    assert_eq!(targets("HEADFREE"), [FindTarget::Left, FindTarget::Stop]);
    assert_eq!(model("SPEAKFREE").family, Family::RsCommonV2(RsCommonV2Handler::SpeakFeel));
}

#[test]
fn model_catalog_matches_the_table() {
    let table: toml::Table = include_str!("../../../../fixtures/models.toml")
        .parse()
        .expect("fixtures/models.toml parses");
    let known: BTreeSet<_> = MODELS.iter().map(|m| m.id).collect();
    let listed: BTreeSet<_> = table.keys().map(String::as_str).collect();
    assert_eq!(listed, known, "fixtures/models.toml sections differ from MODELS");
    for m in MODELS {
        let expected: BTreeSet<String> =
            by_id(m.id).iter().flat_map(|b| b.capabilities.iter().map(cap_name)).collect();
        let actual: BTreeSet<String> = table[m.id]["capabilities"]
            .as_array()
            .unwrap_or_else(|| panic!("[{}] lacks capabilities", m.id))
            .iter()
            .map(|c| c.as_str().expect("capability name").to_owned())
            .collect();
        assert_eq!(actual, expected, "[{}] capabilities differ from MODELS", m.id);
    }
}
