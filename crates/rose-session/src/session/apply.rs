//! Pure rules of the session beyond the Setting table: folding battery,
//! firmware and find reports into [`Values`], and whether a capability has
//! been reported.

use std::time::Instant;

use rose_proto::{BatteryCell, Capability, Event, ModelSpec};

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
/// `saved_case` is the case cell an earlier session saved, kept when this
/// session has no known case level of its own yet.
pub(crate) fn apply_event(
    model: &ModelSpec,
    values: &mut Values,
    saved_case: Option<Reported<BatteryCell>>,
    event: &Event,
    at: Instant,
) -> bool {
    match event {
        Event::Battery { left, right, case } => {
            let cell = |c: Option<_>| c.map(|value| Reported { value, at });
            let known = |c: &Reported<BatteryCell>| c.value.percent.is_some();
            let mut next = Battery { left: cell(*left), right: cell(*right), case: cell(*case) };
            if model.keeps_case_battery()
                && !next.case.as_ref().is_some_and(known)
                && let Some(old) = values
                    .battery
                    .as_ref()
                    .and_then(|b| b.value.case)
                    .filter(known)
                    .or(saved_case.filter(known))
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
    use rose_proto::models::{CERAMICS_X, EARFEEL_I7, EARFREE_I5, OPENFREE_0B0A0A0D, SWIFT};
    use rose_proto::{BatteryCell, Gesture, Side, TouchSlot};
    use std::time::Duration;

    use super::*;

    fn cell(raw: u8, percent: Option<u8>) -> BatteryCell {
        BatteryCell { raw, percent, charging: None, in_case: None }
    }

    fn slot(side: Side, gesture: Gesture) -> TouchSlot {
        TouchSlot { side, gesture }
    }

    #[test]
    fn touch_actions_merge_per_slot() {
        let m = EARFREE_I5;
        let mut v = Values::default();
        let at = Instant::now();
        let l1 = slot(Side::Left, Gesture::Single);
        let r1 = slot(Side::Right, Gesture::Single);
        apply_event(&m, &mut v, None, &Event::TouchActions(vec![(l1, 1), (r1, 2)]), at);
        apply_event(&m, &mut v, None, &Event::TouchActions(vec![(r1, 5)]), at);
        let map = &v.touch_actions.unwrap().value;
        assert_eq!(map[&l1.into()], 1);
        assert_eq!(map[&r1.into()], 5);
    }

    #[test]
    fn find_status_updates_only_present_sides() {
        let m = EARFREE_I5;
        let mut v = Values::default();
        let at = Instant::now();
        let both = Event::FindStatus { left: Some(true), right: Some(true) };
        apply_event(&m, &mut v, None, &both, at);
        apply_event(&m, &mut v, None, &Event::FindStatus { left: Some(false), right: None }, at);
        assert!(!v.find_left.unwrap().value);
        assert!(v.find_right.unwrap().value);
        let neither = Event::FindStatus { left: None, right: None };
        assert!(!apply_event(&m, &mut Values::default(), None, &neither, at));
    }

    #[test]
    fn firmware_number_only_for_all_digit_display() {
        let m = EARFREE_I5;
        let at = Instant::now();
        for (display, number) in
            [("125", Some(125)), ("304", Some(304)), ("1.2.5", None), ("", None)]
        {
            let mut v = Values::default();
            let firmware = Event::Firmware { raw: vec![], display: display.into() };
            apply_event(&m, &mut v, None, &firmware, at);
            assert_eq!(v.firmware.unwrap().value.number, number, "{display}");
        }
    }

    #[test]
    fn case_cell_kept_where_roselink_keeps_it_others_replace() {
        let (t0, t1, t2) = {
            let t0 = Instant::now();
            (t0, t0 + Duration::from_secs(5), t0 + Duration::from_secs(10))
        };
        let battery = |percent, case: Option<BatteryCell>| Event::Battery {
            left: Some(cell(0x50, Some(percent))),
            right: Some(cell(0x50, Some(percent))),
            case,
        };
        let fresh = battery(80, Some(cell(0x40, Some(64))));
        let stale = battery(79, Some(cell(0x40, None)));
        let missing = battery(79, None);
        for (m, next) in [
            (EARFEEL_I7, &stale),
            (EARFREE_I5, &missing),
            (OPENFREE_0B0A0A0D, &missing),
            (SWIFT, &stale),
        ] {
            let mut v = Values::default();
            apply_event(&m, &mut v, None, &fresh, t1);
            apply_event(&m, &mut v, None, next, t2);
            let b = v.battery.unwrap();
            assert_eq!(b.at, t2, "{}", m.id);
            let left = b.value.left.unwrap();
            assert_eq!((left.value.percent, left.at), (Some(79), t2), "{}", m.id);
            let case = b.value.case.unwrap();
            assert_eq!((case.value.percent, case.at), (Some(64), t1), "{}", m.id);
        }

        let mut v = Values::default();
        apply_event(&CERAMICS_X, &mut v, None, &fresh, t1);
        apply_event(&CERAMICS_X, &mut v, None, &stale, t2);
        let case = v.battery.unwrap().value.case.unwrap();
        assert_eq!((case.value.percent, case.at), (None, t2));

        let saved = Some(Reported { value: cell(0x30, Some(48)), at: t0 });
        let mut v = Values::default();
        apply_event(&EARFREE_I5, &mut v, saved, &missing, t2);
        let case = v.battery.unwrap().value.case.unwrap();
        assert_eq!((case.value.percent, case.at), (Some(48), t0));
        let mut v = Values::default();
        apply_event(&EARFREE_I5, &mut v, saved, &fresh, t1);
        apply_event(&EARFREE_I5, &mut v, saved, &missing, t2);
        let case = v.battery.unwrap().value.case.unwrap();
        assert_eq!((case.value.percent, case.at), (Some(64), t1));
        let mut v = Values::default();
        apply_event(&CERAMICS_X, &mut v, saved, &missing, t2);
        assert_eq!(v.battery.unwrap().value.case, None);
    }
}
