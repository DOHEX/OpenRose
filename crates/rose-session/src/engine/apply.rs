//! Pure rules of the session beyond the Setting table: folding battery,
//! firmware and find reports into [`Values`], and whether a capability has
//! been reported.

use std::time::Instant;

use rose_proto::{Capability, Event, Family, ModelSpec};

use crate::setting::{Setting, fold};
use crate::state::{Battery, Firmware, Reported, Values};

fn rep<T>(value: T, at: Instant) -> Option<Reported<T>> {
    Some(Reported { value, at })
}

/// `display` as RoseLink's integer: only when it is non-empty and all digits.
fn firmware_number(display: &str) -> Option<u32> {
    if display.is_empty() || !display.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    display.parse().ok()
}

/// Folds one report into `values`. Returns whether anything changed;
/// `Acknowledged` / `Unknown` / `Malformed` never change values.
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
            if model.family == Family::RsCommonV2
                && !model.single_battery
                && next.case.is_some_and(|c| c.value.percent.is_none())
                && let Some(old) = values.battery.as_ref().and_then(|b| b.value.case)
                && old.value.percent.is_some()
            {
                next.case = Some(old);
            }
            values.battery = rep(next, at);
            true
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
            true
        }
        Event::FindStatus { left, right } => {
            if let Some(v) = left {
                values.find_left = rep(*v, at);
            }
            if let Some(v) = right {
                values.find_right = rep(*v, at);
            }
            left.is_some() || right.is_some()
        }
        setting => fold(values, setting, at),
    }
}

/// Whether `values` holds a report for `capability`. A capability with several
/// Settings is judged by its primary one (spatial audio by the switch, tap
/// control by its enable flag, independent mic by its active flag).
pub(crate) fn has_value(values: &Values, capability: Capability) -> bool {
    match capability {
        Capability::Battery => values.battery.is_some(),
        Capability::Firmware => values.firmware.is_some(),
        Capability::FindDevice => values.find_left.is_some() || values.find_right.is_some(),
        Capability::TimeSync => false,
        capability => Setting::primary_of(capability).is_some_and(|s| s.reported_in(values)),
    }
}

#[cfg(test)]
mod tests {
    use rose_proto::{BatteryCell, Gesture, Side, TouchSlot};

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
}
