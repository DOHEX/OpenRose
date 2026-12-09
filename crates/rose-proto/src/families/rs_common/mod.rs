//! RS Common (legacy) codec: BudsFree i, SWIFT, Cambrian, Cambrian S,
//! OpenFeel, OpenFun, SportFeel, OpenLink (and the generic `RS_COMMON`
//! debug configuration).
//!
//! Wire format (sources: `docs/families/rs-common.md`,
//! `analysis/rs_common_sender_commands.json`, `analysis/rs_common_receiver_layouts.json`
//! in the research repository; every conclusion is static analysis, no model
//! has been exercised on hardware):
//!
//! ```text
//! TX  FF SS LL BODY AA     SS = 00 (BudsFree init frame: 05), LL = len(BODY), no checksum
//! RX  ?? SS LL TAG VALUE.. AA     head byte unchecked (SportFeel: DD)
//! ```
//!
//! RoseLink's receiver (3.8.7 `RsCommonReceiver.process`) has no framing: it
//! hex-encodes each notification and reads fixed *character* offsets (tag =
//! `[6,8)`, first value nibble = `[9,10)`, battery bytes = `[8,10)`/`[10,12)`/
//! `[12,14)`, key actions = single characters `11,15,19,31,35,39`) without
//! checking the head byte, sequence, length or `AA`. Those offsets correspond
//! to the byte layout above (`TAG` is byte 3, `VALUE` starts at byte 4). The
//! layout was confirmed on SportFeel (issue #17: `LL` counts the tag, a
//! trailing `AA` follows, head byte `DD`).
//!
//! Frames are reassembled across [`Codec::feed`] calls so byte-stream
//! transports (RFCOMM/SPP) work identically to GATT notifications; see [`rx`]
//! for how bytes that do not frame are still read. Every [`Event::Unknown`] /
//! [`Event::Malformed`] keeps the raw bytes; [`Codec::reset`] clears the
//! reassembly buffer.
//!
//! Value mapping (app value ↔ wire byte):
//! * noise mode: ANC 1, normal 2, transparency 3, wind 4, on write and report.
//! * EQ: wire 00 = HIFI/BALANCE (app 1), wire 01 = POP/BASS (app 0), wire 02 =
//!   ROCK (app 2), both directions.
//! * audio mode: app value = wire byte, except OpenFeel's "multi-device" (app 7)
//!   which is wire 04, the same byte as the multipoint switch.
//! * touch actions, levels, prompt volume, gain: app value = wire byte.

mod rx;
#[cfg(test)]
mod tests;

use crate::{
    Capability, Codec, Command, EncodeError, Event, FindTarget, Frame, Gesture, InitStep,
    ModelSpec, NoiseMode, PromptLanguage, Side, TouchSlot, Transport,
};

pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    Box::new(RsCommonCodec { model, rx: rx::Reassembler::default() })
}

const START: u8 = 0xFF;
const END: u8 = 0xAA;

const SERVICE: &str = "000000fe-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "000000f1-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "000000f2-0000-1000-8000-00805f9b34fb";
/// RoseLink's default `gapAfterMs`.
const WRITE_GAP_MS: u32 = 100;
/// `Duration(microseconds: 500000)` between Cambrian's two `getInfo` sends.
const CAMBRIAN_RESEND_MS: u32 = 500;

/// First BODY byte of a query: `FA <id>...`.
const QUERY: u8 = 0xFA;
/// IDs queried by `RsCommonSender.getInfo`, in wire order. `12` is queried but
/// RoseLink never handles a reply tagged `12`.
const GET_INFO_IDS: [u8; 14] =
    [0x01, 0x07, 0x08, 0x09, 0x0C, 0x0D, 0x0E, 0x12, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x33];
/// BudsFree's extra init frame. `SS = 05` is hard-coded in RoseLink's
/// `BudsfreeDeviceConfig.sendInitCommands` and is the only non-zero sequence
/// byte seen anywhere in the family.
const BUDSFREE_EXTRA_INIT: [u8; 12] =
    [0xFF, 0x05, 0x08, 0xFA, 0x2A, 0x09, 0x0C, 0x0E, 0x07, 0x01, 0x2B, 0xAA];

/// Command bytes (first BODY byte) of the setters, from RoseLink 3.8.7
/// `RsCommonSender`. Blutter prints Dart Smi constants tagged (`r16 = 92` is
/// `0x2E`); every byte here is the untagged value.
mod cmd {
    pub const TOUCH_KEY: u8 = 0x01;
    /// Touch switch: `00` on / `01` off.
    pub const TOUCH: u8 = 0x07;
    /// Ear detection: `00` on / `01` off.
    pub const EAR_DETECTION: u8 = 0x08;
    pub const NOISE_MODE: u8 = 0x09;
    /// Game mode: `01` on / `00` off.
    pub const GAME: u8 = 0x0E;
    pub const EQ: u8 = 0x2A;
    /// Audio codec *and* multipoint (`04`).
    pub const AUDIO: u8 = 0x2B;
    pub const ANC_LEVEL: u8 = 0x2C;
    pub const TRANS_LEVEL: u8 = 0x2D;
    pub const PROMPT_VOLUME: u8 = 0x2E;
    /// Prompt language (`00` Chinese / `01` English) and find device
    /// (`01..04`) share the byte in RoseLink's sender.
    pub const LANGUAGE: u8 = 0x2F;
    pub const FIND: u8 = 0x2F;
    /// `33 01` on / `33 00` off (setSpatialAudioSwitchOn/Off).
    pub const SPATIAL_AUDIO: u8 = 0x33;
    /// Setter and query ID of OpenLink's gain level (`45 00..02`).
    pub const GAIN_LEVEL: u8 = 0x45;
}

/// App value RoseLink uses for OpenFeel's "multi-device" audio entry.
const AUDIO_MULTI_DEVICE_APP: u8 = 7;
/// Wire value of multipoint on / "multi-device".
const AUDIO_MULTIPOINT_WIRE: u8 = 4;

/// EQ app value ↔ wire byte. The mapping is its own inverse.
const EQ_SWAP: [u8; 3] = [1, 0, 2];

struct RsCommonCodec {
    model: &'static ModelSpec,
    rx: rx::Reassembler,
}

/// A setter BODY: at most command + slot + value.
struct Body {
    bytes: [u8; 3],
    len: usize,
}

impl Body {
    fn two(command: u8, value: u8) -> Self {
        Self { bytes: [command, value, 0], len: 2 }
    }

    fn three(command: u8, a: u8, b: u8) -> Self {
        Self { bytes: [command, a, b], len: 3 }
    }

    fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

fn frame(seq: u8, body: &[u8]) -> Frame {
    debug_assert!(body.len() <= usize::from(u8::MAX));
    let mut out = Vec::with_capacity(body.len() + 4);
    out.push(START);
    out.push(seq);
    out.push(body.len() as u8);
    out.extend_from_slice(body);
    out.push(END);
    out
}

fn query_frame(ids: &[u8]) -> Frame {
    let mut body = Vec::with_capacity(ids.len() + 1);
    body.push(QUERY);
    body.extend_from_slice(ids);
    frame(0, &body)
}

impl RsCommonCodec {
    fn require(&self, capability: Capability) -> Result<(), EncodeError> {
        if self.model.has(capability) { Ok(()) } else { Err(EncodeError::NotOffered(capability)) }
    }

    fn body(&self, command: &Command) -> Result<Body, EncodeError> {
        let m = self.model;
        match command {
            Command::SetNoiseMode(mode) => {
                self.require(Capability::NoiseMode)?;
                if !m.noise_modes.contains(mode) {
                    return Err(EncodeError::InvalidValue("noise mode not offered by model"));
                }
                let wire = match mode {
                    NoiseMode::Anc => 0x01,
                    NoiseMode::Normal => 0x02,
                    NoiseMode::Transparency => 0x03,
                    NoiseMode::Wind => 0x04,
                    NoiseMode::AutoAnc | NoiseMode::DeepAnc | NoiseMode::DynamicAnc => {
                        return Err(EncodeError::InvalidValue(
                            "noise mode does not exist in RS Common",
                        ));
                    }
                };
                Ok(Body::two(cmd::NOISE_MODE, wire))
            }
            Command::SetAncLevel(level) => {
                self.require(Capability::AncLevel)?;
                level_body(cmd::ANC_LEVEL, *level, m.anc_levels, "ANC level")
            }
            Command::SetTransparencyLevel(level) => {
                self.require(Capability::TransparencyLevel)?;
                level_body(cmd::TRANS_LEVEL, *level, m.transparency_levels, "transparency level")
            }
            Command::SetAncCycle(_) => {
                self.require(Capability::AncCycle)?;
                Err(EncodeError::NoEncoding("ANC cycle (not part of RS Common)"))
            }
            Command::SetEqPreset(preset) => {
                self.require(Capability::EqPreset)?;
                if !m.eq_presets.iter().any(|o| o.value == *preset) {
                    return Err(EncodeError::InvalidValue("EQ preset not offered by model"));
                }
                match EQ_SWAP.get(usize::from(*preset)) {
                    Some(wire) => Ok(Body::two(cmd::EQ, *wire)),
                    None => Err(EncodeError::InvalidValue("EQ preset has no RS Common wire value")),
                }
            }
            Command::SetCustomEq(_) => {
                self.require(Capability::CustomEq)?;
                Err(EncodeError::NoEncoding("custom EQ (not part of RS Common)"))
            }
            Command::SetBassBoost(_) => {
                self.require(Capability::BassBoost)?;
                Err(EncodeError::NoEncoding("bass boost (not part of RS Common)"))
            }
            Command::SetGameMode(on) => {
                self.require(Capability::GameMode)?;
                Ok(Body::two(cmd::GAME, u8::from(*on)))
            }
            Command::SetMultipoint(on) => {
                self.require(Capability::Multipoint)?;
                // There is no separate "off" frame: RoseLink's setConnectMulOff is
                // setAudioAacSbc, so turning multipoint off also selects AAC/SBC.
                let wire = if *on { AUDIO_MULTIPOINT_WIRE } else { 0 };
                Ok(Body::two(cmd::AUDIO, wire))
            }
            Command::SetAudioMode(mode) => {
                self.require(Capability::AudioMode)?;
                if !m.audio_modes.iter().any(|o| o.value == *mode) {
                    return Err(EncodeError::InvalidValue("audio mode not offered by model"));
                }
                match *mode {
                    AUDIO_MULTI_DEVICE_APP => Ok(Body::two(cmd::AUDIO, AUDIO_MULTIPOINT_WIRE)),
                    0..=3 => Ok(Body::two(cmd::AUDIO, *mode)),
                    _ => Err(EncodeError::InvalidValue("audio mode has no RS Common wire value")),
                }
            }
            Command::SetTouchEnabled(on) => {
                self.require(Capability::TouchEnabled)?;
                Ok(Body::two(cmd::TOUCH, u8::from(!*on)))
            }
            Command::SetTouchAction { slot, action } => {
                self.require(Capability::TouchActions)?;
                self.touch_body(*slot, *action)
            }
            Command::SetEarDetection(on) => {
                self.require(Capability::EarDetection)?;
                Ok(Body::two(cmd::EAR_DETECTION, u8::from(!*on)))
            }
            Command::SetPromptVolume(level) => {
                self.require(Capability::PromptVolume)?;
                level_body(cmd::PROMPT_VOLUME, *level, m.prompt_volume_levels, "prompt volume")
            }
            Command::SetPromptLanguage(language) => {
                self.require(Capability::PromptLanguage)?;
                let wire = match language {
                    PromptLanguage::Chinese => 0x00,
                    PromptLanguage::English => 0x01,
                };
                Ok(Body::two(cmd::LANGUAGE, wire))
            }
            Command::FindDevice(target) => {
                self.require(Capability::FindDevice)?;
                // RoseLink's Cambrian S find widget only starts the whole device (03)
                // and stops it (04).
                if m.id == "CAMBRIAN_S" && matches!(target, FindTarget::Left | FindTarget::Right) {
                    return Err(EncodeError::InvalidValue(
                        "Cambrian S finds the whole device only",
                    ));
                }
                let wire = match target {
                    FindTarget::Left => 0x01,
                    FindTarget::Right => 0x02,
                    FindTarget::Both => 0x03,
                    FindTarget::Stop => 0x04,
                };
                Ok(Body::two(cmd::FIND, wire))
            }
            Command::SetGainLevel(level) => {
                self.require(Capability::GainLevel)?;
                // RoseLink's setGainLevel sends nothing outside 0..=2.
                if *level > 2 {
                    return Err(EncodeError::InvalidValue("gain level (0..=2)"));
                }
                Ok(Body::two(cmd::GAIN_LEVEL, *level))
            }
            Command::SetHearingProtection(_) => {
                self.require(Capability::HearingProtection)?;
                Err(EncodeError::NoEncoding("hearing protection (not part of RS Common)"))
            }
            Command::SetHideSearch(_) => {
                self.require(Capability::HideSearch)?;
                Err(EncodeError::NoEncoding("hide search (not part of RS Common)"))
            }
            Command::SetSpatialAudio(on) => {
                self.require(Capability::SpatialAudio)?;
                Ok(Body::two(cmd::SPATIAL_AUDIO, u8::from(*on)))
            }
            Command::SetSpatialMode(_) | Command::SetSpatialContent(_) => {
                self.require(Capability::SpatialAudio)?;
                Err(EncodeError::NoEncoding("spatial mode/content (RS Common only has the switch)"))
            }
            Command::SetEarAdaptive(_) => {
                self.require(Capability::EarAdaptive)?;
                Err(EncodeError::NoEncoding("ear adaptive (not part of RS Common)"))
            }
            Command::SetTapEnabled(_) | Command::SetTapAction { .. } => {
                self.require(Capability::TapControl)?;
                Err(EncodeError::NoEncoding("tap control (not part of RS Common)"))
            }
            Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
                self.require(Capability::IndependentMic)?;
                Err(EncodeError::NoEncoding("independent mic (not part of RS Common)"))
            }
            Command::SyncTime(_) => {
                self.require(Capability::TimeSync)?;
                Err(EncodeError::NoEncoding("time sync (not part of RS Common)"))
            }
        }
    }

    /// `01 <slot> 0<action>`: left single/double/triple/long = 01/02/03/04,
    /// right = 11/12/13/14. RoseLink interpolates the action as a decimal
    /// string behind a literal `0`, so only 0..=9 keeps the frame well-formed.
    fn touch_body(&self, slot: TouchSlot, action: u8) -> Result<Body, EncodeError> {
        let m = self.model;
        if !m.touch_slots.contains(&slot) {
            return Err(EncodeError::InvalidValue("touch slot not offered by model"));
        }
        if !m.touch_actions.iter().any(|o| o.value == action) {
            return Err(EncodeError::InvalidValue("touch action not offered by model"));
        }
        if action > 9 {
            return Err(EncodeError::InvalidValue("touch action needs more than one digit"));
        }
        let base = match slot.side {
            Side::Left => 0x01,
            Side::Right => 0x11,
        };
        let offset = match slot.gesture {
            Gesture::Single => 0,
            Gesture::Double => 1,
            Gesture::Triple => 2,
            Gesture::Long => 3,
        };
        Ok(Body::three(cmd::TOUCH_KEY, base + offset, action))
    }

    /// Query ID that makes the device report `capability`.
    fn query_id(&self, capability: Capability) -> Result<u8, EncodeError> {
        self.require(capability)?;
        match capability {
            Capability::Battery => Ok(0x0C),
            Capability::Firmware => Ok(0x0D),
            Capability::NoiseMode => Ok(0x09),
            Capability::AncLevel => Ok(0x2C),
            Capability::TransparencyLevel => Ok(0x2D),
            Capability::EqPreset => Ok(0x2A),
            Capability::GameMode => Ok(0x0E),
            Capability::Multipoint | Capability::AudioMode => Ok(0x2B),
            Capability::TouchEnabled => Ok(0x07),
            Capability::TouchActions => Ok(0x01),
            Capability::EarDetection => Ok(0x08),
            Capability::PromptVolume => Ok(0x2E),
            Capability::SpatialAudio => Ok(0x33),
            Capability::GainLevel => Ok(cmd::GAIN_LEVEL),
            Capability::PromptLanguage => Ok(0x31),
            Capability::FindDevice => Err(EncodeError::NoEncoding("find device has no readback")),
            Capability::AncCycle
            | Capability::CustomEq
            | Capability::BassBoost
            | Capability::HearingProtection
            | Capability::HideSearch
            | Capability::EarAdaptive
            | Capability::TapControl
            | Capability::IndependentMic
            | Capability::TimeSync => {
                Err(EncodeError::NoEncoding("capability has no RS Common query"))
            }
        }
    }
}

/// `<command> <level>` for the 1..=5 level setters. The wire byte is the UI
/// level (RoseLink's sender takes 1..=5 and returns no frame outside it).
fn level_body(
    command: u8,
    level: u8,
    allowed: &[u8],
    what: &'static str,
) -> Result<Body, EncodeError> {
    if !allowed.contains(&level) || !(1..=5).contains(&level) {
        return Err(EncodeError::InvalidValue(what));
    }
    Ok(Body::two(command, level))
}

impl Codec for RsCommonCodec {
    fn model(&self) -> &'static ModelSpec {
        self.model
    }

    fn transport(&self) -> Transport {
        Transport {
            service: SERVICE,
            write: WRITE,
            notify: NOTIFY,
            write_gap_ms: WRITE_GAP_MS,
            // BudsFree, SWIFT, OpenFeel and the generic config set
            // `sppSupport="false"` (some still carry a UUID); only models that
            // allow SPP expose it.
            spp_uuid: if self.model.spp_allowed { self.model.spp_uuid } else { None },
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        let get_info = || InitStep { frame: query_frame(&GET_INFO_IDS), delay_ms: 0 };
        match self.model.id {
            "BUDSFREE" => {
                vec![get_info(), InitStep { frame: BUDSFREE_EXTRA_INIT.to_vec(), delay_ms: 0 }]
            }
            "CAMBRIAN" | "CAMBRIAN_S" => vec![
                get_info(),
                InitStep { frame: query_frame(&GET_INFO_IDS), delay_ms: CAMBRIAN_RESEND_MS },
            ],
            "OPENFREE" => {
                vec![get_info(), InitStep { frame: query_frame(&[cmd::AUDIO]), delay_ms: 0 }]
            }
            // `OpenlinkDeviceConfig.sendInitCommands`: getInfo, then getGainLevel.
            "OPENLINK" => {
                vec![get_info(), InitStep { frame: query_frame(&[cmd::GAIN_LEVEL]), delay_ms: 0 }]
            }
            _ => vec![get_info()],
        }
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        let body = self.body(command)?;
        Ok(vec![frame(0, body.as_slice())])
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut ids: Vec<u8> = Vec::with_capacity(capabilities.len());
        for capability in capabilities {
            let id = self.query_id(*capability)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![query_frame(&ids)])
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        self.rx.feed(self.model, chunk)
    }

    fn reset(&mut self) {
        self.rx.clear();
    }
}
