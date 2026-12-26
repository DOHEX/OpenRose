//! The table of [`Setting`]s: for each value the user can write and the
//! device reports back, its field in [`Values`], the command that writes it,
//! the event that reports it, the capability it belongs to and the
//! `ModelSpec` list its value must come from. The session's rules for
//! admitting writes, folding reports, confirming writes and gating firmware
//! come from this one table, so a Setting is added by adding its row.
//!
//! A row's section says how its reports fold and compare: `values` replace
//! the field and compare with `==`, `sets` replace it and compare as sets,
//! `slots` merge per touch slot and compare the commanded slot only. `in
//! list` names the `ModelSpec` list the written value must be in (every
//! element of a set; the action of a slot, and with `at list` the slot too).
//! Marks: `primary` is the Setting that tells whether its
//! capability has been reported; `gated` Settings compare their value with
//! value-level firmware thresholds.

use std::collections::BTreeMap;
use std::time::Instant;

use rose_proto::{
    Capability, Command, Event, ModelSpec, NoiseMode, OptionValue, PromptLanguage, SpatialContent,
    SpatialMode, TouchSlot,
};

use crate::CommandError;
use crate::state::{Battery, Firmware, Reported, TouchSlotKey};

/// Whether a `ModelSpec` list holds a written value: the value itself, or an
/// option with that app value.
trait Offers<T> {
    fn offers(&self, value: &T) -> bool;
}

impl<T: PartialEq> Offers<T> for [T] {
    fn offers(&self, value: &T) -> bool {
        self.contains(value)
    }
}

impl Offers<u8> for [OptionValue] {
    fn offers(&self, value: &u8) -> bool {
        self.iter().any(|o| o.value == *value)
    }
}

/// Whether `model`'s list (if the row names one) holds `value`.
macro_rules! offered {
    ($model:ident, $value:expr, []) => {{
        let _ = $value;
        true
    }};
    ($model:ident, $value:expr, [$list:ident]) => {
        $model.$list.offers($value)
    };
}

fn same_set<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.iter().all(|x| b.contains(x)) && b.iter().all(|x| a.contains(x))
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
    *cell = Some(Reported { value: map, at });
}

/// Whether a row's marks include `primary`.
macro_rules! primary {
    ([]) => {
        false
    };
    ([primary $($rest:ident)*]) => {
        true
    };
    ([gated $($rest:ident)*]) => {
        primary!([$($rest)*])
    };
}

/// The value a `gated` row's command compares with firmware thresholds.
macro_rules! gate {
    ($value:ident []) => {{
        let _ = $value;
        None
    }};
    ($value:ident [gated $($rest:ident)*]) => {
        Some(*$value)
    };
    ($value:ident [primary $($rest:ident)*]) => {
        gate!($value [$($rest)*])
    };
}

/// What a command writes: one Setting, or one touch/tap slot of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Setting(Setting),
    Slot(Setting, TouchSlot),
}

/// Whether `model` takes `command`: it offers the command's capability, and
/// the written value comes from the model's list where the table names one.
/// The session checks this before encoding; tests that drive a codec
/// directly use it to pick the commands a model takes.
pub fn admit(model: &ModelSpec, command: &Command) -> Result<(), CommandError> {
    let capability = capability_of(command);
    if !model.has(capability) {
        return Err(CommandError::NotOffered(capability));
    }
    if offered_value(model, command) { Ok(()) } else { Err(CommandError::NotAnOption(capability)) }
}

macro_rules! settings {
    (
        $(#[$values_meta:meta])*
        pub struct Values {
            $( $read:ident: $read_ty:ty, )*
        }
        commands without a setting {
            $( $other_command:ident => $other_capability:ident $(in $other_list:ident)?, )*
        }
        events without a setting {
            $( $other_event:pat, )*
        }
        values {
            $(
                $(#[$value_meta:meta])*
                $value:ident: $value_ty:ty = $value_command:ident / $value_event:ident,
                $value_capability:ident [$($value_mark:ident)*] $(in $value_list:ident)?
                ($value_same:expr, $value_other:expr);
            )*
        }
        sets {
            $(
                $(#[$set_meta:meta])*
                $set:ident: $set_ty:ty = $set_command:ident / $set_event:ident,
                $set_capability:ident [$($set_mark:ident)*] $(in $set_list:ident)?
                ($set_same:expr, $set_other:expr);
            )*
        }
        slots {
            $(
                $(#[$slots_meta:meta])*
                $slots:ident = $slots_command:ident / $slots_event:ident,
                $slots_capability:ident [$($slots_mark:ident)*]
                in $slots_action_list:ident $(at $slots_slot_list:ident)?;
            )*
        }
    ) => {
        $(#[$values_meta])*
        #[derive(Debug, Clone, Default, PartialEq)]
        pub struct Values {
            $( pub $read: Option<Reported<$read_ty>>, )*
            $( $(#[$value_meta])* pub $value: Option<Reported<$value_ty>>, )*
            $( $(#[$set_meta])* pub $set: Option<Reported<$set_ty>>, )*
            $( $(#[$slots_meta])* pub $slots: Option<Reported<BTreeMap<TouchSlotKey, u8>>>, )*
        }

        /// One value the user can write and the device reports back, named
        /// after the event that reports it.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Setting {
            $( $value_event, )*
            $( $set_event, )*
            $( $slots_event, )*
        }

        impl Setting {
            pub(crate) const ALL: &[Self] = &[
                $( Self::$value_event, )*
                $( Self::$set_event, )*
                $( Self::$slots_event, )*
            ];

            pub(crate) fn capability(self) -> Capability {
                match self {
                    $( Self::$value_event => Capability::$value_capability, )*
                    $( Self::$set_event => Capability::$set_capability, )*
                    $( Self::$slots_event => Capability::$slots_capability, )*
                }
            }

            /// Whether this Setting tells if its capability has been reported.
            pub(crate) fn primary(self) -> bool {
                match self {
                    $( Self::$value_event => primary!([$($value_mark)*]), )*
                    $( Self::$set_event => primary!([$($set_mark)*]), )*
                    $( Self::$slots_event => primary!([$($slots_mark)*]), )*
                }
            }

            pub(crate) fn reported_in(self, values: &Values) -> bool {
                match self {
                    $( Self::$value_event => values.$value.is_some(), )*
                    $( Self::$set_event => values.$set.is_some(), )*
                    $( Self::$slots_event => values.$slots.is_some(), )*
                }
            }
        }

        /// The capability a command changes: the unit of pending state, write
        /// outcomes and problem reports.
        pub fn capability_of(command: &Command) -> Capability {
            match command {
                $( Command::$value_command(_) => Capability::$value_capability, )*
                $( Command::$set_command(_) => Capability::$set_capability, )*
                $( Command::$slots_command { .. } => Capability::$slots_capability, )*
                $( Command::$other_command(_) => Capability::$other_capability, )*
            }
        }

        /// Whether the device ever reports what this command sets: a Setting's
        /// command does; the others resolve `Written` once written.
        pub(crate) fn has_readback(command: &Command) -> bool {
            !matches!(command, $( Command::$other_command(_) )|*)
        }

        /// The Setting (or touch/tap slot) `command` targets, or `None` for
        /// commands without a Setting.
        pub(crate) fn target_of(command: &Command) -> Option<Target> {
            match command {
                $( Command::$value_command(_) => Some(Target::Setting(Setting::$value_event)), )*
                $( Command::$set_command(_) => Some(Target::Setting(Setting::$set_event)), )*
                $( Command::$slots_command { slot, .. } => Some(Target::Slot(Setting::$slots_event, *slot)), )*
                $( Command::$other_command(_) => None, )*
            }
        }

        /// Whether the written value comes from the model's list, for rows
        /// that name one.
        fn offered_value(model: &ModelSpec, command: &Command) -> bool {
            match command {
                $( Command::$value_command(value) => offered!(model, value, [$($value_list)?]), )*
                $(
                    Command::$set_command(values) => {
                        values.iter().all(|value| offered!(model, value, [$($set_list)?]))
                    }
                )*
                $(
                    Command::$slots_command { slot, action } => {
                        offered!(model, action, [$slots_action_list])
                            && offered!(model, slot, [$($slots_slot_list)?])
                    }
                )*
                $( Command::$other_command(value) => offered!(model, value, [$($other_list)?]), )*
            }
        }

        /// The numeric option value a value-level firmware threshold compares with.
        pub(crate) fn threshold_value(command: &Command) -> Option<u8> {
            match command {
                $( Command::$value_command(value) => gate!(value [$($value_mark)*]), )*
                _ => None,
            }
        }

        /// Compares a report with the value `command` asked for. `None` = the
        /// event is not a report of the Setting the command targets (coupled
        /// Settings share a wire record, so only the targeted one is compared).
        pub(crate) fn compare(command: &Command, event: &Event) -> Option<bool> {
            match (command, event) {
                $(
                    (Command::$value_command(asked), Event::$value_event(reported)) => {
                        Some(asked == reported)
                    }
                )*
                $(
                    (Command::$set_command(asked), Event::$set_event(reported)) => {
                        Some(same_set(asked, reported))
                    }
                )*
                $(
                    (Command::$slots_command { slot, action }, Event::$slots_event(items)) => {
                        items.iter().find(|(s, _)| s == slot).map(|(_, a)| a == action)
                    }
                )*
                _ => None,
            }
        }

        /// Folds a Setting's report into `values`. Returns `false` for an
        /// event that reports no Setting, which leaves `values` unchanged.
        pub(crate) fn fold(values: &mut Values, event: &Event, at: Instant) -> bool {
            match event {
                $( Event::$value_event(value) => values.$value = Some(Reported { value: value.clone(), at }), )*
                $( Event::$set_event(value) => values.$set = Some(Reported { value: value.clone(), at }), )*
                $( Event::$slots_event(items) => merge_slots(&mut values.$slots, items, at), )*
                $( $other_event => return false, )*
            }
            true
        }

        /// Per Setting: a command, a report of the commanded value, and a
        /// report of another value.
        #[cfg(test)]
        fn samples() -> Vec<(Setting, Command, Event, Event)> {
            let slot = TouchSlot { side: rose_proto::Side::Left, gesture: rose_proto::Gesture::Single };
            let other_slot = TouchSlot { side: rose_proto::Side::Right, gesture: rose_proto::Gesture::Long };
            vec![
                $(
                    (
                        Setting::$value_event,
                        Command::$value_command($value_same),
                        Event::$value_event($value_same),
                        Event::$value_event($value_other),
                    ),
                )*
                $(
                    (
                        Setting::$set_event,
                        Command::$set_command($set_same),
                        Event::$set_event({
                            let mut same = $set_same;
                            same.reverse();
                            same
                        }),
                        Event::$set_event($set_other),
                    ),
                )*
                $(
                    (
                        Setting::$slots_event,
                        Command::$slots_command { slot, action: 1 },
                        Event::$slots_event(vec![(other_slot, 2), (slot, 1)]),
                        Event::$slots_event(vec![(slot, 2)]),
                    ),
                )*
            ]
        }
    };
}

settings! {
    /// Values as reported. `None` = not reported in this session yet.
    pub struct Values {
        battery: Battery,
        firmware: Firmware,
        find_left: bool,
        find_right: bool,
    }
    commands without a setting {
        FindDevice => FindDevice in find_targets,
        SyncTime => TimeSync,
    }
    events without a setting {
        Event::Battery { .. },
        Event::Firmware { .. },
        Event::FindStatus { .. },
        Event::Acknowledged { .. },
        Event::Unknown { .. },
        Event::Malformed { .. },
    }
    values {
        noise_mode: NoiseMode = SetNoiseMode / NoiseMode, NoiseMode [primary] in noise_modes
            (NoiseMode::Anc, NoiseMode::Wind);
        anc_level: u8 = SetAncLevel / AncLevel, AncLevel [primary gated] in anc_levels (1, 2);
        transparency_level: u8 = SetTransparencyLevel / TransparencyLevel, TransparencyLevel [primary gated]
            in transparency_levels (1, 2);
        eq_preset: u8 = SetEqPreset / EqPreset, EqPreset [primary gated] in eq_presets (1, 2);
        custom_eq: Vec<i8> = SetCustomEq / CustomEq, CustomEq [primary] (vec![1, -2], vec![-2, 1]);
        bass_boost: u8 = SetBassBoost / BassBoost, BassBoost [primary gated] in bass_boost_levels (1, 2);
        game_mode: bool = SetGameMode / GameMode, GameMode [primary] (true, false);
        multipoint: bool = SetMultipoint / Multipoint, Multipoint [primary] (true, false);
        audio_mode: u8 = SetAudioMode / AudioMode, AudioMode [primary gated] in audio_modes (1, 2);
        touch_enabled: bool = SetTouchEnabled / TouchEnabled, TouchEnabled [primary] (true, false);
        ear_detection: bool = SetEarDetection / EarDetection, EarDetection [primary] (true, false);
        prompt_volume: u8 = SetPromptVolume / PromptVolume, PromptVolume [primary gated]
            in prompt_volume_levels (1, 2);
        prompt_language: PromptLanguage = SetPromptLanguage / PromptLanguage, PromptLanguage [primary]
            (PromptLanguage::Chinese, PromptLanguage::English);
        gain_level: u8 = SetGainLevel / GainLevel, GainLevel [primary gated] (1, 2);
        hearing_protection: u8 = SetHearingProtection / HearingProtection, HearingProtection [primary gated] (1, 2);
        hide_search: bool = SetHideSearch / HideSearch, HideSearch [primary] (true, false);
        spatial_audio: bool = SetSpatialAudio / SpatialAudio, SpatialAudio [primary] (true, false);
        spatial_mode: SpatialMode = SetSpatialMode / SpatialMode, SpatialAudio []
            (SpatialMode::Fixed, SpatialMode::HeadTracking);
        spatial_content: SpatialContent = SetSpatialContent / SpatialContent, SpatialAudio []
            (SpatialContent::Music, SpatialContent::Movie);
        ear_adaptive: bool = SetEarAdaptive / EarAdaptive, EarAdaptive [primary] (true, false);
        tap_enabled: bool = SetTapEnabled / TapEnabled, TapControl [primary] (true, false);
        independent_mic_active: bool = SetIndependentMicActive / IndependentMicActive, IndependentMic [primary] (true, false);
        independent_mic_mode: bool = SetIndependentMicMode / IndependentMicMode, IndependentMic [] (true, false);
    }
    sets {
        anc_cycle: Vec<NoiseMode> = SetAncCycle / AncCycle, AncCycle [primary] in noise_modes
            (vec![NoiseMode::Anc, NoiseMode::Normal], vec![NoiseMode::Anc]);
    }
    slots {
        /// Merged across reports: a partial report updates only its slots.
        touch_actions = SetTouchAction / TouchActions, TouchActions [primary]
            in touch_actions at touch_slots;
        tap_actions = SetTapAction / TapActions, TapControl [] in touch_actions;
    }
}

impl Setting {
    /// The Setting that tells whether `capability` has been reported.
    pub(crate) fn primary_of(capability: Capability) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.primary() && s.capability() == capability)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_is_judged_only_by_reports_of_its_setting() {
        let samples = samples();
        for (setting, command, same, other) in &samples {
            assert_eq!(capability_of(command), setting.capability(), "{setting:?}");
            assert!(has_readback(command), "{setting:?}");
            assert_eq!(compare(command, same), Some(true), "{setting:?}");
            assert_eq!(compare(command, other), Some(false), "{setting:?}");
            for (unrelated, _, report, _) in &samples {
                if unrelated != setting {
                    assert_eq!(compare(command, report), None, "{setting:?} by {unrelated:?}");
                }
            }
        }
    }

    #[test]
    fn a_report_fills_only_its_setting() {
        for (setting, _, report, _) in samples() {
            let mut values = Values::default();
            assert!(fold(&mut values, &report, Instant::now()), "{setting:?}");
            for &other in Setting::ALL {
                assert_eq!(other.reported_in(&values), other == setting, "{setting:?} → {other:?}");
            }
        }
    }

    #[test]
    fn every_offered_capability_is_judged_by_one_setting() {
        for model in rose_proto::models::MODELS {
            for &capability in model.capabilities {
                let primaries = Setting::ALL
                    .iter()
                    .filter(|s| s.capability() == capability && s.primary())
                    .count();
                let without_setting = matches!(
                    capability,
                    Capability::Battery
                        | Capability::Firmware
                        | Capability::FindDevice
                        | Capability::TimeSync
                );
                assert_eq!(
                    primaries,
                    usize::from(!without_setting),
                    "{capability:?} in {}",
                    model.id
                );
            }
        }
    }

    #[test]
    fn admit_refuses_every_setting_the_model_does_not_offer() {
        for model in rose_proto::models::MODELS {
            for (setting, command, _, _) in samples() {
                let capability = setting.capability();
                if !model.has(capability) {
                    assert_eq!(
                        admit(model, &command),
                        Err(CommandError::NotOffered(capability)),
                        "{} {setting:?}",
                        model.id
                    );
                }
            }
        }
    }

    #[test]
    fn targets_distinguish_settings_and_touch_slots() {
        use rose_proto::{FindTarget, Gesture, Side};
        let l1 = TouchSlot { side: Side::Left, gesture: Gesture::Single };
        let r1 = TouchSlot { side: Side::Right, gesture: Gesture::Single };
        let l2 = TouchSlot { side: Side::Left, gesture: Gesture::Double };
        assert_eq!(
            target_of(&Command::SetNoiseMode(NoiseMode::Anc)),
            target_of(&Command::SetNoiseMode(NoiseMode::Normal))
        );
        assert_ne!(
            target_of(&Command::SetSpatialAudio(true)),
            target_of(&Command::SetSpatialMode(SpatialMode::Fixed))
        );
        assert_ne!(
            target_of(&Command::SetSpatialMode(SpatialMode::Fixed)),
            target_of(&Command::SetSpatialContent(SpatialContent::Music))
        );
        assert_ne!(
            target_of(&Command::SetTapEnabled(true)),
            target_of(&Command::SetTapAction { slot: l2, action: 1 })
        );
        assert_eq!(
            target_of(&Command::SetTouchAction { slot: l1, action: 1 }),
            target_of(&Command::SetTouchAction { slot: l1, action: 2 })
        );
        assert_ne!(
            target_of(&Command::SetTouchAction { slot: l1, action: 1 }),
            target_of(&Command::SetTouchAction { slot: r1, action: 1 })
        );
        assert_eq!(target_of(&Command::FindDevice(FindTarget::Left)), None);
    }

    #[test]
    fn admit_takes_only_values_from_the_models_lists() {
        use CommandError::{NotAnOption, NotOffered};
        use rose_proto::models::{
            ASTROX, BUDSFREE, CAMBRIAN, CAMBRIAN_S, EARFREE_I5, OPENFREE_0B0A0A0B,
            OPENFREE_0B0A0A0C, SPORTFREE,
        };
        use rose_proto::{FindTarget, Gesture, Side};
        let at = |side, gesture| TouchSlot { side, gesture };
        let cases = [
            (&EARFREE_I5, Command::SetGameMode(true), Ok(())),
            (&EARFREE_I5, Command::SetBassBoost(1), Err(NotOffered(Capability::BassBoost))),
            (&EARFREE_I5, Command::SetNoiseMode(NoiseMode::Wind), Ok(())),
            (
                &EARFREE_I5,
                Command::SetNoiseMode(NoiseMode::DeepAnc),
                Err(NotAnOption(Capability::NoiseMode)),
            ),
            (
                &EARFREE_I5,
                Command::SetAncCycle(vec![NoiseMode::Anc, NoiseMode::AutoAnc]),
                Err(NotAnOption(Capability::AncCycle)),
            ),
            (&EARFREE_I5, Command::SetPromptVolume(5), Ok(())),
            (&EARFREE_I5, Command::SetPromptVolume(0), Err(NotAnOption(Capability::PromptVolume))),
            (&CAMBRIAN, Command::SetTransparencyLevel(2), Ok(())),
            (
                &CAMBRIAN,
                Command::SetTransparencyLevel(4),
                Err(NotAnOption(Capability::TransparencyLevel)),
            ),
            (&CAMBRIAN_S, Command::FindDevice(FindTarget::Both), Ok(())),
            (
                &CAMBRIAN_S,
                Command::FindDevice(FindTarget::Left),
                Err(NotAnOption(Capability::FindDevice)),
            ),
            (&OPENFREE_0B0A0A0C, Command::SetAudioMode(2), Ok(())),
            (&OPENFREE_0B0A0A0B, Command::SetAudioMode(2), Err(NotAnOption(Capability::AudioMode))),
            (
                &BUDSFREE,
                Command::SetTouchAction { slot: at(Side::Left, Gesture::Single), action: 5 },
                Ok(()),
            ),
            (
                &BUDSFREE,
                Command::SetTouchAction { slot: at(Side::Left, Gesture::Single), action: 4 },
                Err(NotAnOption(Capability::TouchActions)),
            ),
            (
                &SPORTFREE,
                Command::SetTouchAction { slot: at(Side::Left, Gesture::Long), action: 1 },
                Err(NotAnOption(Capability::TouchActions)),
            ),
            (
                &ASTROX,
                Command::SetTapAction { slot: at(Side::Left, Gesture::Double), action: 8 },
                Err(NotAnOption(Capability::TapControl)),
            ),
        ];
        for (model, command, verdict) in cases {
            assert_eq!(admit(model, &command), verdict, "{} {command:?}", model.id);
        }
    }
}
