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

use crate::{
    Capability, Codec, Command, EncodeError, Event, FindTarget, Frame, Gesture, InitStep,
    LocalTime, ModelSpec, NoiseMode, PromptLanguage, Side, SpatialContent, SpatialMode, Transport,
};

const SERVICE: &str = "000000fe-0000-1000-8000-00805f9b34fb";
const WRITE_CHAR: &str = "000000f1-0000-1000-8000-00805f9b34fb";
const NOTIFY_CHAR: &str = "000000f2-0000-1000-8000-00805f9b34fb";
const WRITE_GAP_MS: u32 = 100;
/// `Rs1DeviceConfig.sendInitCommands` (RoseLink 3.8.7): `getInfo`, then the same
/// `getInfo` again after a 500 ms `Future.delayed`.
const RS1_RESEND_MS: u32 = 500;

/// `getInfo` of RoseLink 3.8.0: used when the model has no per-panel list.
const LEGACY_INFO_IDS: [u8; 29] = [
    0x01, 0x07, 0x08, 0x09, 0x0c, 0x0d, 0x0e, 0x12, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x31, 0x32,
    0x33, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3f, 0x45, 0x46, 0x49,
];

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

    fn require(&self, capability: Capability) -> Result<(), EncodeError> {
        if self.model.has(capability) { Ok(()) } else { Err(EncodeError::NotOffered(capability)) }
    }

    /// Packs bodies into consecutive frames, consuming one sequence number each.
    fn pack(&mut self, bodies: &[Vec<u8>]) -> Vec<Frame> {
        bodies
            .iter()
            .map(|body| {
                let frame = pack(self.seq, body);
                self.seq = self.seq.wrapping_add(1);
                frame
            })
            .collect()
    }

    /// Validates `command` and returns its BODYs. No state is touched.
    fn bodies(&self, command: &Command) -> Result<Vec<Vec<u8>>, EncodeError> {
        let m = self.model;
        let one = |body: Vec<u8>| Ok(vec![body]);
        match command {
            Command::SetNoiseMode(mode) => {
                self.require(Capability::NoiseMode)?;
                if !m.noise_modes.contains(mode) {
                    return Err(EncodeError::InvalidValue("noise mode not offered by model"));
                }
                one(vec![0x09, noise_mode_wire(*mode)])
            }
            Command::SetAncLevel(level) => {
                self.require(Capability::AncLevel)?;
                check_level(m.anc_levels, 1..=5, *level, "ANC level")?;
                one(vec![0x2c, *level])
            }
            Command::SetTransparencyLevel(level) => {
                self.require(Capability::TransparencyLevel)?;
                check_level(m.transparency_levels, 1..=5, *level, "transparency level")?;
                one(vec![0x2d, *level])
            }
            Command::SetAncCycle(modes) => {
                self.require(Capability::AncCycle)?;
                // Wire order: ANC, wind, normal, transparency.
                let mut flags = [0u8; 4];
                for mode in modes {
                    let slot = match mode {
                        NoiseMode::Anc => 0,
                        NoiseMode::Wind => 1,
                        NoiseMode::Normal => 2,
                        NoiseMode::Transparency => 3,
                        _ => {
                            return Err(EncodeError::InvalidValue(
                                "mode cannot join the ANC cycle",
                            ));
                        }
                    };
                    if !m.noise_modes.is_empty() && !m.noise_modes.contains(mode) {
                        return Err(EncodeError::InvalidValue("noise mode not offered by model"));
                    }
                    flags[slot] = 1;
                }
                one([&[0x36][..], &flags].concat())
            }
            Command::SetEqPreset(value) => {
                self.require(Capability::EqPreset)?;
                if !m.eq_presets.iter().any(|o| o.value == *value) {
                    return Err(EncodeError::InvalidValue("EQ preset not offered by model"));
                }
                match eq_preset_wire(*value) {
                    Some(wire) => one(vec![0x2a, wire]),
                    None if *value == 5 => Err(EncodeError::NoEncoding(
                        "EQ preset 5 (bass boost) is selected together with its level; use SetBassBoost",
                    )),
                    None => Err(EncodeError::NoEncoding("EQ preset has no known wire value")),
                }
            }
            Command::SetCustomEq(gains) => {
                self.require(Capability::CustomEq)?;
                if gains.len() != 10 {
                    return Err(EncodeError::InvalidValue("custom EQ needs exactly 10 bands"));
                }
                let mut body = vec![0x3e];
                for g in gains {
                    if !(-6..=6).contains(g) {
                        return Err(EncodeError::InvalidValue("custom EQ gain outside -6..=6 dB"));
                    }
                    // Sign-magnitude: bit 7 = negative.
                    body.push(g.unsigned_abs() | if *g < 0 { 0x80 } else { 0 });
                }
                // Select "custom" first, then send the curve (two writes).
                Ok(vec![vec![0x2a, 0x04], body])
            }
            Command::SetBassBoost(level) => {
                if m.bass_boost_levels.is_empty() {
                    return Err(EncodeError::NotOffered(Capability::BassBoost));
                }
                if !m.bass_boost_levels.contains(level) || *level == 0 {
                    return Err(EncodeError::InvalidValue("bass boost level"));
                }
                one(vec![0x2a, 0x05, level - 1])
            }
            Command::SetGameMode(on) => {
                self.require(Capability::GameMode)?;
                one(vec![0x0e, u8::from(*on)])
            }
            Command::SetMultipoint(on) => {
                self.require(Capability::Multipoint)?;
                one(vec![0x32, u8::from(*on)])
            }
            Command::SetAudioMode(value) => {
                self.require(Capability::AudioMode)?;
                if !m.audio_modes.iter().any(|o| o.value == *value) {
                    return Err(EncodeError::InvalidValue("audio mode not offered by model"));
                }
                one(vec![0x2b, *value])
            }
            // Polarity: touch and ear detection are 00 = on.
            Command::SetTouchEnabled(on) => {
                self.require(Capability::TouchEnabled)?;
                one(vec![0x07, u8::from(!*on)])
            }
            Command::SetEarDetection(on) => {
                self.require(Capability::EarDetection)?;
                one(vec![0x08, u8::from(!*on)])
            }
            Command::SetTouchAction { slot, action } => {
                self.require(Capability::TouchActions)?;
                if !m.touch_slots.contains(slot) {
                    return Err(EncodeError::InvalidValue("touch slot not offered by model"));
                }
                if !m.touch_actions.iter().any(|o| o.value == *action) {
                    return Err(EncodeError::InvalidValue("touch action not offered by model"));
                }
                let base = match slot.side {
                    Side::Left => 0x00,
                    Side::Right => 0x10,
                };
                let gesture = match slot.gesture {
                    Gesture::Single => 1,
                    Gesture::Double => 2,
                    Gesture::Triple => 3,
                    Gesture::Long => 4,
                };
                one(vec![0x01, base + gesture, *action])
            }
            Command::SetPromptVolume(level) => {
                self.require(Capability::PromptVolume)?;
                check_level(m.prompt_volume_levels, 0..=5, *level, "prompt volume")?;
                one(vec![0x2e, *level])
            }
            Command::SetPromptLanguage(language) => {
                self.require(Capability::PromptLanguage)?;
                one(vec![
                    0x31,
                    match language {
                        PromptLanguage::Chinese => 0,
                        PromptLanguage::English => 1,
                    },
                ])
            }
            Command::FindDevice(target) => {
                self.require(Capability::FindDevice)?;
                let wire = match target {
                    FindTarget::Left | FindTarget::Right if m.single_battery => {
                        return Err(EncodeError::InvalidValue(
                            "single-unit model has no per-side find",
                        ));
                    }
                    FindTarget::Left => 1,
                    FindTarget::Right => 2,
                    FindTarget::Both => 3,
                    FindTarget::Stop => 4,
                };
                one(vec![0x2f, wire])
            }
            Command::SetGainLevel(level) => {
                self.require(Capability::GainLevel)?;
                if *level > 2 {
                    return Err(EncodeError::InvalidValue("gain level (0..=2)"));
                }
                one(vec![0x45, *level])
            }
            Command::SetHearingProtection(level) => {
                self.require(Capability::HearingProtection)?;
                if *level > 6 {
                    return Err(EncodeError::InvalidValue("hearing protection (0..=6)"));
                }
                one(vec![0x46, *level])
            }
            Command::SetHideSearch(_) => {
                self.require(Capability::HideSearch)?;
                Err(EncodeError::NoEncoding("hide search is not part of RS Common V2"))
            }
            Command::SetSpatialAudio(on) => {
                self.require(Capability::SpatialAudio)?;
                one(vec![0x33, u8::from(*on)])
            }
            Command::SetSpatialMode(mode) => {
                self.require(Capability::SpatialAudio)?;
                one(vec![
                    0x38,
                    match mode {
                        SpatialMode::Off => 0,
                        SpatialMode::HeadTracking => 1,
                        SpatialMode::Fixed => 2,
                    },
                ])
            }
            Command::SetSpatialContent(content) => {
                self.require(Capability::SpatialAudio)?;
                one(vec![
                    0x3d,
                    match content {
                        SpatialContent::Tv => 0,
                        SpatialContent::Music => 1,
                        SpatialContent::Movie => 2,
                        SpatialContent::Game => 3,
                    },
                ])
            }
            Command::SetEarAdaptive(on) => {
                self.require(Capability::EarAdaptive)?;
                one(vec![0x3a, u8::from(*on)])
            }
            Command::SetTapEnabled(on) => {
                self.require(Capability::TapControl)?;
                one(vec![0x3b, u8::from(*on)])
            }
            Command::SetTapAction { slot, action } => {
                self.require(Capability::TapControl)?;
                // Only double and triple tap exist: left 02/03, right 12/13.
                let gesture = match slot.gesture {
                    Gesture::Double => 2,
                    Gesture::Triple => 3,
                    _ => {
                        return Err(EncodeError::InvalidValue(
                            "tap supports double and triple only",
                        ));
                    }
                };
                if !m.touch_actions.iter().any(|o| o.value == *action) {
                    return Err(EncodeError::InvalidValue("tap action not offered by model"));
                }
                let base = match slot.side {
                    Side::Left => 0x00,
                    Side::Right => 0x10,
                };
                one(vec![0x3c, base + gesture, *action])
            }
            // Activation and mode are separate writes; RoseLink makes the user
            // activate before changing the mode.
            Command::SetIndependentMicActive(on) => {
                self.require(Capability::IndependentMic)?;
                one(vec![0x49, 0x00, u8::from(*on)])
            }
            Command::SetIndependentMicMode(on) => {
                self.require(Capability::IndependentMic)?;
                one(vec![0x49, 0x01, u8::from(*on)])
            }
            Command::SyncTime(time) => {
                self.require(Capability::TimeSync)?;
                one(time_body(time)?)
            }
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
        let ids: &[u8] = if self.model.init_query_ids.is_empty() {
            &LEGACY_INFO_IDS
        } else {
            self.model.init_query_ids
        };
        let body = [&[0xfa][..], ids].concat();
        // Models with `Capability::TimeSync` (Astro X) also get the host time
        // after getInfo; that is `Command::SyncTime`, sent by the session.
        let mut steps: Vec<InitStep> = self
            .pack(std::slice::from_ref(&body))
            .into_iter()
            .map(|frame| InitStep { frame, delay_ms: 0 })
            .collect();
        if self.model.id == "RS1" {
            steps.extend(
                self.pack(&[body])
                    .into_iter()
                    .map(|frame| InitStep { frame, delay_ms: RS1_RESEND_MS }),
            );
        }
        steps
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        let bodies = self.bodies(command)?;
        Ok(self.pack(&bodies))
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut ids: Vec<u8> = Vec::new();
        for &capability in capabilities {
            // Every V2 panel reads battery and firmware; the registry need not list them.
            if !matches!(capability, Capability::Battery | Capability::Firmware) {
                self.require(capability)?;
            }
            let field_ids = query_ids(capability);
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
        Ok(self.pack(&[[&[0xfa][..], &ids].concat()]))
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
    Ok(vec![0x35, century as u8, (t.year % 100) as u8, t.month, t.day, t.hour, t.minute, t.second])
}

/// `FF SS LL BODY CC AA`. `body` must be 1..=255 bytes.
fn pack(seq: u8, body: &[u8]) -> Frame {
    debug_assert!((1..=255).contains(&body.len()));
    let mut frame = Vec::with_capacity(body.len() + 5);
    frame.extend_from_slice(&[0xff, seq, body.len() as u8]);
    frame.extend_from_slice(body);
    frame.push(frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)));
    frame.push(0xaa);
    frame
}

fn check_level(
    offered: &[u8],
    fallback: std::ops::RangeInclusive<u8>,
    level: u8,
    what: &'static str,
) -> Result<(), EncodeError> {
    let ok = if offered.is_empty() { fallback.contains(&level) } else { offered.contains(&level) };
    if ok { Ok(()) } else { Err(EncodeError::InvalidValue(what)) }
}

fn noise_mode_wire(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Anc => 1,
        NoiseMode::Normal => 2,
        NoiseMode::Transparency => 3,
        NoiseMode::Wind => 4,
        NoiseMode::AutoAnc => 5,
        NoiseMode::DeepAnc => 6,
        NoiseMode::DynamicAnc => 7,
    }
}

/// App EQ value → `2A` wire value. The two lists agree except that 0 (POP) and
/// 1 (HIFI) are swapped. 5 (bass boost) has no standalone wire value.
fn eq_preset_wire(value: u8) -> Option<u8> {
    match value {
        0 => Some(1),
        1 => Some(0),
        2 | 3 | 4 | 6 | 0xa0..=0xa4 => Some(value),
        _ => None,
    }
}

/// `FA` field IDs RoseLink's panels read for a capability
/// (`3.8.6-model-delta.md`, `widget_model.dart` queryCommands).
fn query_ids(capability: Capability) -> &'static [u8] {
    match capability {
        Capability::Battery => &[0x0c],
        Capability::Firmware => &[0x0d],
        Capability::NoiseMode => &[0x09],
        Capability::AncLevel => &[0x2c],
        Capability::TransparencyLevel => &[0x2d],
        Capability::AncCycle => &[0x36],
        Capability::EqPreset | Capability::BassBoost => &[0x2a],
        Capability::CustomEq => &[0x3e],
        Capability::GameMode => &[0x0e],
        Capability::Multipoint => &[0x32],
        Capability::AudioMode => &[0x2b],
        Capability::TouchEnabled => &[0x07],
        Capability::TouchActions => &[0x01],
        Capability::EarDetection => &[0x08],
        Capability::PromptVolume => &[0x2e],
        Capability::PromptLanguage => &[0x31],
        Capability::FindDevice => &[0x2f],
        Capability::GainLevel => &[0x45],
        Capability::HearingProtection => &[0x46],
        // `33` is the switch panel's query (`DeviceSpatialSwitchPanelItemWidgetModel`).
        Capability::SpatialAudio => &[0x33, 0x38, 0x3d],
        Capability::EarAdaptive => &[0x3a],
        Capability::TapControl => &[0x3b, 0x3c],
        Capability::IndependentMic => &[0x49],
        Capability::HideSearch | Capability::TimeSync => &[],
    }
}
