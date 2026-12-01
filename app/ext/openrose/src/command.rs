//! Typed commands from TSX → `rose_proto::Command`.
//!
//! TSX builds a [`CommandArg`] (its `src/rose/commands.ts` offers one typed
//! constructor per kind); this module checks that the fields a kind needs are
//! present and converts them. What the model accepts is the session's call.

use nsh_core::prelude::*;
use rose_proto::Command;

use crate::names::{
    FindTargetName, GestureName, NoiseModeName, PromptLanguageName, SideName, SpatialContentName,
    SpatialModeName,
};

/// Which command a [`CommandArg`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum CommandKind {
    /// Switch the noise mode (`mode`).
    SetNoiseMode,
    /// ANC level (`value`).
    SetAncLevel,
    /// Transparency level (`value`).
    SetTransparencyLevel,
    /// Modes in the touch cycle (`modes`).
    SetAncCycle,
    /// EQ preset (`value`).
    SetEqPreset,
    /// Custom EQ gains in dB (`gains`).
    SetCustomEq,
    /// Bass boost level (`value`).
    SetBassBoost,
    /// Game mode (`enabled`).
    SetGameMode,
    /// Multipoint (`enabled`).
    SetMultipoint,
    /// Audio mode (`value`).
    SetAudioMode,
    /// Touch controls (`enabled`).
    SetTouchEnabled,
    /// Bind a touch slot (`side`, `gesture`, `value` = action).
    SetTouchAction,
    /// Ear detection (`enabled`).
    SetEarDetection,
    /// Prompt volume (`value`).
    SetPromptVolume,
    /// Prompt language (`language`).
    SetPromptLanguage,
    /// Ring or stop the find-device tone (`target`).
    FindDevice,
    /// Gain level (`value`).
    SetGainLevel,
    /// Hearing protection (`value`).
    SetHearingProtection,
    /// Hide search (`enabled`).
    SetHideSearch,
    /// Spatial audio (`enabled`).
    SetSpatialAudio,
    /// Spatial head tracking (`spatialMode`).
    SetSpatialMode,
    /// Spatial content profile (`spatialContent`).
    SetSpatialContent,
    /// Ear-adaptive tuning (`enabled`).
    SetEarAdaptive,
    /// Tap control (`enabled`).
    SetTapEnabled,
    /// Bind a tap slot (`side`, `gesture`, `value` = action).
    SetTapAction,
    /// Independent microphone active (`enabled`).
    SetIndependentMicActive,
    /// Independent microphone mode (`enabled`).
    SetIndependentMicMode,
}

/// A command from TSX: `kind` and the fields it needs.
#[derive(Debug, Clone, Default, PartialEq, JsObject)]
pub struct CommandArg {
    /// Which command.
    pub kind: Option<CommandKind>,
    /// The noise mode, for `setNoiseMode`.
    pub mode: Option<NoiseModeName>,
    /// The modes of the touch cycle, for `setAncCycle`.
    pub modes: Option<Vec<NoiseModeName>>,
    /// The level, option value or action the kind takes.
    pub value: Option<u32>,
    /// On or off.
    pub enabled: Option<bool>,
    /// Band gains in dB, for `setCustomEq`.
    pub gains: Option<Vec<i32>>,
    /// The key group of a slot.
    pub side: Option<SideName>,
    /// The gesture of a slot.
    pub gesture: Option<GestureName>,
    /// The find-device target.
    pub target: Option<FindTargetName>,
    /// The prompt language.
    pub language: Option<PromptLanguageName>,
    /// The spatial head-tracking mode.
    pub spatial_mode: Option<SpatialModeName>,
    /// The spatial content profile.
    pub spatial_content: Option<SpatialContentName>,
}

fn need<T>(value: Option<T>, field: &str, kind: CommandKind) -> Result<T, String> {
    value.ok_or_else(|| format!("{kind:?} needs `{field}`"))
}

fn byte(value: Option<u32>, kind: CommandKind) -> Result<u8, String> {
    let value = need(value, "value", kind)?;
    u8::try_from(value).map_err(|_| format!("{kind:?}: value {value} does not fit a byte"))
}

fn slot(arg: &CommandArg, kind: CommandKind) -> Result<(rose_proto::TouchSlot, u8), String> {
    Ok((
        rose_proto::TouchSlot {
            side: need(arg.side, "side", kind)?.into(),
            gesture: need(arg.gesture, "gesture", kind)?.into(),
        },
        byte(arg.value, kind)?,
    ))
}

impl CommandArg {
    /// The `rose_proto` command, or what is missing.
    pub fn to_command(&self) -> Result<Command, String> {
        let kind = need(self.kind, "kind", CommandKind::SetNoiseMode)?;
        let enabled = || need(self.enabled, "enabled", kind);
        Ok(match kind {
            CommandKind::SetNoiseMode => {
                Command::SetNoiseMode(need(self.mode, "mode", kind)?.into())
            }
            CommandKind::SetAncLevel => Command::SetAncLevel(byte(self.value, kind)?),
            CommandKind::SetTransparencyLevel => {
                Command::SetTransparencyLevel(byte(self.value, kind)?)
            }
            CommandKind::SetAncCycle => Command::SetAncCycle(
                need(self.modes.as_ref(), "modes", kind)?
                    .iter()
                    .map(|m| (*m).into())
                    .collect(),
            ),
            CommandKind::SetEqPreset => Command::SetEqPreset(byte(self.value, kind)?),
            CommandKind::SetCustomEq => {
                let gains = need(self.gains.as_ref(), "gains", kind)?;
                Command::SetCustomEq(
                    gains
                        .iter()
                        .map(|g| {
                            i8::try_from(*g)
                                .map_err(|_| format!("{kind:?}: gain {g} dB does not fit"))
                        })
                        .collect::<Result<_, _>>()?,
                )
            }
            CommandKind::SetBassBoost => Command::SetBassBoost(byte(self.value, kind)?),
            CommandKind::SetGameMode => Command::SetGameMode(enabled()?),
            CommandKind::SetMultipoint => Command::SetMultipoint(enabled()?),
            CommandKind::SetAudioMode => Command::SetAudioMode(byte(self.value, kind)?),
            CommandKind::SetTouchEnabled => Command::SetTouchEnabled(enabled()?),
            CommandKind::SetTouchAction => {
                let (slot, action) = slot(self, kind)?;
                Command::SetTouchAction { slot, action }
            }
            CommandKind::SetEarDetection => Command::SetEarDetection(enabled()?),
            CommandKind::SetPromptVolume => Command::SetPromptVolume(byte(self.value, kind)?),
            CommandKind::SetPromptLanguage => {
                Command::SetPromptLanguage(need(self.language, "language", kind)?.into())
            }
            CommandKind::FindDevice => {
                Command::FindDevice(need(self.target, "target", kind)?.into())
            }
            CommandKind::SetGainLevel => Command::SetGainLevel(byte(self.value, kind)?),
            CommandKind::SetHearingProtection => {
                Command::SetHearingProtection(byte(self.value, kind)?)
            }
            CommandKind::SetHideSearch => Command::SetHideSearch(enabled()?),
            CommandKind::SetSpatialAudio => Command::SetSpatialAudio(enabled()?),
            CommandKind::SetSpatialMode => {
                Command::SetSpatialMode(need(self.spatial_mode, "spatialMode", kind)?.into())
            }
            CommandKind::SetSpatialContent => Command::SetSpatialContent(
                need(self.spatial_content, "spatialContent", kind)?.into(),
            ),
            CommandKind::SetEarAdaptive => Command::SetEarAdaptive(enabled()?),
            CommandKind::SetTapEnabled => Command::SetTapEnabled(enabled()?),
            CommandKind::SetTapAction => {
                let (slot, action) = slot(self, kind)?;
                Command::SetTapAction { slot, action }
            }
            CommandKind::SetIndependentMicActive => Command::SetIndependentMicActive(enabled()?),
            CommandKind::SetIndependentMicMode => Command::SetIndependentMicMode(enabled()?),
        })
    }
}

/// The noise mode after `current` for a one-tap switch (the notification's button): the next
/// of the modes in the headphones' touch cycle, when they reported one with two or more, else
/// of all the model's modes; in the model's order either way (the cycle carries none). From
/// an unknown or unlisted mode, the first. None with fewer than two modes to switch between.
pub(crate) fn next_noise_mode(
    current: Option<NoiseModeName>,
    cycle: Option<&[NoiseModeName]>,
    modes: &[NoiseModeName],
) -> Option<NoiseModeName> {
    let in_cycle: Vec<NoiseModeName> = cycle.map_or_else(Vec::new, |cycle| {
        modes.iter().copied().filter(|m| cycle.contains(m)).collect()
    });
    let order = if in_cycle.len() >= 2 { &in_cycle[..] } else { modes };
    if order.len() < 2 {
        return None;
    }
    let next = current
        .and_then(|c| order.iter().position(|m| *m == c))
        .map_or(0, |i| (i + 1) % order.len());
    Some(order[next])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rose_proto::{Gesture, NoiseMode, Side, TouchSlot};

    fn arg(kind: CommandKind) -> CommandArg {
        CommandArg {
            kind: Some(kind),
            ..CommandArg::default()
        }
    }

    #[test]
    fn maps_the_fields_a_kind_needs() {
        let mut a = arg(CommandKind::SetNoiseMode);
        a.mode = Some(NoiseModeName::Transparency);
        assert_eq!(
            a.to_command(),
            Ok(Command::SetNoiseMode(NoiseMode::Transparency))
        );

        let mut a = arg(CommandKind::SetTouchAction);
        a.side = Some(SideName::Right);
        a.gesture = Some(GestureName::Long);
        a.value = Some(7);
        assert_eq!(
            a.to_command(),
            Ok(Command::SetTouchAction {
                slot: TouchSlot {
                    side: Side::Right,
                    gesture: Gesture::Long
                },
                action: 7
            })
        );

        let mut a = arg(CommandKind::SetGameMode);
        a.enabled = Some(true);
        assert_eq!(a.to_command(), Ok(Command::SetGameMode(true)));
    }

    #[test]
    fn missing_or_oversized_fields_are_errors() {
        assert!(
            arg(CommandKind::SetGameMode)
                .to_command()
                .unwrap_err()
                .contains("enabled")
        );
        let mut a = arg(CommandKind::SetAncLevel);
        a.value = Some(300);
        assert!(a.to_command().unwrap_err().contains("byte"));
        assert!(CommandArg::default().to_command().is_err());
    }

    #[test]
    fn the_noise_button_follows_the_touch_cycle_in_the_models_order() {
        use NoiseModeName::{Anc, Normal, Transparency, Wind};
        let modes = [Anc, Normal, Transparency, Wind];
        // The cycle as reported, in another order: the model's order wins.
        let cycle = [Transparency, Anc];
        assert_eq!(next_noise_mode(Some(Anc), Some(&cycle), &modes), Some(Transparency));
        assert_eq!(next_noise_mode(Some(Transparency), Some(&cycle), &modes), Some(Anc));
        // A mode outside the cycle (set in the app) goes to the cycle's first.
        assert_eq!(next_noise_mode(Some(Wind), Some(&cycle), &modes), Some(Anc));
    }

    #[test]
    fn without_a_usable_cycle_the_noise_button_goes_through_every_mode() {
        use NoiseModeName::{Anc, Normal, Transparency};
        let modes = [Anc, Normal, Transparency];
        assert_eq!(next_noise_mode(Some(Transparency), None, &modes), Some(Anc));
        assert_eq!(next_noise_mode(Some(Normal), Some(&[Normal]), &modes), Some(Transparency));
        assert_eq!(next_noise_mode(None, None, &modes), Some(Anc));
        assert_eq!(next_noise_mode(Some(Anc), None, &[Anc]), None);
        assert_eq!(next_noise_mode(None, None, &[]), None);
    }
}
