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
#[cfg(feature = "sim")]
pub(crate) mod sim;
#[cfg(test)]
mod tests;
mod wire;

use wire::key;

use crate::{
    Capability, Codec, Command, EncodeError, Event, Frame, InitExtra, InitStep, ModelSpec,
    TouchSlot, Transport,
};

pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    Box::new(RsCommonCodec { model, rx: rx::Reassembler::default() })
}

const SERVICE: &str = "000000fe-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "000000f1-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "000000f2-0000-1000-8000-00805f9b34fb";
/// RoseLink's default `gapAfterMs`.
const WRITE_GAP_MS: u32 = 100;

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

fn body(command: &Command) -> Result<Body, EncodeError> {
    match command {
        Command::SetNoiseMode(mode) => match wire::noise_wire(*mode) {
            Some(value) => Ok(Body::two(key::NOISE_MODE, value)),
            None => Err(EncodeError::InvalidValue("noise mode does not exist in RS Common")),
        },
        Command::SetAncLevel(level) => level_body(key::ANC_LEVEL, *level, "ANC level"),
        Command::SetTransparencyLevel(level) => {
            level_body(key::TRANS_LEVEL, *level, "transparency level")
        }
        Command::SetAncCycle(_) => {
            Err(EncodeError::NoEncoding("ANC cycle (not part of RS Common)"))
        }
        Command::SetEqPreset(preset) => match wire::eq_wire(*preset) {
            Some(value) => Ok(Body::two(key::EQ, value)),
            None => Err(EncodeError::InvalidValue("EQ preset has no RS Common wire value")),
        },
        Command::SetCustomEq(_) => {
            Err(EncodeError::NoEncoding("custom EQ (not part of RS Common)"))
        }
        Command::SetBassBoost(_) => {
            Err(EncodeError::NoEncoding("bass boost (not part of RS Common)"))
        }
        Command::SetGameMode(on) => Ok(Body::two(key::GAME, wire::switch_wire(key::GAME, *on))),
        Command::SetMultipoint(on) => {
            let value = if *on { wire::AUDIO_MULTIPOINT_WIRE } else { 0 };
            Ok(Body::two(key::AUDIO, value))
        }
        Command::SetAudioMode(mode) => match wire::audio_wire(*mode) {
            Some(value) => Ok(Body::two(key::AUDIO, value)),
            None => Err(EncodeError::InvalidValue("audio mode has no RS Common wire value")),
        },
        Command::SetTouchEnabled(on) => {
            Ok(Body::two(key::TOUCH, wire::switch_wire(key::TOUCH, *on)))
        }
        Command::SetTouchAction { slot, action } => touch_body(*slot, *action),
        Command::SetEarDetection(on) => {
            Ok(Body::two(key::EAR_DETECTION, wire::switch_wire(key::EAR_DETECTION, *on)))
        }
        Command::SetPromptVolume(level) => level_body(key::PROMPT_VOLUME, *level, "prompt volume"),
        Command::SetPromptLanguage(language) => {
            Ok(Body::two(key::LANGUAGE, wire::language_wire(*language)))
        }
        Command::FindDevice(target) => Ok(Body::two(key::FIND, wire::find_wire(*target))),
        Command::SetGainLevel(level) => {
            if *level > 2 {
                return Err(EncodeError::InvalidValue("gain level (0..=2)"));
            }
            Ok(Body::two(key::GAIN_LEVEL, *level))
        }
        Command::SetHearingProtection(_) => {
            Err(EncodeError::NoEncoding("hearing protection (not part of RS Common)"))
        }
        Command::SetHideSearch(_) => {
            Err(EncodeError::NoEncoding("hide search (not part of RS Common)"))
        }
        Command::SetSpatialAudio(on) => {
            Ok(Body::two(key::SPATIAL_AUDIO, wire::switch_wire(key::SPATIAL_AUDIO, *on)))
        }
        Command::SetSpatialMode(_) | Command::SetSpatialContent(_) => {
            Err(EncodeError::NoEncoding("spatial mode/content (RS Common only has the switch)"))
        }
        Command::SetEarAdaptive(_) => {
            Err(EncodeError::NoEncoding("ear adaptive (not part of RS Common)"))
        }
        Command::SetTapEnabled(_) | Command::SetTapAction { .. } => {
            Err(EncodeError::NoEncoding("tap control (not part of RS Common)"))
        }
        Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
            Err(EncodeError::NoEncoding("independent mic (not part of RS Common)"))
        }
        Command::SyncTime(_) => Err(EncodeError::NoEncoding("time sync (not part of RS Common)")),
    }
}

/// `01 <slot> 0<action>`. RoseLink interpolates the action as a decimal
/// string behind a literal `0`, so only 0..=9 keeps the frame well-formed.
fn touch_body(slot: TouchSlot, action: u8) -> Result<Body, EncodeError> {
    if action > 9 {
        return Err(EncodeError::InvalidValue("touch action needs more than one digit"));
    }
    Ok(Body::three(key::KEYS, wire::touch_slot_key(slot), action))
}

/// Query ID that makes the device report `capability`.
fn query_id(capability: Capability) -> Result<u8, EncodeError> {
    if capability == Capability::FindDevice {
        return Err(EncodeError::NoEncoding("find device has no readback"));
    }
    wire::report_key(capability).ok_or(EncodeError::NoEncoding("capability has no RS Common query"))
}

/// `<command> <level>` for the 1..=5 level setters. The wire byte is the UI
/// level (RoseLink's sender takes 1..=5 and returns no frame outside it).
fn level_body(command: u8, level: u8, what: &'static str) -> Result<Body, EncodeError> {
    if !(1..=5).contains(&level) {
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
            spp_uuid: if self.model.spp_allowed { self.model.spp_uuid } else { None },
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        let get_info = InitStep { frame: wire::query_frame(&wire::GET_INFO_IDS), delay_ms: 0 };
        let extra = match self.model.init_extra {
            InitExtra::None => return vec![get_info],
            InitExtra::Resend { ms } => {
                InitStep { frame: wire::query_frame(&wire::GET_INFO_IDS), delay_ms: ms }
            }
            InitExtra::Query(ids) => InitStep { frame: wire::query_frame(ids), delay_ms: 0 },
            InitExtra::Frame(frame) => InitStep { frame: frame.to_vec(), delay_ms: 0 },
        };
        vec![get_info, extra]
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        Ok(vec![wire::host_frame(0, body(command)?.as_slice())])
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut ids: Vec<u8> = Vec::with_capacity(capabilities.len());
        for capability in capabilities {
            let id = query_id(*capability)?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![wire::query_frame(&ids)])
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        self.rx.feed(self.model, chunk)
    }

    fn reset(&mut self) {
        self.rx.clear();
    }
}
