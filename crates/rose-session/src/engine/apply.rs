//! Pure rules of the session: folding reports into [`Values`], mapping commands
//! to capabilities, and comparing a report with a requested value.

use std::collections::BTreeMap;
use std::time::Instant;

use rose_proto::{Capability, Command, Event, Family, ModelSpec, TouchSlot};

use crate::state::{Battery, Firmware, Reported, TouchSlotKey, Values};

fn rep<T>(value: T, at: Instant) -> Option<Reported<T>> {
    Some(Reported { value, at })
}

fn merge_slots(
    cell: &mut Option<Reported<BTreeMap<TouchSlotKey, u8>>>,
    items: &[(TouchSlot, u8)],
    at: Instant,
) {
    let mut map = cell.take().map(|r| r.value).unwrap_or_default();
    for &(slot, action) in items {
        map.insert(slot.into(), action);
    }
    *cell = rep(map, at);
}

/// `display` as RoseLink's integer: only when it is non-empty and all digits.
fn firmware_number(display: &str) -> Option<u32> {
    if display.is_empty() || !display.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    display.parse().ok()
}

/// Folds one report into `values`. Returns whether anything changed;
/// `Unknown` / `Malformed` never change values.
pub(crate) fn apply_event(
    model: &ModelSpec,
    values: &mut Values,
    event: &Event,
    at: Instant,
) -> bool {
    match event {
        Event::Battery { left, right, case } => {
            let cell = |c: Option<_>| c.map(|value| Reported { value, at });
            let mut next = Battery { left: cell(*left), right: cell(*right), case: cell(*case) };
            // RoseLink V2 shows its cached case reading when the current frame
            // has no valid case byte (rs-common-v2.md 电池与仓缓存). Other
            // families replace the whole snapshot. The kept cell keeps its own
            // `at`, so consumers can tell it is older than the snapshot.
            if model.family == Family::RsCommonV2
                && !model.single_battery
                && next.case.is_some_and(|c| c.value.percent.is_none())
                && let Some(old) = values.battery.as_ref().and_then(|b| b.value.case)
                && old.value.percent.is_some()
            {
                next.case = Some(old);
            }
            values.battery = rep(next, at);
        }
        Event::Firmware { raw, display } => {
            values.firmware = rep(
                Firmware {
                    raw: raw.clone(),
                    display: display.clone(),
                    number: firmware_number(display),
                },
                at,
            );
        }
        Event::NoiseMode(v) => values.noise_mode = rep(*v, at),
        Event::AncLevel(v) => values.anc_level = rep(*v, at),
        Event::TransparencyLevel(v) => values.transparency_level = rep(*v, at),
        Event::AncCycle(v) => values.anc_cycle = rep(v.clone(), at),
        Event::EqPreset(v) => values.eq_preset = rep(*v, at),
        Event::CustomEq(v) => values.custom_eq = rep(v.clone(), at),
        Event::BassBoost(v) => values.bass_boost = rep(*v, at),
        Event::GameMode(v) => values.game_mode = rep(*v, at),
        Event::Multipoint(v) => values.multipoint = rep(*v, at),
        Event::AudioMode(v) => values.audio_mode = rep(*v, at),
        Event::TouchEnabled(v) => values.touch_enabled = rep(*v, at),
        Event::TouchActions(items) => merge_slots(&mut values.touch_actions, items, at),
        Event::EarDetection(v) => values.ear_detection = rep(*v, at),
        Event::PromptVolume(v) => values.prompt_volume = rep(*v, at),
        Event::PromptLanguage(v) => values.prompt_language = rep(*v, at),
        Event::FindStatus { left, right } => {
            if let Some(v) = left {
                values.find_left = rep(*v, at);
            }
            if let Some(v) = right {
                values.find_right = rep(*v, at);
            }
            return left.is_some() || right.is_some();
        }
        Event::GainLevel(v) => values.gain_level = rep(*v, at),
        Event::HearingProtection(v) => values.hearing_protection = rep(*v, at),
        Event::HideSearch(v) => values.hide_search = rep(*v, at),
        Event::SpatialAudio(v) => values.spatial_audio = rep(*v, at),
        Event::SpatialMode(v) => values.spatial_mode = rep(*v, at),
        Event::SpatialContent(v) => values.spatial_content = rep(*v, at),
        Event::EarAdaptive(v) => values.ear_adaptive = rep(*v, at),
        Event::TapEnabled(v) => values.tap_enabled = rep(*v, at),
        Event::TapActions(items) => merge_slots(&mut values.tap_actions, items, at),
        Event::IndependentMicActive(v) => values.independent_mic_active = rep(*v, at),
        Event::IndependentMicMode(v) => values.independent_mic_mode = rep(*v, at),
        Event::Acknowledged { .. } | Event::Unknown { .. } | Event::Malformed { .. } => {
            return false;
        }
    }
    true
}

/// Whether `values` holds a report for `capability`. Capabilities with several
/// values are judged by their primary one (spatial audio by the switch, tap
/// control by its enable flag, independent mic by its active flag).
pub(crate) fn has_value(values: &Values, capability: Capability) -> bool {
    match capability {
        Capability::Battery => values.battery.is_some(),
        Capability::Firmware => values.firmware.is_some(),
        Capability::NoiseMode => values.noise_mode.is_some(),
        Capability::AncLevel => values.anc_level.is_some(),
        Capability::TransparencyLevel => values.transparency_level.is_some(),
        Capability::AncCycle => values.anc_cycle.is_some(),
        Capability::EqPreset => values.eq_preset.is_some(),
        Capability::CustomEq => values.custom_eq.is_some(),
        Capability::BassBoost => values.bass_boost.is_some(),
        Capability::GameMode => values.game_mode.is_some(),
        Capability::Multipoint => values.multipoint.is_some(),
        Capability::AudioMode => values.audio_mode.is_some(),
        Capability::TouchEnabled => values.touch_enabled.is_some(),
        Capability::TouchActions => values.touch_actions.is_some(),
        Capability::EarDetection => values.ear_detection.is_some(),
        Capability::PromptVolume => values.prompt_volume.is_some(),
        Capability::PromptLanguage => values.prompt_language.is_some(),
        Capability::FindDevice => values.find_left.is_some() || values.find_right.is_some(),
        Capability::GainLevel => values.gain_level.is_some(),
        Capability::HearingProtection => values.hearing_protection.is_some(),
        Capability::HideSearch => values.hide_search.is_some(),
        Capability::SpatialAudio => values.spatial_audio.is_some(),
        Capability::EarAdaptive => values.ear_adaptive.is_some(),
        Capability::TapControl => values.tap_enabled.is_some(),
        Capability::IndependentMic => values.independent_mic_active.is_some(),
        Capability::TimeSync => false,
    }
}

/// The capability a command changes.
pub(crate) fn capability_of(command: &Command) -> Capability {
    match command {
        Command::SetNoiseMode(_) => Capability::NoiseMode,
        Command::SetAncLevel(_) => Capability::AncLevel,
        Command::SetTransparencyLevel(_) => Capability::TransparencyLevel,
        Command::SetAncCycle(_) => Capability::AncCycle,
        Command::SetEqPreset(_) => Capability::EqPreset,
        Command::SetCustomEq(_) => Capability::CustomEq,
        Command::SetBassBoost(_) => Capability::BassBoost,
        Command::SetGameMode(_) => Capability::GameMode,
        Command::SetMultipoint(_) => Capability::Multipoint,
        Command::SetAudioMode(_) => Capability::AudioMode,
        Command::SetTouchEnabled(_) => Capability::TouchEnabled,
        Command::SetTouchAction { .. } => Capability::TouchActions,
        Command::SetEarDetection(_) => Capability::EarDetection,
        Command::SetPromptVolume(_) => Capability::PromptVolume,
        Command::SetPromptLanguage(_) => Capability::PromptLanguage,
        Command::FindDevice(_) => Capability::FindDevice,
        Command::SetGainLevel(_) => Capability::GainLevel,
        Command::SetHearingProtection(_) => Capability::HearingProtection,
        Command::SetHideSearch(_) => Capability::HideSearch,
        Command::SetSpatialAudio(_)
        | Command::SetSpatialMode(_)
        | Command::SetSpatialContent(_) => Capability::SpatialAudio,
        Command::SetEarAdaptive(_) => Capability::EarAdaptive,
        Command::SetTapEnabled(_) | Command::SetTapAction { .. } => Capability::TapControl,
        Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
            Capability::IndependentMic
        }
        Command::SyncTime(_) => Capability::TimeSync,
    }
}

/// The numeric option value a value-level firmware threshold compares with.
pub(crate) fn threshold_value(command: &Command) -> Option<u8> {
    match command {
        Command::SetAncLevel(v)
        | Command::SetTransparencyLevel(v)
        | Command::SetEqPreset(v)
        | Command::SetBassBoost(v)
        | Command::SetAudioMode(v)
        | Command::SetPromptVolume(v)
        | Command::SetGainLevel(v)
        | Command::SetHearingProtection(v) => Some(*v),
        _ => None,
    }
}

/// Whether the device ever reports what this command sets. Find and time sync
/// have no read-back: they resolve `Unconfirmed` once written.
pub(crate) fn has_readback(command: &Command) -> bool {
    !matches!(command, Command::FindDevice(_) | Command::SyncTime(_))
}

fn same_set<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.iter().all(|x| b.contains(x)) && b.iter().all(|x| a.contains(x))
}

/// Compares a report with the value `command` asked for. `None` = the event
/// is not a report of the field the command targets (coupled fields share a
/// wire record, so only the targeted field is compared).
pub(crate) fn compare(command: &Command, event: &Event) -> Option<bool> {
    use Command as C;
    use Event as E;
    Some(match (command, event) {
        (C::SetNoiseMode(a), E::NoiseMode(b)) => a == b,
        (C::SetAncLevel(a), E::AncLevel(b)) => a == b,
        (C::SetTransparencyLevel(a), E::TransparencyLevel(b)) => a == b,
        (C::SetAncCycle(a), E::AncCycle(b)) => same_set(a, b),
        (C::SetEqPreset(a), E::EqPreset(b)) => a == b,
        (C::SetCustomEq(a), E::CustomEq(b)) => a == b,
        (C::SetBassBoost(a), E::BassBoost(b)) => a == b,
        (C::SetGameMode(a), E::GameMode(b)) => a == b,
        (C::SetMultipoint(a), E::Multipoint(b)) => a == b,
        (C::SetAudioMode(a), E::AudioMode(b)) => a == b,
        (C::SetTouchEnabled(a), E::TouchEnabled(b)) => a == b,
        (C::SetTouchAction { slot, action }, E::TouchActions(items)) => {
            return items.iter().find(|(s, _)| s == slot).map(|(_, a)| a == action);
        }
        (C::SetEarDetection(a), E::EarDetection(b)) => a == b,
        (C::SetPromptVolume(a), E::PromptVolume(b)) => a == b,
        (C::SetPromptLanguage(a), E::PromptLanguage(b)) => a == b,
        (C::SetGainLevel(a), E::GainLevel(b)) => a == b,
        (C::SetHearingProtection(a), E::HearingProtection(b)) => a == b,
        (C::SetHideSearch(a), E::HideSearch(b)) => a == b,
        (C::SetSpatialAudio(a), E::SpatialAudio(b)) => a == b,
        (C::SetSpatialMode(a), E::SpatialMode(b)) => a == b,
        (C::SetSpatialContent(a), E::SpatialContent(b)) => a == b,
        (C::SetEarAdaptive(a), E::EarAdaptive(b)) => a == b,
        (C::SetTapEnabled(a), E::TapEnabled(b)) => a == b,
        (C::SetTapAction { slot, action }, E::TapActions(items)) => {
            return items.iter().find(|(s, _)| s == slot).map(|(_, a)| a == action);
        }
        (C::SetIndependentMicActive(a), E::IndependentMicActive(b)) => a == b,
        (C::SetIndependentMicMode(a), E::IndependentMicMode(b)) => a == b,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use rose_proto::{BatteryCell, Gesture, NoiseMode, Side};

    use super::*;

    /// A spec built by hand: these rules only read `family` and `single_battery`.
    static BASE: ModelSpec = ModelSpec {
        id: "TEST",
        branch: None,
        display_name: "t",
        internal_name: "t",
        family: Family::Zt,
        ear_type: rose_proto::EarType::Tws,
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
        bass_boost_levels: &[],
        eq_presets: &[],
        audio_modes: &[],
        touch_slots: &[],
        touch_actions: &[],
        thresholds: &[],
        init_query_ids: &[],
        seen_in: &[],
        audio_multipoint_coupled: false,
    };

    fn model(family: Family) -> ModelSpec {
        ModelSpec { family, ..BASE }
    }

    fn cell(raw: u8, percent: Option<u8>) -> BatteryCell {
        BatteryCell { raw, percent, charging: None, in_case: None }
    }

    fn slot(side: Side, gesture: Gesture) -> TouchSlot {
        TouchSlot { side, gesture }
    }

    #[test]
    fn touch_actions_merge_per_slot() {
        let m = model(Family::Zt);
        let mut v = Values::default();
        let at = Instant::now();
        let l1 = slot(Side::Left, Gesture::Single);
        let r1 = slot(Side::Right, Gesture::Single);
        apply_event(&m, &mut v, &Event::TouchActions(vec![(l1, 1), (r1, 2)]), at);
        apply_event(&m, &mut v, &Event::TouchActions(vec![(r1, 5)]), at);
        let map = &v.touch_actions.unwrap().value;
        assert_eq!(map[&l1.into()], 1);
        assert_eq!(map[&r1.into()], 5);
    }

    #[test]
    fn find_status_updates_only_present_sides() {
        let m = model(Family::Zt);
        let mut v = Values::default();
        let at = Instant::now();
        apply_event(&m, &mut v, &Event::FindStatus { left: Some(true), right: Some(true) }, at);
        apply_event(&m, &mut v, &Event::FindStatus { left: Some(false), right: None }, at);
        assert!(!v.find_left.unwrap().value);
        assert!(v.find_right.unwrap().value);
        assert!(!apply_event(
            &m,
            &mut Values::default(),
            &Event::FindStatus { left: None, right: None },
            at
        ));
    }

    #[test]
    fn firmware_number_only_for_all_digit_display() {
        let m = model(Family::Zt);
        let at = Instant::now();
        for (display, number) in
            [("125", Some(125)), ("304", Some(304)), ("1.2.5", None), ("", None)]
        {
            let mut v = Values::default();
            apply_event(&m, &mut v, &Event::Firmware { raw: vec![], display: display.into() }, at);
            assert_eq!(v.firmware.unwrap().value.number, number, "{display}");
        }
    }

    #[test]
    fn v2_keeps_cached_case_cell_others_replace() {
        let (t1, t2) = (Instant::now(), Instant::now() + std::time::Duration::from_secs(5));
        let fresh = Event::Battery {
            left: Some(cell(0x50, Some(80))),
            right: Some(cell(0x50, Some(80))),
            case: Some(cell(0x40, Some(64))),
        };
        let stale = Event::Battery {
            left: Some(cell(0x50, Some(79))),
            right: Some(cell(0x50, Some(79))),
            case: Some(cell(0x40, None)),
        };
        let m = model(Family::RsCommonV2);
        let mut v = Values::default();
        apply_event(&m, &mut v, &fresh, t1);
        apply_event(&m, &mut v, &stale, t2);
        let b = v.battery.unwrap();
        assert_eq!(b.at, t2);
        let left = b.value.left.unwrap();
        assert_eq!((left.value.percent, left.at), (Some(79), t2));
        let case = b.value.case.unwrap();
        assert_eq!((case.value.percent, case.at), (Some(64), t1));

        let m = model(Family::Zt);
        let mut v = Values::default();
        apply_event(&m, &mut v, &fresh, t1);
        apply_event(&m, &mut v, &stale, t2);
        let case = v.battery.unwrap().value.case.unwrap();
        assert_eq!((case.value.percent, case.at), (None, t2));
    }

    #[test]
    fn compare_uses_the_commands_semantics() {
        let anc = Command::SetNoiseMode(NoiseMode::Anc);
        assert_eq!(compare(&anc, &Event::NoiseMode(NoiseMode::Anc)), Some(true));
        assert_eq!(compare(&anc, &Event::NoiseMode(NoiseMode::Wind)), Some(false));
        assert_eq!(compare(&anc, &Event::GameMode(true)), None);

        let cycle = Command::SetAncCycle(vec![NoiseMode::Anc, NoiseMode::Normal]);
        assert_eq!(
            compare(&cycle, &Event::AncCycle(vec![NoiseMode::Normal, NoiseMode::Anc])),
            Some(true)
        );
        assert_eq!(compare(&cycle, &Event::AncCycle(vec![NoiseMode::Anc])), Some(false));

        let l1 = slot(Side::Left, Gesture::Single);
        let r1 = slot(Side::Right, Gesture::Single);
        let touch = Command::SetTouchAction { slot: l1, action: 3 };
        assert_eq!(compare(&touch, &Event::TouchActions(vec![(l1, 3)])), Some(true));
        assert_eq!(compare(&touch, &Event::TouchActions(vec![(l1, 4)])), Some(false));
        assert_eq!(compare(&touch, &Event::TouchActions(vec![(r1, 3)])), None);
    }
}
