//! RS Common V2 codec (`RsCommonV2Sender` / `RsCommonV2Receiver`).
//!
//! Spec: `docs/families/rs-common-v2.md` in the research repository.
//!
//! * TX frame: `FF SS LL BODY CC AA`. `SS` starts at 0 and advances by one per
//!   frame, wrapping at 256; `LL = len(BODY)`; `CC = sum(FF SS LL BODY) & 0xFF`.
//! * RX frame: `DD HH [L T V…]… CS AA`, see [`rx`].
//! * Handshake: one `FA` query listing the field IDs of the model's panel
//!   (`ModelSpec::init_query_ids`); models without a list (Magician) use the
//!   29-ID RoseLink 3.8.0 `getInfo` list.
//!
//! Semantic values (see the crate docs):
//! * EQ presets use the RoseLink app value (`POP=0, HIFI=1, ROCK=2, LIGHT=3,
//!   custom=4, EAP=6`, first-angel game EQ `0xA0..`). The wire value differs
//!   for 0/1 only: `POP→01`, `HIFI→00`.
//! * Bass boost levels are the 1-based segments RoseLink draws (wire is
//!   `level - 1`); the offered levels come from `ModelSpec::bass_boost_levels`.
//! * ANC/transparency levels, prompt volume, gain (0..2) and hearing
//!   protection (0..6) are passed to the wire unchanged, as RoseLink does.
//! * Audio modes are the `DeviceAudioType` values, identical to the `2B`
//!   parameter. Touch actions are the `IntValueModel` values, passed through.
//! * Battery `charging` is always `None`: bit 7 of the left/right bytes means
//!   "in case" and its meaning for the case byte is unknown; it stays visible
//!   in [`BatteryCell::raw`].

mod rx;
#[cfg(test)]
mod tests;
mod wire;

use crate::{
    Capability, Codec, Command, EncodeError, Event, FindTarget, Frame, Gesture, InitExtra,
    InitStep, LocalTime, ModelSpec, PromptLanguage, Transport,
};
use wire::field;

const SERVICE: &str = "000000fe-0000-1000-8000-00805f9b34fb";
const WRITE_CHAR: &str = "000000f1-0000-1000-8000-00805f9b34fb";
const NOTIFY_CHAR: &str = "000000f2-0000-1000-8000-00805f9b34fb";
const WRITE_GAP_MS: u32 = 100;

pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    Box::new(RsCommonV2::new(model))
}

struct RsCommonV2 {
    model: &'static ModelSpec,
    seq: u8,
    rx: rx::Reassembler,
}

impl RsCommonV2 {
    fn new(model: &'static ModelSpec) -> Self {
        Self { model, seq: 0, rx: rx::Reassembler::default() }
    }

    /// Packs bodies into consecutive frames, consuming one sequence number each.
    fn pack(&mut self, bodies: &[Vec<u8>]) -> Vec<Frame> {
        bodies
            .iter()
            .map(|body| {
                let frame = wire::tx_frame(self.seq, body);
                self.seq = self.seq.wrapping_add(1);
                frame
            })
            .collect()
    }

    /// Returns `command`'s BODYs. No state is touched.
    fn bodies(command: &Command) -> Result<Vec<Vec<u8>>, EncodeError> {
        let one = |body: Vec<u8>| Ok(vec![body]);
        match command {
            Command::SetNoiseMode(mode) => {
                one(vec![field::NOISE_MODE, wire::noise_mode_wire(*mode)])
            }
            Command::SetAncLevel(level) => {
                check_level(1..=5, *level, "ANC level")?;
                one(vec![field::ANC_LEVEL, *level])
            }
            Command::SetTransparencyLevel(level) => {
                check_level(1..=5, *level, "transparency level")?;
                one(vec![field::TRANSPARENCY_LEVEL, *level])
            }
            Command::SetAncCycle(modes) => {
                let mut flags = [0u8; 4];
                for mode in modes {
                    let Some(slot) = wire::ANC_CYCLE_ORDER.iter().position(|m| m == mode) else {
                        return Err(EncodeError::InvalidValue("mode cannot join the ANC cycle"));
                    };
                    flags[slot] = 1;
                }
                one([&[field::ANC_CYCLE][..], &flags].concat())
            }
            Command::SetEqPreset(value) => match wire::eq_preset_wire(*value) {
                Some(preset) => one(vec![field::EQ, preset]),
                None if *value == 5 => Err(EncodeError::NoEncoding(
                    "EQ preset 5 (bass boost) is selected together with its level; use SetBassBoost",
                )),
                None => Err(EncodeError::NoEncoding("EQ preset has no known wire value")),
            },
            Command::SetCustomEq(gains) => {
                if gains.len() != 10 {
                    return Err(EncodeError::InvalidValue("custom EQ needs exactly 10 bands"));
                }
                let mut body = vec![field::CUSTOM_EQ];
                for g in gains {
                    if !(-6..=6).contains(g) {
                        return Err(EncodeError::InvalidValue("custom EQ gain outside -6..=6 dB"));
                    }
                    body.push(wire::eq_gain_wire(*g));
                }
                Ok(vec![vec![field::EQ, wire::EQ_CUSTOM], body])
            }
            Command::SetBassBoost(level) => {
                if *level == 0 {
                    return Err(EncodeError::InvalidValue("bass boost level"));
                }
                one(vec![field::EQ, wire::EQ_BASS_BOOST, level - 1])
            }
            Command::SetGameMode(on) => one(vec![field::GAME_MODE, u8::from(*on)]),
            Command::SetMultipoint(on) => one(vec![field::MULTIPOINT, u8::from(*on)]),
            Command::SetAudioMode(value) => one(vec![field::AUDIO_MODE, *value]),
            Command::SetTouchEnabled(on) => one(vec![field::TOUCH_ENABLED, u8::from(!*on)]),
            Command::SetEarDetection(on) => one(vec![field::EAR_DETECTION, u8::from(!*on)]),
            Command::SetTouchAction { slot, action } => {
                one(vec![field::TOUCH_ACTIONS, wire::touch_slot_id(*slot), *action])
            }
            Command::SetPromptVolume(level) => {
                check_level(0..=5, *level, "prompt volume")?;
                one(vec![field::PROMPT_VOLUME, *level])
            }
            Command::SetPromptLanguage(language) => one(vec![
                field::PROMPT_LANGUAGE,
                match language {
                    PromptLanguage::Chinese => 0,
                    PromptLanguage::English => 1,
                },
            ]),
            Command::FindDevice(target) => {
                let value = match target {
                    FindTarget::Left => 1,
                    FindTarget::Right => 2,
                    FindTarget::Both => 3,
                    FindTarget::Stop => 4,
                };
                one(vec![field::FIND_DEVICE, value])
            }
            Command::SetGainLevel(level) => {
                if *level > 2 {
                    return Err(EncodeError::InvalidValue("gain level (0..=2)"));
                }
                one(vec![field::GAIN_LEVEL, *level])
            }
            Command::SetHearingProtection(level) => {
                if *level > 6 {
                    return Err(EncodeError::InvalidValue("hearing protection (0..=6)"));
                }
                one(vec![field::HEARING_PROTECTION, *level])
            }
            Command::SetHideSearch(_) => {
                Err(EncodeError::NoEncoding("hide search is not part of RS Common V2"))
            }
            Command::SetSpatialAudio(on) => one(vec![field::SPATIAL_AUDIO, u8::from(*on)]),
            Command::SetSpatialMode(mode) => {
                one(vec![field::SPATIAL_MODE, wire::spatial_mode_wire(*mode)])
            }
            Command::SetSpatialContent(content) => {
                one(vec![field::SPATIAL_CONTENT, wire::spatial_content_wire(*content)])
            }
            Command::SetEarAdaptive(on) => one(vec![field::EAR_ADAPTIVE, u8::from(*on)]),
            Command::SetTapEnabled(on) => one(vec![field::TAP_ENABLED, u8::from(*on)]),
            Command::SetTapAction { slot, action } => {
                if !matches!(slot.gesture, Gesture::Double | Gesture::Triple) {
                    return Err(EncodeError::InvalidValue("tap supports double and triple only"));
                }
                one(vec![field::TAP_ACTIONS, wire::touch_slot_id(*slot), *action])
            }
            Command::SetIndependentMicActive(on) => {
                one(vec![field::INDEPENDENT_MIC, wire::MIC_ACTIVE, u8::from(*on)])
            }
            Command::SetIndependentMicMode(on) => {
                one(vec![field::INDEPENDENT_MIC, wire::MIC_MODE, u8::from(*on)])
            }
            Command::SyncTime(time) => one(time_body(time)?),
        }
    }
}

impl Codec for RsCommonV2 {
    fn model(&self) -> &'static ModelSpec {
        self.model
    }

    fn transport(&self) -> Transport {
        Transport {
            service: SERVICE,
            write: WRITE_CHAR,
            notify: NOTIFY_CHAR,
            write_gap_ms: WRITE_GAP_MS,
            spp_uuid: if self.model.spp_allowed { self.model.spp_uuid } else { None },
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        let body = wire::query_body(wire::info_ids(self.model));
        let mut steps: Vec<InitStep> = self
            .pack(std::slice::from_ref(&body))
            .into_iter()
            .map(|frame| InitStep { frame, delay_ms: 0 })
            .collect();
        if let InitExtra::Resend { ms } = self.model.init_extra {
            steps.extend(
                self.pack(&[body]).into_iter().map(|frame| InitStep { frame, delay_ms: ms }),
            );
        }
        steps
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        let bodies = Self::bodies(command)?;
        Ok(self.pack(&bodies))
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut ids: Vec<u8> = Vec::new();
        for &capability in capabilities {
            let field_ids = wire::query_ids(capability);
            if field_ids.is_empty() {
                return Err(EncodeError::NoEncoding("capability has no queryable field"));
            }
            for &id in field_ids {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        if ids.is_empty() {
            return Err(EncodeError::NoEncoding("nothing to query"));
        }
        Ok(self.pack(&[wire::query_body(&ids)]))
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        self.rx.feed(self.model, chunk)
    }

    fn reset(&mut self) {
        self.seq = 0;
        self.rx.clear();
    }
}

/// `35 <century> <yy> <month> <day> <hour> <minute> <second>`, plain binary
/// values (2026-11-20 09:05:08 → `35 14 1a 0b 14 09 05 08`).
fn time_body(t: &LocalTime) -> Result<Vec<u8>, EncodeError> {
    let century = t.year / 100;
    let valid = century <= 0xff
        && (1..=12).contains(&t.month)
        && (1..=31).contains(&t.day)
        && t.hour < 24
        && t.minute < 60
        && t.second < 60;
    if !valid {
        return Err(EncodeError::InvalidValue("local time out of range"));
    }
    let mut body = vec![field::TIME_SYNC];
    body.extend_from_slice(&[
        century as u8,
        (t.year % 100) as u8,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
    ]);
    Ok(body)
}

fn check_level(
    range: std::ops::RangeInclusive<u8>,
    level: u8,
    what: &'static str,
) -> Result<(), EncodeError> {
    if range.contains(&level) { Ok(()) } else { Err(EncodeError::InvalidValue(what)) }
}
