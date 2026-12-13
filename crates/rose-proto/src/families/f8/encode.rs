//! Semantic command → F8 frames.

use super::F8Handler;
use super::wire::{self, cmd, command_frame, query_frame, touch_slot_code};
use crate::{Capability, Command, EncodeError, FindTarget, Frame, NoiseMode, PromptLanguage};

fn command(code: u8, data: &[u8]) -> Vec<Frame> {
    vec![command_frame(code, data)]
}

fn no_encoding(what: &'static str) -> Result<Vec<Frame>, EncodeError> {
    Err(EncodeError::NoEncoding(what))
}

fn flag(on: bool) -> u8 {
    u8::from(on)
}

/// RoseLink UI level → wire value. `setAncLevel`/`setTransLevel` map UI
/// `1/3/5` to `2/1/0` and pass every other value through; the template holds a
/// single decimal digit, so only 0..=9 can be expressed.
pub(super) fn level_wire(ui: u8) -> Result<u8, EncodeError> {
    match ui {
        1 => Ok(2),
        3 => Ok(1),
        5 => Ok(0),
        0..=9 => Ok(ui),
        _ => Err(EncodeError::InvalidValue("level")),
    }
}

fn level_command(code: u8, ui: u8) -> Result<Vec<Frame>, EncodeError> {
    Ok(command(code, &[level_wire(ui)?]))
}

/// RoseLink's EQ dispatch (`DeviceEqIntent::setEq`) is keyed on the option's
/// app value, not its label: 0 → `setEqPop` (`01`), 1 → `setEqHifi` (`00`),
/// 2 → `setEqRock` (`02`). AGATE's "Rock(0)" therefore sends `01`.
pub(super) fn eq_wire(app: u8) -> Option<u8> {
    match app {
        0 => Some(0x01),
        1 => Some(0x00),
        2 => Some(0x02),
        _ => None,
    }
}

/// `setAudioAacSbc` / `setAudioLdac` / `setAudioMulDevice` share command `2B`;
/// app values (`DeviceAudioType`) are 0 = AAC/SBC, 1 = LDAC, 7 = multipoint.
pub(super) fn audio_wire(app: u8) -> Option<u8> {
    match app {
        0 => Some(0x02),
        1 => Some(0x01),
        7 => Some(0x00),
        _ => None,
    }
}

pub(super) fn noise_wire(handler: F8Handler, mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Anc => Some(0x01),
        NoiseMode::Transparency => Some(0x02),
        NoiseMode::Wind => Some(0x00),
        NoiseMode::Normal if handler == F8Handler::Explorer => Some(0x00),
        NoiseMode::Normal => Some(0x03),
        NoiseMode::AutoAnc | NoiseMode::DeepAnc | NoiseMode::DynamicAnc => None,
    }
}

pub(super) fn encode(handler: F8Handler, request: &Command) -> Result<Vec<Frame>, EncodeError> {
    match request {
        Command::SetNoiseMode(mode) => {
            let wire = noise_wire(handler, *mode).ok_or(EncodeError::NoEncoding("noise mode"))?;
            Ok(command(cmd::NOISE_MODE, &[wire]))
        }
        Command::SetAncLevel(ui) => level_command(cmd::ANC_LEVEL, *ui),
        Command::SetTransparencyLevel(ui) => level_command(cmd::TRANSPARENCY_LEVEL, *ui),
        Command::SetEqPreset(app) => {
            let wire = eq_wire(*app).ok_or(EncodeError::NoEncoding("EQ preset"))?;
            Ok(command(cmd::EQ, &[0x00, wire]))
        }
        Command::SetGameMode(on) => Ok(command(cmd::GAME_MODE, &[flag(*on)])),
        Command::SetMultipoint(on) => {
            Ok(command(cmd::AUDIO_MODE, &[if *on { 0x00 } else { 0x02 }]))
        }
        Command::SetAudioMode(app) => {
            let wire = audio_wire(*app).ok_or(EncodeError::NoEncoding("audio mode"))?;
            Ok(command(cmd::AUDIO_MODE, &[wire]))
        }
        Command::SetTouchEnabled(on) => Ok(command(cmd::TOUCH_SWITCH, &[flag(*on)])),
        Command::SetTouchAction { slot, action } => {
            if *action > 9 {
                return Err(EncodeError::InvalidValue("touch action"));
            }
            Ok(command(cmd::TOUCH_ACTION, &[touch_slot_code(*slot), 0x01, *action]))
        }
        Command::SetEarDetection(on) => Ok(command(cmd::EAR_DETECTION, &[flag(*on)])),
        Command::SetPromptVolume(level) => {
            if *level > 9 {
                return Err(EncodeError::InvalidValue("prompt volume"));
            }
            Ok(command(cmd::PROMPT_VOLUME, &[*level]))
        }
        Command::SetPromptLanguage(language) => {
            let wire = match language {
                PromptLanguage::Chinese => 0x00,
                PromptLanguage::English => 0x01,
            };
            Ok(command(cmd::EAR_LANGUAGE, &[wire]))
        }
        Command::FindDevice(target) => {
            let wire = match target {
                FindTarget::Stop => 0x00,
                FindTarget::Left => 0x01,
                FindTarget::Right => 0x02,
                FindTarget::Both => 0x03,
            };
            Ok(command(cmd::FIND, &[wire]))
        }
        Command::SetAncCycle(_) => no_encoding("ANC cycle"),
        Command::SetCustomEq(_) => no_encoding("custom EQ"),
        Command::SetBassBoost(_) => no_encoding("bass boost"),
        Command::SetGainLevel(_) => no_encoding("gain level"),
        Command::SetHearingProtection(_) => no_encoding("hearing protection"),
        Command::SetHideSearch(_) => no_encoding("hide search"),
        Command::SetSpatialAudio(_) => no_encoding("spatial audio"),
        Command::SetSpatialMode(_) => no_encoding("spatial mode"),
        Command::SetSpatialContent(_) => no_encoding("spatial content"),
        Command::SetEarAdaptive(_) => no_encoding("ear adaptive"),
        Command::SetTapEnabled(_) => no_encoding("tap control"),
        Command::SetTapAction { .. } => no_encoding("tap action"),
        Command::SetIndependentMicActive(_) => no_encoding("independent mic"),
        Command::SetIndependentMicMode(_) => no_encoding("independent mic mode"),
        Command::SyncTime(_) => no_encoding("time sync"),
    }
}

/// F8 has one query per notification type; capabilities sharing a type
/// (`Multipoint` and `AudioMode` both read `0B`) produce one frame.
fn query_tag(capability: Capability) -> Result<u8, EncodeError> {
    if capability == Capability::FindDevice {
        return Err(EncodeError::NoEncoding("find device has no status query"));
    }
    wire::query_tag(capability).ok_or(EncodeError::NoEncoding("capability has no F8 query"))
}

pub(super) fn query(capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
    let mut tags: Vec<u8> = Vec::with_capacity(capabilities.len());
    for &capability in capabilities {
        let t = query_tag(capability)?;
        if !tags.contains(&t) {
            tags.push(t);
        }
    }
    Ok(tags.into_iter().map(query_frame).collect())
}
