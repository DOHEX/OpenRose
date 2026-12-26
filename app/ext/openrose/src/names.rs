//! The string unions TSX sees, one per `rose-proto` enum, with the conversions.
//!
//! Each enum mirrors a `rose-proto` type variant for variant. `PropEnum` turns
//! `AutoAnc` into `"autoAnc"` in TypeScript, so a wrong name is a type error
//! there and a `TypeError` at the call.

use nsh_core::prelude::*;
use rose_proto::{
    BatterySlot, Capability, EarType, Family, FindTarget, Gesture, NoiseMode, PromptLanguage, Side,
    SpatialContent, SpatialMode,
};

macro_rules! mirror {
    ($(#[$meta:meta])* $name:ident <=> $other:ident { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, PropEnum)]
        pub enum $name {
            $(
                $variant,
            )+
        }

        impl $name {
            /// Every variant, in the order of the mirrored type.
            pub const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant),+];
        }

        impl From<$other> for $name {
            fn from(value: $other) -> Self {
                match value {
                    $($other::$variant => Self::$variant,)+
                }
            }
        }

        impl From<$name> for $other {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => Self::$variant,)+
                }
            }
        }
    };
}

mirror! {
    /// A noise-control mode the model offers.
    NoiseModeName <=> NoiseMode { Anc, Normal, Transparency, Wind, AutoAnc, DeepAnc, DynamicAnc }
}

mirror! {
    /// A key group: the left or right earbud, or the first and second key group of a headset.
    SideName <=> Side { Left, Right }
}

mirror! {
    /// A touch gesture.
    GestureName <=> Gesture { Single, Double, Triple, Long }
}

mirror! {
    /// Which earbud the find-device tone rings.
    FindTargetName <=> FindTarget { Left, Right, Both, Stop }
}

mirror! {
    /// The language of the voice prompts.
    PromptLanguageName <=> PromptLanguage { Chinese, English }
}

mirror! {
    /// Spatial-audio head tracking.
    SpatialModeName <=> SpatialMode { Off, Fixed, HeadTracking }
}

mirror! {
    /// The content profile of spatial audio.
    SpatialContentName <=> SpatialContent { Music, Movie, Game, Tv }
}

/// The control protocol family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, PropEnum)]
pub enum FamilyName {
    F8,
    Zt,
    RsCommon,
    RsCommonV2,
}

impl From<Family> for FamilyName {
    fn from(family: Family) -> Self {
        match family {
            Family::F8(_) => Self::F8,
            Family::Zt(_) => Self::Zt,
            Family::RsCommon => Self::RsCommon,
            Family::RsCommonV2(_) => Self::RsCommonV2,
        }
    }
}

mirror! {
    /// The form factor RoseLink files the model under.
    EarTypeName <=> EarType { Tws, Head }
}

mirror! {
    /// A battery slot the model reports.
    BatterySlotName <=> BatterySlot { Left, Right, Case }
}

mirror! {
    /// A control the model offers: the unit of capability checks and pending writes.
    Cap <=> Capability {
        Battery, Firmware, NoiseMode, AncLevel, TransparencyLevel, AncCycle, EqPreset, CustomEq,
        BassBoost, GameMode, Multipoint, AudioMode, TouchEnabled, TouchActions, EarDetection,
        PromptVolume, PromptLanguage, FindDevice, GainLevel, HearingProtection, HideSearch,
        SpatialAudio, EarAdaptive, TapControl, IndependentMic, TimeSync,
    }
}

/// Where the connection to the device stands, as the platform layer sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PropEnum)]
pub enum LinkState {
    /// No device is connected.
    #[default]
    Idle,
    /// The platform is connecting and binding the control endpoints.
    Connecting,
    /// The link is up and a session runs on it.
    Connected,
    /// The link dropped after it was up.
    Lost,
    /// Connecting failed; `error` says why.
    Failed,
}

/// The session's phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum DevicePhase {
    /// Link up, handshake being sent.
    Handshaking,
    /// At least one frame decoded to a known event.
    Responding,
    /// Every capability has a value, or the re-query rounds ran out.
    Loaded,
    /// The session ended; the values are the last snapshot.
    Closed,
}

impl From<rose_session::Phase> for DevicePhase {
    fn from(phase: rose_session::Phase) -> Self {
        match phase {
            rose_session::Phase::Handshaking => Self::Handshaking,
            rose_session::Phase::Responding => Self::Responding,
            rose_session::Phase::Loaded => Self::Loaded,
            rose_session::Phase::Closed => Self::Closed,
        }
    }
}

/// How a write ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum WriteResult {
    /// The device reported the requested value afterwards.
    Confirmed,
    /// The device reported a different value afterwards.
    Mismatch,
    /// Written, but no report for the capability arrived.
    Unconfirmed,
    /// Written; the device never reports what this command sets (find device), so writing it is the whole outcome.
    Written,
    /// The command was refused before anything was written: the model has no such control or the value is out of range.
    Invalid,
    /// The model needs newer firmware (`minFirmware`); `currentFirmware` is absent until it is read.
    Firmware,
    /// The write failed in the Bluetooth layer.
    Transport,
    /// The session ended before the outcome was known.
    Closed,
    /// Sent to another device (`Rose.handoffSend`): it is moving the headphone, or no longer
    /// holds it.
    Switching,
    /// Sent to another device: no online device holds the headphone, or it cannot be reached.
    Offline,
    /// Sent to another device: its OpenRose is a version without remote control.
    Outdated,
}

/// One line of the raw protocol log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum LogKind {
    /// A frame the session wrote.
    Tx,
    /// A notification chunk the device sent.
    Rx,
    /// A record the codec kept as unknown or malformed.
    Undecoded,
    /// A command another device of the group had this session run; `note` names the device
    /// and the command.
    Remote,
    /// One try at opening the control channel or the start of a new connection session;
    /// `note` names the transport, how long it took and how it ended.
    Link,
    /// A handoff move or failure (`note` holds the details).
    Handoff,
}

/// Whether a scanned device was advertising or only known to the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum SeenVia {
    /// Advertising during this scan.
    Advertisement,
    /// Paired, from the system's Bluetooth cache.
    Cache,
}

/// What the last handoff on this host did (`HandoffView.last`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum HandoffKind {
    /// The headphone moved here (`peer` had it, or nobody did).
    In,
    /// This host released the headphone and `peer` connected it.
    Out,
    /// This host released the headphone for `peer`, which could not connect; `ok` is this
    /// host's attempt to connect again.
    Restored,
    /// This host's claim failed; `message` says why.
    Failed,
}

/// Why this host's claim failed (`HandoffEventView.failure`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum HandoffFailure {
    /// This host or `peer` was in another handoff.
    Busy,
    /// `peer` kept the headphone.
    Refused,
    /// This host could not connect; `ok` is the previous host's attempt to connect again.
    Connect,
    /// This host could not read its own audio link.
    Audio,
}

/// The control transport a session connected over (`Snapshot.transport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum TransportName {
    Gatt,
    Spp,
}

impl From<rose_platform::ActiveTransport> for TransportName {
    fn from(value: rose_platform::ActiveTransport) -> Self {
        match value {
            rose_platform::ActiveTransport::Gatt => Self::Gatt,
            rose_platform::ActiveTransport::Spp => Self::Spp,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_round_trip() {
        for mode in [
            NoiseMode::Anc,
            NoiseMode::Normal,
            NoiseMode::Transparency,
            NoiseMode::Wind,
            NoiseMode::AutoAnc,
        ] {
            assert_eq!(NoiseMode::from(NoiseModeName::from(mode)), mode);
        }
        assert_eq!(Capability::from(Cap::from(Capability::TimeSync)), Capability::TimeSync);
        assert_eq!(Gesture::from(GestureName::Long), Gesture::Long);
    }
}
