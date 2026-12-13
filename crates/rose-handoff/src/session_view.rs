//! What one host shows the group of a headphone session it runs
//! (`docs/architecture.md` 7.4): a serializable projection of
//! [`DeviceState`]. Serde lives only here; `rose-session` and `rose-proto`
//! types stay out of the wire format. Each mirrored enum converts with an
//! exhaustive match both ways, so a new variant fails to build here instead of
//! going missing on the wire.

use std::collections::BTreeMap;
use std::time::Instant;

use rose_proto::ModelSpec;
use rose_session::{DeviceState, Reported, TouchSlotKey};
use serde::{Deserialize, Serialize};

/// A registered model: RoseLink's `id`, plus the advertised-prefix `branch`
/// where one configuration has several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelKey {
    pub id: String,
    pub branch: Option<String>,
}

impl ModelKey {
    pub fn of(model: &ModelSpec) -> Self {
        Self { id: model.id.into(), branch: model.branch.map(Into::into) }
    }

    /// The model in this host's model table; `None` when this build does not
    /// know it.
    pub fn spec(&self) -> Option<&'static ModelSpec> {
        rose_proto::models::by_key(&self.id, self.branch.as_deref())
    }
}

/// A session snapshot without report times: those are this host's
/// `Instant`s and mean nothing elsewhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionView {
    model: ModelKey,
    phase: Phase,
    values: Values,
    pending: Vec<Capability>,
}

impl SessionView {
    pub fn of(state: &DeviceState) -> Self {
        Self {
            model: ModelKey::of(state.model),
            phase: state.phase.into(),
            values: Values::of(&state.values),
            pending: state.pending.iter().map(|&c| c.into()).collect(),
        }
    }

    pub fn model(&self) -> &ModelKey {
        &self.model
    }

    /// The capabilities with a write in flight on the holder.
    pub(crate) fn pending(&self) -> &[Capability] {
        &self.pending
    }

    /// The snapshot as a device state, every value reported `at` (when it
    /// arrived here). `None` when this host does not know the model.
    pub fn state(&self, at: Instant) -> Option<DeviceState> {
        Some(DeviceState {
            model: self.model.spec()?,
            phase: self.phase.into(),
            values: self.values.state(at),
            pending: self.pending.iter().map(|&c| c.into()).collect(),
        })
    }
}

/// A serde copy of a fieldless enum, with conversions both ways.
macro_rules! mirror {
    ($name:ident = $orig:path { $($variant:ident),* $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub(crate) enum $name { $($variant),* }

        impl From<$orig> for $name {
            fn from(v: $orig) -> Self {
                use $orig as O;
                match v { $(O::$variant => Self::$variant),* }
            }
        }

        impl From<$name> for $orig {
            fn from(v: $name) -> Self {
                use $orig as O;
                match v { $($name::$variant => O::$variant),* }
            }
        }
    };
}

mirror!(Phase = rose_session::Phase { Handshaking, Responding, Loaded, Closed });
mirror!(
    NoiseMode =
        rose_proto::NoiseMode { Anc, Normal, Transparency, Wind, AutoAnc, DeepAnc, DynamicAnc }
);
mirror!(PromptLanguage = rose_proto::PromptLanguage { Chinese, English });
mirror!(SpatialMode = rose_proto::SpatialMode { Off, Fixed, HeadTracking });
mirror!(SpatialContent = rose_proto::SpatialContent { Music, Movie, Game, Tv });
mirror!(FindTarget = rose_proto::FindTarget { Left, Right, Both, Stop });
mirror!(
    Capability = rose_proto::Capability {
        Battery,
        Firmware,
        NoiseMode,
        AncLevel,
        TransparencyLevel,
        AncCycle,
        EqPreset,
        CustomEq,
        BassBoost,
        GameMode,
        Multipoint,
        AudioMode,
        TouchEnabled,
        TouchActions,
        EarDetection,
        PromptVolume,
        PromptLanguage,
        FindDevice,
        GainLevel,
        HearingProtection,
        HideSearch,
        SpatialAudio,
        EarAdaptive,
        TapControl,
        IndependentMic,
        TimeSync,
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct BatteryCell {
    raw: u8,
    percent: Option<u8>,
    charging: Option<bool>,
    in_case: Option<bool>,
}

impl From<rose_proto::BatteryCell> for BatteryCell {
    fn from(c: rose_proto::BatteryCell) -> Self {
        let rose_proto::BatteryCell { raw, percent, charging, in_case } = c;
        Self { raw, percent, charging, in_case }
    }
}

impl From<BatteryCell> for rose_proto::BatteryCell {
    fn from(c: BatteryCell) -> Self {
        let BatteryCell { raw, percent, charging, in_case } = c;
        Self { raw, percent, charging, in_case }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Battery {
    left: Option<BatteryCell>,
    right: Option<BatteryCell>,
    case: Option<BatteryCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Firmware {
    raw: Vec<u8>,
    display: String,
    number: Option<u32>,
}

/// One bound touch / tap slot: `(side, gesture, action)` as in
/// [`TouchSlotKey`]; JSON map keys must be strings.
type Slots = Vec<(u8, u8, u8)>;

/// [`rose_session::Values`] without report times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Values {
    battery: Option<Battery>,
    firmware: Option<Firmware>,
    noise_mode: Option<NoiseMode>,
    anc_level: Option<u8>,
    transparency_level: Option<u8>,
    anc_cycle: Option<Vec<NoiseMode>>,
    eq_preset: Option<u8>,
    custom_eq: Option<Vec<i8>>,
    bass_boost: Option<u8>,
    game_mode: Option<bool>,
    multipoint: Option<bool>,
    audio_mode: Option<u8>,
    touch_enabled: Option<bool>,
    touch_actions: Option<Slots>,
    ear_detection: Option<bool>,
    prompt_volume: Option<u8>,
    prompt_language: Option<PromptLanguage>,
    find_left: Option<bool>,
    find_right: Option<bool>,
    gain_level: Option<u8>,
    hearing_protection: Option<u8>,
    hide_search: Option<bool>,
    spatial_audio: Option<bool>,
    spatial_mode: Option<SpatialMode>,
    spatial_content: Option<SpatialContent>,
    ear_adaptive: Option<bool>,
    tap_enabled: Option<bool>,
    tap_actions: Option<Slots>,
    independent_mic_active: Option<bool>,
    independent_mic_mode: Option<bool>,
}

fn out<T: Clone, U>(r: &Option<Reported<T>>, f: impl FnOnce(T) -> U) -> Option<U> {
    r.as_ref().map(|r| f(r.value.clone()))
}

fn back<T: Clone, U>(v: &Option<T>, at: Instant, f: impl FnOnce(T) -> U) -> Option<Reported<U>> {
    v.as_ref().map(|v| Reported { value: f(v.clone()), at })
}

fn same<T>(v: T) -> T {
    v
}

fn slots_out(map: BTreeMap<TouchSlotKey, u8>) -> Slots {
    map.into_iter().map(|(k, action)| (k.side, k.gesture, action)).collect()
}

fn slots_back(slots: Slots) -> BTreeMap<TouchSlotKey, u8> {
    slots
        .into_iter()
        .map(|(side, gesture, action)| (TouchSlotKey { side, gesture }, action))
        .collect()
}

fn modes_out(modes: Vec<rose_proto::NoiseMode>) -> Vec<NoiseMode> {
    modes.into_iter().map(Into::into).collect()
}

fn modes_back(modes: Vec<NoiseMode>) -> Vec<rose_proto::NoiseMode> {
    modes.into_iter().map(Into::into).collect()
}

impl Values {
    fn of(v: &rose_session::Values) -> Self {
        let rose_session::Values {
            battery,
            firmware,
            noise_mode,
            anc_level,
            transparency_level,
            anc_cycle,
            eq_preset,
            custom_eq,
            bass_boost,
            game_mode,
            multipoint,
            audio_mode,
            touch_enabled,
            touch_actions,
            ear_detection,
            prompt_volume,
            prompt_language,
            find_left,
            find_right,
            gain_level,
            hearing_protection,
            hide_search,
            spatial_audio,
            spatial_mode,
            spatial_content,
            ear_adaptive,
            tap_enabled,
            tap_actions,
            independent_mic_active,
            independent_mic_mode,
        } = v;
        let cell = |c: &Option<Reported<rose_proto::BatteryCell>>| out(c, BatteryCell::from);
        Self {
            battery: out(battery, |b| Battery {
                left: cell(&b.left),
                right: cell(&b.right),
                case: cell(&b.case),
            }),
            firmware: out(firmware, |f| Firmware {
                raw: f.raw,
                display: f.display,
                number: f.number,
            }),
            noise_mode: out(noise_mode, Into::into),
            anc_level: out(anc_level, same),
            transparency_level: out(transparency_level, same),
            anc_cycle: out(anc_cycle, modes_out),
            eq_preset: out(eq_preset, same),
            custom_eq: out(custom_eq, same),
            bass_boost: out(bass_boost, same),
            game_mode: out(game_mode, same),
            multipoint: out(multipoint, same),
            audio_mode: out(audio_mode, same),
            touch_enabled: out(touch_enabled, same),
            touch_actions: out(touch_actions, slots_out),
            ear_detection: out(ear_detection, same),
            prompt_volume: out(prompt_volume, same),
            prompt_language: out(prompt_language, Into::into),
            find_left: out(find_left, same),
            find_right: out(find_right, same),
            gain_level: out(gain_level, same),
            hearing_protection: out(hearing_protection, same),
            hide_search: out(hide_search, same),
            spatial_audio: out(spatial_audio, same),
            spatial_mode: out(spatial_mode, Into::into),
            spatial_content: out(spatial_content, Into::into),
            ear_adaptive: out(ear_adaptive, same),
            tap_enabled: out(tap_enabled, same),
            tap_actions: out(tap_actions, slots_out),
            independent_mic_active: out(independent_mic_active, same),
            independent_mic_mode: out(independent_mic_mode, same),
        }
    }

    fn state(&self, at: Instant) -> rose_session::Values {
        let cell = |c: &Option<BatteryCell>| back(c, at, rose_proto::BatteryCell::from);
        rose_session::Values {
            battery: back(&self.battery, at, |b| rose_session::Battery {
                left: cell(&b.left),
                right: cell(&b.right),
                case: cell(&b.case),
            }),
            firmware: back(&self.firmware, at, |f| rose_session::Firmware {
                raw: f.raw,
                display: f.display,
                number: f.number,
            }),
            noise_mode: back(&self.noise_mode, at, Into::into),
            anc_level: back(&self.anc_level, at, same),
            transparency_level: back(&self.transparency_level, at, same),
            anc_cycle: back(&self.anc_cycle, at, modes_back),
            eq_preset: back(&self.eq_preset, at, same),
            custom_eq: back(&self.custom_eq, at, same),
            bass_boost: back(&self.bass_boost, at, same),
            game_mode: back(&self.game_mode, at, same),
            multipoint: back(&self.multipoint, at, same),
            audio_mode: back(&self.audio_mode, at, same),
            touch_enabled: back(&self.touch_enabled, at, same),
            touch_actions: back(&self.touch_actions, at, slots_back),
            ear_detection: back(&self.ear_detection, at, same),
            prompt_volume: back(&self.prompt_volume, at, same),
            prompt_language: back(&self.prompt_language, at, Into::into),
            find_left: back(&self.find_left, at, same),
            find_right: back(&self.find_right, at, same),
            gain_level: back(&self.gain_level, at, same),
            hearing_protection: back(&self.hearing_protection, at, same),
            hide_search: back(&self.hide_search, at, same),
            spatial_audio: back(&self.spatial_audio, at, same),
            spatial_mode: back(&self.spatial_mode, at, Into::into),
            spatial_content: back(&self.spatial_content, at, Into::into),
            ear_adaptive: back(&self.ear_adaptive, at, same),
            tap_enabled: back(&self.tap_enabled, at, same),
            tap_actions: back(&self.tap_actions, at, slots_back),
            independent_mic_active: back(&self.independent_mic_active, at, same),
            independent_mic_mode: back(&self.independent_mic_mode, at, same),
        }
    }
}
