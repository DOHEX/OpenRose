//! Static description of one RoseLink headphone configuration.
//!
//! Instances live in `rose-registry` (generated from the research repository);
//! this crate only defines the shape so codecs can read it.

use crate::types::{NoiseMode, TouchSlot};

/// Control protocol family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    F8,
    Zt,
    RsCommon,
    RsCommonV2,
}

/// RoseLink `earType`. `Head` is a program category, not a proof of form factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EarType {
    Tws,
    Head,
}

/// RoseLink `BatteryType` slot. Single-battery devices report through `Case`
/// (RoseLink's `charge` slot); [`ModelSpec::single_battery`] tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatterySlot {
    Left,
    Right,
    Case,
}

/// One entry of a RoseLink option list: the i18n label key or name, and the
/// app value the UI passes to the sender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OptionValue {
    pub name: &'static str,
    pub value: u8,
}

/// A user-facing control the model's RoseLink configuration exposes.
///
/// Presence means the configuration builds the widget; it does not prove the
/// firmware accepts the command; users report the ones that do not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Capability {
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
    /// The device expects the host's local time after the handshake
    /// (Astro X). The session sends [`crate::Command::SyncTime`].
    TimeSync,
}

/// Minimum firmware (RoseLink's integer comparison, Smi already decoded) for a
/// capability, or for one value of it when `value` is set (e.g. i7 prompt
/// volume 0 needs 304).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Threshold {
    pub capability: Capability,
    pub value: Option<u8>,
    pub min_firmware: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    /// RoseLink `RDeviceType` enum name, e.g. `EARFREE_I5`. Codecs key
    /// per-model behavior on it. Not unique on its own: see `branch`.
    pub id: &'static str,
    /// Set when RoseLink varies options by advertised prefix within one
    /// configuration (e.g. OpenFeel `0b0a0a0b`/`0c`/`0d`): the registry emits
    /// one spec per branch, keyed by `(id, branch)`, each with that branch's
    /// prefixes and options. `None` for single-branch configurations.
    pub branch: Option<&'static str>,
    pub display_name: &'static str,
    pub internal_name: &'static str,
    pub family: Family,
    pub ear_type: EarType,
    /// Normalized manufacturer-data hex prefixes (see [`crate::adv`]).
    pub prefixes: &'static [&'static str],
    pub spp_allowed: bool,
    pub spp_uuid: Option<&'static str>,
    pub battery_slots: &'static [BatterySlot],
    /// True when the model has one battery reported through the case slot.
    pub single_battery: bool,
    pub capabilities: &'static [Capability],
    pub noise_modes: &'static [NoiseMode],
    /// UI levels (e.g. `[1, 3, 5]`); empty when the model has no level control.
    pub anc_levels: &'static [u8],
    pub transparency_levels: &'static [u8],
    pub prompt_volume_levels: &'static [u8],
    /// UI levels of the bass-boost control (1-based); empty when absent.
    pub bass_boost_levels: &'static [u8],
    pub eq_presets: &'static [OptionValue],
    pub audio_modes: &'static [OptionValue],
    /// RoseLink `useAudioModeNotMulDeviceMode`: multipoint is a value of the
    /// audio-mode byte, not a setting of its own. Turning multipoint on
    /// changes the audio mode, and choosing another audio mode turns
    /// multipoint off.
    pub audio_multipoint_coupled: bool,
    /// Every (key group, gesture) slot the model lets the user bind. Key
    /// groups may offer different gestures (HeadFeel power key vs ANC key).
    pub touch_slots: &'static [TouchSlot],
    pub touch_actions: &'static [OptionValue],
    pub thresholds: &'static [Threshold],
    /// RS Common V2 only: field IDs of the model's `FA` handshake query, in
    /// RoseLink 3.8.7 order. Empty for other families.
    pub init_query_ids: &'static [u8],
    /// RoseLink versions that register this configuration ("3.8.0", "3.8.6",
    /// "3.8.7").
    pub seen_in: &'static [&'static str],
}

impl ModelSpec {
    pub fn has(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }
}
