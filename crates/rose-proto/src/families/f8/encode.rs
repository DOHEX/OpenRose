//! Semantic command → F8 frames.

use super::{Handler, tag};
use crate::{
    Capability, Command, EncodeError, FindTarget, Frame, Gesture, ModelSpec, NoiseMode,
    PromptLanguage, Side, TouchSlot,
};

const HDR: u8 = 0x00;
/// `getKey` is the only frame with another first byte; do not normalize it.
const HDR_GET_KEY: u8 = 0x02;

const CMD_EQ: u8 = 0x20;
const CMD_TOUCH_ACTION: u8 = 0x22;
const CMD_GAME_MODE: u8 = 0x25;
const CMD_EAR_DETECTION: u8 = 0x26;
const CMD_QUERY: u8 = 0x27;
const CMD_EAR_LANGUAGE: u8 = 0x29;
const CMD_FIND: u8 = 0x2A;
const CMD_AUDIO_MODE: u8 = 0x2B;
const CMD_NOISE_MODE: u8 = 0x2C;
const CMD_ANC_LEVEL: u8 = 0x30;
const CMD_TRANSPARENCY_LEVEL: u8 = 0x31;
const CMD_PROMPT_VOLUME: u8 = 0x32;
const CMD_TOUCH_SWITCH: u8 = 0x33;

/// `HDR0 CMD 01 00 LEN DATA…`. LEN is one byte; every known frame has LEN ≤ 3.
fn frame(hdr: u8, cmd: u8, data: &[u8]) -> Frame {
    let mut f = Vec::with_capacity(5 + data.len());
    f.extend_from_slice(&[hdr, cmd, 0x01, 0x00, data.len() as u8]);
    f.extend_from_slice(data);
    f
}

fn command(cmd: u8, data: &[u8]) -> Vec<Frame> {
    vec![frame(HDR, cmd, data)]
}

/// `00 27 01 00 01 <tag>` (`02 27 …` for the key-binding query).
pub(super) fn query_frame(query_tag: u8) -> Frame {
    let hdr = if query_tag == tag::KEYS { HDR_GET_KEY } else { HDR };
    frame(hdr, CMD_QUERY, &[query_tag])
}

fn offered(model: &ModelSpec, capability: Capability) -> Result<(), EncodeError> {
    if model.has(capability) { Ok(()) } else { Err(EncodeError::NotOffered(capability)) }
}

/// F8 has no wire format for this capability: refuse it, distinguishing
/// "model never offered it" from "protocol cannot express it".
fn unsupported(
    model: &ModelSpec,
    capability: Capability,
    what: &'static str,
) -> Result<Vec<Frame>, EncodeError> {
    offered(model, capability)?;
    Err(EncodeError::NoEncoding(what))
}

fn flag(on: bool) -> u8 {
    u8::from(on)
}

/// RoseLink UI level → wire value. `setAncLevel`/`setTransLevel` map UI
/// `1/3/5` to `2/1/0` and pass every other value through; the template holds a
/// single decimal digit, so only 0..=9 can be expressed.
fn level_wire(ui: u8) -> Result<u8, EncodeError> {
    match ui {
        1 => Ok(2),
        3 => Ok(1),
        5 => Ok(0),
        0..=9 => Ok(ui),
        _ => Err(EncodeError::InvalidValue("level")),
    }
}

fn level_command(
    model: &ModelSpec,
    capability: Capability,
    allowed: &[u8],
    cmd: u8,
    ui: u8,
) -> Result<Vec<Frame>, EncodeError> {
    offered(model, capability)?;
    if !allowed.contains(&ui) {
        return Err(EncodeError::InvalidValue("level"));
    }
    Ok(command(cmd, &[level_wire(ui)?]))
}

/// `SS` of the touch-binding template: left/right × single/double/triple/long
/// are `01/02, 03/04, 05/06, 07/08`.
fn touch_slot_code(slot: TouchSlot) -> u8 {
    let gesture = match slot.gesture {
        Gesture::Single => 0,
        Gesture::Double => 1,
        Gesture::Triple => 2,
        Gesture::Long => 3,
    };
    let side = match slot.side {
        Side::Left => 0,
        Side::Right => 1,
    };
    2 * gesture + side + 1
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

fn noise_wire(handler: Handler, mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Anc => Some(0x01),
        NoiseMode::Transparency => Some(0x02),
        NoiseMode::Wind => Some(0x00),
        // `ExplorerSender.setNoiseModeNormal` delegates to `setNoiseModeWind`.
        NoiseMode::Normal if handler == Handler::Explorer => Some(0x00),
        NoiseMode::Normal => Some(0x03),
        NoiseMode::AutoAnc | NoiseMode::DeepAnc | NoiseMode::DynamicAnc => None,
    }
}

pub(super) fn encode(
    model: &'static ModelSpec,
    handler: Handler,
    cmd: &Command,
) -> Result<Vec<Frame>, EncodeError> {
    match cmd {
        Command::SetNoiseMode(mode) => {
            offered(model, Capability::NoiseMode)?;
            if !model.noise_modes.contains(mode) {
                return Err(EncodeError::InvalidValue("noise mode"));
            }
            let wire =
                noise_wire(handler, *mode).ok_or(EncodeError::NoEncoding("noise mode"))?;
            Ok(command(CMD_NOISE_MODE, &[wire]))
        }
        Command::SetAncLevel(ui) => {
            level_command(model, Capability::AncLevel, model.anc_levels, CMD_ANC_LEVEL, *ui)
        }
        Command::SetTransparencyLevel(ui) => level_command(
            model,
            Capability::TransparencyLevel,
            model.transparency_levels,
            CMD_TRANSPARENCY_LEVEL,
            *ui,
        ),
        Command::SetEqPreset(app) => {
            offered(model, Capability::EqPreset)?;
            if !model.eq_presets.iter().any(|o| o.value == *app) {
                return Err(EncodeError::InvalidValue("EQ preset"));
            }
            let wire = eq_wire(*app).ok_or(EncodeError::NoEncoding("EQ preset"))?;
            Ok(command(CMD_EQ, &[0x00, wire]))
        }
        Command::SetGameMode(on) => {
            offered(model, Capability::GameMode)?;
            Ok(command(CMD_GAME_MODE, &[flag(*on)]))
        }
        // F8 couples multipoint with the audio mode: on = `2B 00`, off falls
        // back to AAC/SBC = `2B 02`.
        Command::SetMultipoint(on) => {
            offered(model, Capability::Multipoint)?;
            Ok(command(CMD_AUDIO_MODE, &[if *on { 0x00 } else { 0x02 }]))
        }
        Command::SetAudioMode(app) => {
            offered(model, Capability::AudioMode)?;
            if !model.audio_modes.iter().any(|o| o.value == *app) {
                return Err(EncodeError::InvalidValue("audio mode"));
            }
            let wire = audio_wire(*app).ok_or(EncodeError::NoEncoding("audio mode"))?;
            Ok(command(CMD_AUDIO_MODE, &[wire]))
        }
        Command::SetTouchEnabled(on) => {
            offered(model, Capability::TouchEnabled)?;
            Ok(command(CMD_TOUCH_SWITCH, &[flag(*on)]))
        }
        Command::SetTouchAction { slot, action } => {
            offered(model, Capability::TouchActions)?;
            if !model.touch_slots.contains(slot) {
                return Err(EncodeError::InvalidValue("touch slot"));
            }
            // The template embeds the action as one decimal digit.
            if *action > 9 || !model.touch_actions.iter().any(|o| o.value == *action) {
                return Err(EncodeError::InvalidValue("touch action"));
            }
            Ok(command(CMD_TOUCH_ACTION, &[touch_slot_code(*slot), 0x01, *action]))
        }
        Command::SetEarDetection(on) => {
            offered(model, Capability::EarDetection)?;
            Ok(command(CMD_EAR_DETECTION, &[flag(*on)]))
        }
        Command::SetPromptVolume(level) => {
            offered(model, Capability::PromptVolume)?;
            // `setDingLevel` prepends a literal `0` to the decimal digit.
            if *level > 9 || !model.prompt_volume_levels.contains(level) {
                return Err(EncodeError::InvalidValue("prompt volume"));
            }
            Ok(command(CMD_PROMPT_VOLUME, &[*level]))
        }
        Command::SetPromptLanguage(language) => {
            offered(model, Capability::PromptLanguage)?;
            let wire = match language {
                PromptLanguage::Chinese => 0x00,
                PromptLanguage::English => 0x01,
            };
            Ok(command(CMD_EAR_LANGUAGE, &[wire]))
        }
        Command::FindDevice(target) => {
            offered(model, Capability::FindDevice)?;
            let wire = match target {
                FindTarget::Stop => 0x00,
                FindTarget::Left => 0x01,
                FindTarget::Right => 0x02,
                FindTarget::Both => 0x03,
            };
            Ok(command(CMD_FIND, &[wire]))
        }
        Command::SetAncCycle(_) => unsupported(model, Capability::AncCycle, "ANC cycle"),
        Command::SetCustomEq(_) => unsupported(model, Capability::CustomEq, "custom EQ"),
        Command::SetBassBoost(_) => unsupported(model, Capability::BassBoost, "bass boost"),
        Command::SetGainLevel(_) => unsupported(model, Capability::GainLevel, "gain level"),
        Command::SetHearingProtection(_) => {
            unsupported(model, Capability::HearingProtection, "hearing protection")
        }
        Command::SetHideSearch(_) => unsupported(model, Capability::HideSearch, "hide search"),
        Command::SetSpatialAudio(_) => {
            unsupported(model, Capability::SpatialAudio, "spatial audio")
        }
        Command::SetSpatialMode(_) => unsupported(model, Capability::SpatialAudio, "spatial mode"),
        Command::SetSpatialContent(_) => {
            unsupported(model, Capability::SpatialAudio, "spatial content")
        }
        Command::SetEarAdaptive(_) => unsupported(model, Capability::EarAdaptive, "ear adaptive"),
        Command::SetTapEnabled(_) => unsupported(model, Capability::TapControl, "tap control"),
        Command::SetTapAction { .. } => unsupported(model, Capability::TapControl, "tap action"),
        Command::SetIndependentMicActive(_) => {
            unsupported(model, Capability::IndependentMic, "independent mic")
        }
        Command::SetIndependentMicMode(_) => {
            unsupported(model, Capability::IndependentMic, "independent mic mode")
        }
        Command::SyncTime(_) => unsupported(model, Capability::TimeSync, "time sync"),
    }
}

/// F8 has one query per notification type; capabilities sharing a type
/// (`Multipoint` and `AudioMode` both read `0B`) produce one frame.
fn query_tag(capability: Capability) -> Result<u8, EncodeError> {
    Ok(match capability {
        Capability::Battery => tag::BATTERY,
        Capability::Firmware => tag::FIRMWARE,
        Capability::NoiseMode => tag::NOISE_MODE,
        Capability::AncLevel => tag::ANC_LEVEL,
        Capability::TransparencyLevel => tag::TRANSPARENCY_LEVEL,
        Capability::EqPreset => tag::EQ,
        Capability::GameMode => tag::GAME_MODE,
        Capability::Multipoint | Capability::AudioMode => tag::AUDIO_MODE,
        Capability::TouchEnabled => tag::TOUCH_SWITCH,
        Capability::TouchActions => tag::KEYS,
        Capability::EarDetection => tag::EAR_DETECTION,
        Capability::PromptVolume => tag::PROMPT_VOLUME,
        Capability::PromptLanguage => tag::EAR_LANGUAGE,
        Capability::FindDevice => {
            return Err(EncodeError::NoEncoding("find device has no status query"));
        }
        _ => return Err(EncodeError::NoEncoding("capability has no F8 query")),
    })
}

pub(super) fn query(
    model: &'static ModelSpec,
    capabilities: &[Capability],
) -> Result<Vec<Frame>, EncodeError> {
    let mut tags: Vec<u8> = Vec::with_capacity(capabilities.len());
    for &capability in capabilities {
        offered(model, capability)?;
        let t = query_tag(capability)?;
        if !tags.contains(&t) {
            tags.push(t);
        }
    }
    Ok(tags.into_iter().map(query_frame).collect())
}
