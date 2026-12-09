//! ZT family codec: EarFree-i3 (`Zt219Sender`), EarFeel-i5 (`Zt229Sender`) and
//! HeadFeel (`Zt231Sender`).
//!
//! Wire format (research: `rose_reverse/docs/families/zt.md`):
//!
//! * TX: `08 EE 00 00 00 | group | op | total length LE16 | payload | sum8`;
//!   the length includes the checksum byte, the checksum is the low 8 bits of
//!   the sum of every preceding byte.
//! * RX: `09 FF 00 00 01 | group | op | total length LE16 | payload | sum8`.
//!   Frames are reassembled across [`Codec::feed`] calls so byte-stream
//!   transports (RFCOMM/SPP) work identically to GATT notifications. The i5
//!   also emits a 10-byte empty `06 02` report whose length field says 14
//!   while byte 9 holds a valid sum8; the framer accepts that quirk.
//!
//! Semantic values: enumerations are RoseLink app values (EQ, audio, touch
//! action values equal the wire value except HeadFeel `ldacLhdc` = 8 on the
//! wire `03`); levels are UI values (ANC/transparency 1/3/5, prompt volume
//! 1..5, HeadFeel gain 0..2).
//!
//! Model quirks switch on [`ModelSpec::id`]: `EARFREE_I3`, `EARFREE_I5`,
//! `HEADFREE`.

use crate::{
    BatteryCell, Capability, Codec, Command, EncodeError, Event, FindTarget, Frame, Gesture,
    InitStep, ModelSpec, NoiseMode, Side, TouchSlot, Transport,
};

const SERVICE: &str = "011bf5da-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "00007777-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "00008888-0000-1000-8000-00805f9b34fb";
/// RoseLink's shared send queue gap (`ConnectManager.write`, non-OHOS).
const WRITE_GAP_MS: u32 = 100;
const RX_HEAD: [u8; 2] = [0x09, 0xFF];
/// Upper bound for an unfinished frame. Real frames are a few dozen bytes.
const MAX_BUFFER: usize = 4096;

/// Models of the family; each one has its own Sender class and quirks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    I3,
    I5,
    HeadFeel,
}

impl Variant {
    fn of(model: &ModelSpec) -> Self {
        match model.id {
            "EARFREE_I3" => Self::I3,
            "EARFREE_I5" => Self::I5,
            "HEADFREE" => Self::HeadFeel,
            other => panic!("ZT codec built for unknown model id {other:?}"),
        }
    }
}

/// Builds the codec for a ZT-family model.
///
/// Panics if `model.id` is not one of `EARFREE_I3`, `EARFREE_I5`, `HEADFREE`:
/// the registry assigns the family, so a mismatch is a registry bug.
pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    Box::new(ZtCodec { model, variant: Variant::of(model), buf: Vec::new() })
}

struct ZtCodec {
    model: &'static ModelSpec,
    variant: Variant,
    buf: Vec<u8>,
}

// ---------------------------------------------------------------- framing

fn frame(group: u8, op: u8, payload: &[u8]) -> Frame {
    let total = 10 + payload.len();
    let mut f = Vec::with_capacity(total);
    f.extend_from_slice(&[0x08, 0xEE, 0x00, 0x00, 0x00, group, op]);
    f.extend_from_slice(&(total as u16).to_le_bytes());
    f.extend_from_slice(payload);
    let sum = f.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    f.push(sum);
    f
}

fn query_frame(group: u8, op: u8) -> Frame {
    frame(group, op, &[])
}

/// `getInfo` … in the order of each model's `sendInitCommands`.
fn init_queries(variant: Variant) -> &'static [(u8, u8)] {
    match variant {
        // zt.md "初始化和读取" / earfeel-i5-protocol.md (13, live-verified).
        Variant::I5 => &[
            (0x01, 0x01), // getInfo
            (0x06, 0x02), // getAnc
            (0x02, 0x01), // getEq
            (0x06, 0x03), // getGameMode
            (0x08, 0x01), // getAudioLdac
            (0x0D, 0x01), // getVersion
            (0x04, 0x01), // getKey
            (0x0A, 0x01), // getTouch
            (0x06, 0x05), // getAncList
            (0x0C, 0x01), // getEarDetection
            (0x06, 0x07), // getAncLevel
            (0x06, 0x04), // getAncTransLevel
            (0x0E, 0x03), // getDingLevel
        ],
        // earfree-i3-protocol.md (8).
        Variant::I3 => &[
            (0x01, 0x01), // getInfo
            (0x06, 0x02), // getAnc
            (0x02, 0x01), // getEq
            (0x06, 0x03), // getGameMode
            (0x08, 0x01), // getAudioLdac
            (0x04, 0x01), // getKey
            (0x0A, 0x01), // getTouch
            (0x0B, 0x01), // getHideSearch
        ],
        // headfeel-protocol.md (17); level and prompt-volume queries per RoseLink
        // 3.8.7 `Zt231Sender` (`getAncTransLevel` 06 07, `getDingLevel` 0E 06).
        Variant::HeadFeel => &[
            (0x01, 0x01), // getInfo
            (0x06, 0x02), // getAnc
            (0x02, 0x01), // getEq
            (0x02, 0x02), // getCustomEq
            (0x02, 0x03), // getGainLevel
            (0x06, 0x03), // getGameMode
            (0x08, 0x01), // getAudioLdac
            (0x0D, 0x01), // getVersion
            (0x04, 0x01), // getKey
            (0x0A, 0x01), // getTouch
            (0x01, 0x03), // getBattery
            (0x08, 0x01), // getLoseLoss (same frame as getAudioLdac)
            (0x08, 0x02), // getConnectMul
            (0x08, 0x03), // getMulDeviceNameList
            (0x06, 0x07), // getAncTransLevel
            (0x0E, 0x06), // getDingLevel
            (0x06, 0x05), // getAncList
        ],
    }
}

// --------------------------------------------------------------- encoding

/// ZT writes use `00` for "on" and `01` for "off" almost everywhere.
fn on_zero(on: bool) -> u8 {
    if on { 0 } else { 1 }
}

impl ZtCodec {
    fn need(&self, capability: Capability) -> Result<(), EncodeError> {
        if self.model.has(capability) { Ok(()) } else { Err(EncodeError::NotOffered(capability)) }
    }

    fn noise_payload(&self, mode: NoiseMode) -> Result<Vec<u8>, EncodeError> {
        const BAD: EncodeError = EncodeError::InvalidValue("noise mode has no ZT encoding");
        if !self.model.noise_modes.contains(&mode) {
            return Err(EncodeError::InvalidValue("noise mode not offered by model"));
        }
        // i3 (Zt219Sender) uses a 3-byte payload and its wind method is only an
        // alias of normal, so wind is not encodable there.
        Ok(match (self.variant, mode) {
            (Variant::I3, NoiseMode::Anc) => vec![1, 0, 0],
            (Variant::I3, NoiseMode::Transparency) => vec![0, 1, 0],
            (Variant::I3, NoiseMode::Normal) => vec![0, 0, 1],
            (Variant::I3, _) => return Err(BAD),
            (_, NoiseMode::Anc) => vec![1, 0, 0, 0],
            (_, NoiseMode::Normal) => vec![0, 1, 0, 0],
            (_, NoiseMode::Wind) => vec![0, 0, 1, 0],
            (_, NoiseMode::Transparency) => vec![0, 0, 0, 1],
            _ => return Err(BAD),
        })
    }

    /// UI level 1/3/5 to wire: i5 `00/01/02`; HeadFeel (base `ZtSender`)
    /// `01/02/03`.
    fn level_wire(&self, level: u8, offered: &[u8]) -> Result<u8, EncodeError> {
        let index = match level {
            1 => 0,
            3 => 1,
            5 => 2,
            _ => return Err(EncodeError::InvalidValue("level must be 1, 3 or 5")),
        };
        if !offered.contains(&level) {
            return Err(EncodeError::InvalidValue("level not offered by model"));
        }
        Ok(match self.variant {
            Variant::HeadFeel => index + 1,
            _ => index,
        })
    }

    fn set_level(
        &self,
        capability: Capability,
        offered: &[u8],
        op: u8,
        level: u8,
    ) -> Result<Vec<Frame>, EncodeError> {
        self.need(capability)?;
        if self.variant == Variant::I3 {
            return Err(EncodeError::NoEncoding("i3 has no ANC/transparency level command"));
        }
        let wire = self.level_wire(level, offered)?;
        Ok(vec![frame(0x06, op, &[wire])])
    }

    fn audio_wire(&self, value: u8) -> Result<u8, EncodeError> {
        let offered = self.model.audio_modes.iter().any(|o| o.value == value);
        if !offered {
            return Err(EncodeError::InvalidValue("audio mode not offered by model"));
        }
        match (self.variant, value) {
            (_, 0 | 1) => Ok(value),
            // HeadFeel only: LHDC `02`; the app value of LDAC+LHDC is 8, the
            // wire value of `setAudioLdacLhdc` is `03`.
            (Variant::HeadFeel, 2) => Ok(2),
            (Variant::HeadFeel, 8) => Ok(3),
            _ => Err(EncodeError::InvalidValue("audio mode has no ZT encoding")),
        }
    }

    fn touch_payload(&self, slot: TouchSlot, action: u8) -> Result<[u8; 3], EncodeError> {
        if !self.model.touch_slots.contains(&slot) {
            return Err(EncodeError::InvalidValue("touch slot not offered by model"));
        }
        if action > 7 || !self.model.touch_actions.iter().any(|o| o.value == action) {
            return Err(EncodeError::InvalidValue("touch action not offered by model"));
        }
        let side = match slot.side {
            Side::Left => 0,
            Side::Right => 1,
        };
        let gesture = match slot.gesture {
            Gesture::Single => 0,
            Gesture::Double => 1,
            Gesture::Triple => 2,
            Gesture::Long => 3,
        };
        Ok([side, gesture, action])
    }

    fn cycle_payload(&self, modes: &[NoiseMode]) -> Result<[u8; 4], EncodeError> {
        // Wire order: normal, transparency, wind, ANC.
        let order = [NoiseMode::Normal, NoiseMode::Transparency, NoiseMode::Wind, NoiseMode::Anc];
        for mode in modes {
            if !order.contains(mode) || !self.model.noise_modes.contains(mode) {
                return Err(EncodeError::InvalidValue("cycle mode not offered by model"));
            }
        }
        Ok(order.map(|m| u8::from(modes.contains(&m))))
    }

    fn find_frame(&self, target: FindTarget) -> Frame {
        // RoseLink 3.8.7 `ZtSender.setFindDeviceLeft/Right` send `0E 82` on the
        // i5 class only; HeadFeel (and i3) use `0E 02`, like HeadFeel's stop.
        let op = if self.variant == Variant::I5 { 0x82 } else { 0x02 };
        match target {
            // setFindDeviceBoth calls setFindDeviceLeft in the app.
            FindTarget::Left | FindTarget::Both => frame(0x0E, op, &[0, 1]),
            FindTarget::Right => frame(0x0E, op, &[1, 1]),
            FindTarget::Stop => match self.variant {
                Variant::HeadFeel => frame(0x0E, 0x02, &[3, 0]),
                _ => frame(0x0E, 0x82, &[3, 0]),
            },
        }
    }

    fn encode_command(&self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        let m = self.model;
        match command {
            Command::SetNoiseMode(mode) => {
                self.need(Capability::NoiseMode)?;
                Ok(vec![frame(0x06, 0x82, &self.noise_payload(*mode)?)])
            }
            Command::SetAncLevel(level) => {
                self.set_level(Capability::AncLevel, m.anc_levels, 0x87, *level)
            }
            Command::SetTransparencyLevel(level) => {
                self.set_level(Capability::TransparencyLevel, m.transparency_levels, 0x84, *level)
            }
            Command::SetAncCycle(modes) => {
                self.need(Capability::AncCycle)?;
                if self.variant == Variant::I3 {
                    return Err(EncodeError::NoEncoding("i3 has no ANC cycle list"));
                }
                Ok(vec![frame(0x06, 0x85, &self.cycle_payload(modes)?)])
            }
            Command::SetEqPreset(value) => {
                self.need(Capability::EqPreset)?;
                if *value > 3 || !m.eq_presets.iter().any(|o| o.value == *value) {
                    return Err(EncodeError::InvalidValue("EQ preset not offered by model"));
                }
                Ok(vec![frame(0x02, 0x81, &[*value])])
            }
            Command::SetCustomEq(gains) => {
                self.need(Capability::CustomEq)?;
                if self.variant != Variant::HeadFeel {
                    return Err(EncodeError::NoEncoding("only HeadFeel has a custom EQ"));
                }
                if gains.len() != 10 || gains.iter().any(|g| !(-6..=6).contains(g)) {
                    return Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"));
                }
                // Negative gains: sign bit 0x80 | magnitude. RoseLink's custom
                // EQ pages always send `setEqCustom` (`02 81 03`) before the
                // data frame.
                let data: Vec<u8> = gains
                    .iter()
                    .map(|g| if *g < 0 { 0x80 | g.unsigned_abs() } else { *g as u8 })
                    .collect();
                Ok(vec![frame(0x02, 0x81, &[3]), frame(0x02, 0x82, &data)])
            }
            Command::SetBassBoost(_) => {
                self.need(Capability::BassBoost)?;
                Err(EncodeError::NoEncoding("ZT has no bass boost command"))
            }
            Command::SetGameMode(on) => {
                self.need(Capability::GameMode)?;
                Ok(vec![frame(0x06, 0x83, &[on_zero(*on)])])
            }
            Command::SetMultipoint(on) => {
                self.need(Capability::Multipoint)?;
                Ok(vec![match self.variant {
                    // Coupled with the audio mode: on = AAC/SBC, off = LDAC.
                    Variant::I3 | Variant::I5 => frame(0x08, 0x81, &[on_zero(*on)]),
                    Variant::HeadFeel => frame(0x08, 0x82, &[u8::from(*on)]),
                }])
            }
            Command::SetAudioMode(value) => {
                self.need(Capability::AudioMode)?;
                Ok(vec![frame(0x08, 0x81, &[self.audio_wire(*value)?])])
            }
            Command::SetTouchEnabled(on) => {
                self.need(Capability::TouchEnabled)?;
                Ok(vec![frame(0x0A, 0x81, &[on_zero(*on)])])
            }
            Command::SetTouchAction { slot, action } => {
                self.need(Capability::TouchActions)?;
                Ok(vec![frame(0x04, 0x81, &self.touch_payload(*slot, *action)?)])
            }
            Command::SetEarDetection(on) => {
                self.need(Capability::EarDetection)?;
                Ok(vec![frame(0x0C, 0x81, &[on_zero(*on)])])
            }
            Command::SetPromptVolume(level) => {
                self.need(Capability::PromptVolume)?;
                if self.variant == Variant::I3 {
                    return Err(EncodeError::NoEncoding("i3 has no prompt volume command"));
                }
                if !(1..=5).contains(level) || !m.prompt_volume_levels.contains(level) {
                    return Err(EncodeError::InvalidValue("prompt volume not offered by model"));
                }
                Ok(vec![match self.variant {
                    // i5: `0E 83`, UI - 1; HeadFeel: `0E 03`, UI as is.
                    Variant::HeadFeel => frame(0x0E, 0x03, &[*level]),
                    _ => frame(0x0E, 0x83, &[level - 1]),
                }])
            }
            Command::SetPromptLanguage(_) => {
                self.need(Capability::PromptLanguage)?;
                Err(EncodeError::NoEncoding("ZT prompt language is only switched through OTA"))
            }
            Command::FindDevice(target) => {
                self.need(Capability::FindDevice)?;
                if self.variant == Variant::I3 {
                    return Err(EncodeError::NoEncoding("i3 has no find command"));
                }
                Ok(vec![self.find_frame(*target)])
            }
            Command::SetGainLevel(level) => {
                self.need(Capability::GainLevel)?;
                if self.variant != Variant::HeadFeel {
                    return Err(EncodeError::NoEncoding("only HeadFeel has a gain command"));
                }
                if *level > 2 {
                    return Err(EncodeError::InvalidValue("gain level must be 0..=2"));
                }
                Ok(vec![frame(0x02, 0x83, &[level + 1])])
            }
            Command::SetHearingProtection(_) => {
                self.need(Capability::HearingProtection)?;
                Err(EncodeError::NoEncoding("ZT has no hearing protection command"))
            }
            Command::SetHideSearch(on) => {
                self.need(Capability::HideSearch)?;
                if self.variant != Variant::I3 {
                    return Err(EncodeError::NoEncoding("only i3 has hide search"));
                }
                Ok(vec![frame(0x0B, 0x81, &[u8::from(*on)])])
            }
            Command::SetSpatialAudio(_)
            | Command::SetSpatialMode(_)
            | Command::SetSpatialContent(_) => {
                self.need(Capability::SpatialAudio)?;
                Err(EncodeError::NoEncoding("ZT has no spatial audio command"))
            }
            Command::SetEarAdaptive(_) => {
                self.need(Capability::EarAdaptive)?;
                Err(EncodeError::NoEncoding("ZT has no ear adaptive command"))
            }
            Command::SetTapEnabled(_) | Command::SetTapAction { .. } => {
                self.need(Capability::TapControl)?;
                Err(EncodeError::NoEncoding("ZT has no tap control command"))
            }
            Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
                self.need(Capability::IndependentMic)?;
                Err(EncodeError::NoEncoding("ZT has no independent mic command"))
            }
            Command::SyncTime(_) => {
                self.need(Capability::TimeSync)?;
                Err(EncodeError::NoEncoding("ZT has no time sync command"))
            }
        }
    }

    fn query_one(&self, capability: Capability) -> Result<Frame, EncodeError> {
        let hf = self.variant == Variant::HeadFeel;
        let (group, op) = match capability {
            Capability::Battery => {
                if hf {
                    (0x01, 0x03)
                } else {
                    (0x01, 0x01)
                }
            }
            Capability::Firmware => (0x0D, 0x01),
            Capability::NoiseMode => (0x06, 0x02),
            // HeadFeel's `getAncTransLevel` reports both levels in one `06 07`.
            Capability::AncLevel => (0x06, 0x07),
            Capability::TransparencyLevel => {
                if hf {
                    (0x06, 0x07)
                } else {
                    (0x06, 0x04)
                }
            }
            Capability::AncCycle => (0x06, 0x05),
            Capability::EqPreset => (0x02, 0x01),
            Capability::CustomEq if hf => (0x02, 0x02),
            Capability::GameMode => (0x06, 0x03),
            // i3/i5: the parent `getConnectMul` is `getAudioLdac`.
            Capability::Multipoint => {
                if hf {
                    (0x08, 0x02)
                } else {
                    (0x08, 0x01)
                }
            }
            Capability::AudioMode => (0x08, 0x01),
            Capability::TouchEnabled => (0x0A, 0x01),
            Capability::TouchActions => (0x04, 0x01),
            Capability::EarDetection => (0x0C, 0x01),
            Capability::PromptVolume => {
                if hf {
                    (0x0E, 0x06)
                } else {
                    (0x0E, 0x03)
                }
            }
            Capability::GainLevel if hf => (0x02, 0x03),
            Capability::HideSearch if self.variant == Variant::I3 => (0x0B, 0x01),
            Capability::FindDevice => {
                return Err(EncodeError::NoEncoding("find reports through 0e02 only, no query"));
            }
            _ => return Err(EncodeError::NoEncoding("no ZT query for this capability")),
        };
        Ok(query_frame(group, op))
    }
}

// --------------------------------------------------------------- decoding

fn unknown(raw: &[u8]) -> Event {
    Event::Unknown { key: raw[5..7].to_vec(), raw: raw.to_vec() }
}

fn unknown_one(raw: &[u8]) -> Vec<Event> {
    vec![unknown(raw)]
}

/// A complete 10-byte report with no payload: 10 bytes with a valid sum8 at
/// byte 9. Seen on the i5 (fw 125): after a setter the device answers with the
/// setter's own group/op (`02 81`, `06 83`; length field 10), and after a
/// noise-mode change it also sends an empty `06 02` next to the full one (its
/// length field says 14, so the field is not trusted here). Setter keys (op
/// bit 7 set) are acknowledgements; other empty reports are kept as unknown
/// rather than flagged as truncated.
fn sum8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b))
}

fn header_only(raw: &[u8]) -> Option<Event> {
    if raw.len() != 10 {
        return None;
    }
    if sum8(&raw[..9]) != raw[9] {
        return None;
    }
    Some(if raw[6] & 0x80 != 0 {
        Event::Acknowledged { key: raw[5..7].to_vec() }
    } else {
        unknown(raw)
    })
}

/// Length of a complete ZT RX frame at the start of `buf`, if present.
fn frame_len(buf: &[u8]) -> Option<usize> {
    if buf.len() < 10 || !buf.starts_with(&RX_HEAD) {
        return None;
    }
    let declared = usize::from(u16::from_le_bytes([buf[7], buf[8]]));
    if (10..=MAX_BUFFER).contains(&declared)
        && buf.len() >= declared
        && sum8(&buf[..declared - 1]) == buf[declared - 1]
    {
        return Some(declared);
    }
    // 10-byte empty report whose length field disagrees (e.g. i5 empty `06 02`
    // with length 14): accept when the chunk ends at byte 10 or the next frame
    // starts right after it.
    if sum8(&buf[..9]) == buf[9] && (buf.len() == 10 || buf[10..].starts_with(&RX_HEAD)) {
        return Some(10);
    }
    None
}

fn decode_frame(variant: Variant, raw: &[u8]) -> Vec<Event> {
    if let Some(event) = header_only(raw) {
        return vec![event];
    }
    match route(variant, raw[5], raw[6]) {
        None => unknown_one(raw),
        Some((min_len, _)) if raw.len() < min_len => {
            vec![Event::Malformed {
                raw: raw.to_vec(),
                reason: "shorter than the fields this tag reads",
            }]
        }
        Some((_, handler)) => handler(variant, raw),
    }
}

fn percent(raw: u8) -> Option<u8> {
    (1..=100).contains(&raw).then_some(raw)
}

/// `0101` (i3/i5): left byte 11, right byte 12, charging flags 13/14, case
/// byte 15 (`FF` = no case data).
fn battery_lrc(_: Variant, raw: &[u8]) -> Vec<Event> {
    let cell = |value: u8, charging: Option<bool>| BatteryCell {
        raw: value,
        percent: percent(value),
        charging,
        in_case: None,
    };
    vec![Event::Battery {
        left: Some(cell(raw[11], Some(raw[13] != 0))),
        right: Some(cell(raw[12], Some(raw[14] != 0))),
        case: (raw[15] != 0xFF).then(|| cell(raw[15], None)),
    }]
}

/// `0103` (HeadFeel): one battery in payload byte 0, reported in the case slot.
fn battery_single(_: Variant, raw: &[u8]) -> Vec<Event> {
    vec![Event::Battery {
        left: None,
        right: None,
        case: Some(BatteryCell {
            raw: raw[9],
            percent: percent(raw[9]),
            charging: None,
            in_case: None,
        }),
    }]
}

/// `0d01`: low nibbles of bytes 9..=11, rendered as concatenated decimals.
fn firmware(_: Variant, raw: &[u8]) -> Vec<Event> {
    let parts: Vec<u8> = raw[9..12].iter().map(|b| b & 0x0F).collect();
    let display = parts.iter().map(|p| p.to_string()).collect();
    vec![Event::Firmware { raw: parts, display }]
}

fn eq_preset(_: Variant, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        n @ 0..=3 => vec![Event::EqPreset(n)],
        _ => unknown_one(raw),
    }
}

/// `0202` (HeadFeel): ten sign-magnitude gain bytes at 9..=18.
fn custom_eq(_: Variant, raw: &[u8]) -> Vec<Event> {
    let gains = raw[9..19]
        .iter()
        .map(|b| if b & 0x80 != 0 { -((b & 0x7F) as i8) } else { (b & 0x7F) as i8 })
        .collect();
    vec![Event::CustomEq(gains)]
}

/// `0203` (HeadFeel): wire 1..=3 is UI 0..=2.
fn gain_level(_: Variant, raw: &[u8]) -> Vec<Event> {
    match raw[9] {
        n @ 1..=3 => vec![Event::GainLevel(n - 1)],
        _ => unknown_one(raw),
    }
}

/// `0401`: bytes 9..=16, low nibbles: left single/double/triple/long, then
/// right. A nibble above 7 is not an action: the valid slots are reported and
/// the whole record is kept as [`Event::Unknown`].
fn touch_actions(_: Variant, raw: &[u8]) -> Vec<Event> {
    const GESTURES: [Gesture; 4] =
        [Gesture::Single, Gesture::Double, Gesture::Triple, Gesture::Long];
    let mut slots = Vec::with_capacity(8);
    let mut bad = false;
    for (i, byte) in raw[9..17].iter().enumerate() {
        let side = if i < 4 { Side::Left } else { Side::Right };
        match byte & 0x0F {
            action @ 0..=7 => slots.push((TouchSlot { side, gesture: GESTURES[i % 4] }, action)),
            _ => bad = true,
        }
    }
    let mut events = Vec::new();
    if !slots.is_empty() {
        events.push(Event::TouchActions(slots));
    }
    if bad {
        events.push(unknown(raw));
    }
    events
}

/// `0602`: exact match of everything from byte 9 on (5-byte tails).
fn noise_mode(_: Variant, raw: &[u8]) -> Vec<Event> {
    let mode = match &raw[9..] {
        [1, 0, 0, 0, 0x20] => NoiseMode::Anc,
        [0, 1, 0, 0, 0x20] => NoiseMode::Normal,
        [0, 0, 1, 0, 0x20] => NoiseMode::Wind,
        [0, 0, 0, 1, 0x20] => NoiseMode::Transparency,
        [2, 0, 0, 0, 0x21] => NoiseMode::AutoAnc,
        _ => return unknown_one(raw),
    };
    vec![Event::NoiseMode(mode)]
}

/// `0` = on, `1` = off (game mode, touch, ear detection). `None` for others.
fn on_when_zero(nibble: u8) -> Option<bool> {
    match nibble {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

fn game_mode(_: Variant, raw: &[u8]) -> Vec<Event> {
    on_when_zero(raw[9] & 0x0F).map_or_else(|| unknown_one(raw), |on| vec![Event::GameMode(on)])
}

fn touch_enabled(_: Variant, raw: &[u8]) -> Vec<Event> {
    on_when_zero(raw[9] & 0x0F).map_or_else(|| unknown_one(raw), |on| vec![Event::TouchEnabled(on)])
}

fn ear_detection(_: Variant, raw: &[u8]) -> Vec<Event> {
    on_when_zero(raw[9] & 0x0F).map_or_else(|| unknown_one(raw), |on| vec![Event::EarDetection(on)])
}

/// `0604` / `0607`: full byte `0/1/2` is UI `1/3/5`.
fn ui_level(byte: u8) -> Option<u8> {
    match byte {
        0 => Some(1),
        1 => Some(3),
        2 => Some(5),
        _ => None,
    }
}

fn transparency_level(_: Variant, raw: &[u8]) -> Vec<Event> {
    ui_level(raw[9]).map_or_else(|| unknown_one(raw), |l| vec![Event::TransparencyLevel(l)])
}

fn anc_level(_: Variant, raw: &[u8]) -> Vec<Event> {
    ui_level(raw[9]).map_or_else(|| unknown_one(raw), |l| vec![Event::AncLevel(l)])
}

/// `0607` (HeadFeel): both levels. RoseLink 3.8.7 `ZTReceiver.process` reads
/// ANC from byte 9 and transparency from byte 10 when the length field is 12,
/// and the other way round otherwise.
fn anc_trans_levels(_: Variant, raw: &[u8]) -> Vec<Event> {
    let (anc, trans) = if u16::from_le_bytes([raw[7], raw[8]]) == 12 {
        (raw[9], raw[10])
    } else {
        (raw[10], raw[9])
    };
    match (ui_level(anc), ui_level(trans)) {
        (Some(a), Some(t)) => vec![Event::AncLevel(a), Event::TransparencyLevel(t)],
        _ => unknown_one(raw),
    }
}

/// `0605`: low nibbles of bytes 9..=12 are normal/transparency/wind/ANC.
fn anc_cycle(_: Variant, raw: &[u8]) -> Vec<Event> {
    let order = [NoiseMode::Normal, NoiseMode::Transparency, NoiseMode::Wind, NoiseMode::Anc];
    let mut modes = Vec::new();
    for (mode, byte) in order.into_iter().zip(&raw[9..13]) {
        match byte & 0x0F {
            0 => {}
            1 => modes.push(mode),
            _ => return unknown_one(raw),
        }
    }
    vec![Event::AncCycle(modes)]
}

/// `0801`. i3/i5: `0` AAC/SBC + multipoint on, `1` LDAC + multipoint off.
/// HeadFeel: audio mode only (multipoint arrives on `0802`); wire `03` is
/// LDAC+LHDC, whose app value is 8.
fn audio_mode(variant: Variant, raw: &[u8]) -> Vec<Event> {
    let nibble = raw[9] & 0x0F;
    match (variant, nibble) {
        (Variant::HeadFeel, 0..=2) => vec![Event::AudioMode(nibble)],
        (Variant::HeadFeel, 3) => vec![Event::AudioMode(8)],
        (Variant::HeadFeel, _) => unknown_one(raw),
        (_, 0 | 1) => vec![Event::AudioMode(nibble), Event::Multipoint(nibble == 0)],
        _ => unknown_one(raw),
    }
}

/// `0802` (HeadFeel): `1` multipoint on, `0` off.
fn multipoint(_: Variant, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        0 => vec![Event::Multipoint(false)],
        1 => vec![Event::Multipoint(true)],
        _ => unknown_one(raw),
    }
}

/// `0b01` (i3): RoseLink shows the switch on for byte `00` (the setter sends
/// `01` for on; the asymmetry is the app's). Values other than `00`/`01` are
/// kept as unknown.
fn hide_search(_: Variant, raw: &[u8]) -> Vec<Event> {
    match raw[9] {
        0 => vec![Event::HideSearch(true)],
        1 => vec![Event::HideSearch(false)],
        _ => unknown_one(raw),
    }
}

/// `0e02` (i3/i5): direction byte 9 (`0` left, `1` right, `2` both), state
/// byte 10. The left/right flags reproduce `findMeReceived`'s cross
/// assignment, including the `00 00` override; they are RoseLink UI state, not
/// proven hardware state.
fn find_status(_: Variant, raw: &[u8]) -> Vec<Event> {
    let (direction, status) = (raw[9], raw[10]);
    if direction > 2 || status > 1 {
        return unknown_one(raw);
    }
    let on = status == 1;
    let (left, right) = if direction == 0 && !on {
        (false, false)
    } else {
        (if direction != 1 { on } else { !on }, if direction != 0 { on } else { !on })
    };
    vec![Event::FindStatus { left: Some(left), right: Some(right) }]
}

/// `0e03` (i3/i5): low nibble `0..=4` plus one.
fn prompt_volume(_: Variant, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        n @ 0..=4 => vec![Event::PromptVolume(n + 1)],
        _ => unknown_one(raw),
    }
}

/// `0e06` (HeadFeel, `_handlePromptToneLevelHeadfree`): the low nibble of
/// byte 9 when the length field is 11, else the whole byte; no plus one.
fn prompt_volume_headfeel(_: Variant, raw: &[u8]) -> Vec<Event> {
    let level = if u16::from_le_bytes([raw[7], raw[8]]) == 11 { raw[9] & 0x0F } else { raw[9] };
    match level {
        n @ 1..=5 => vec![Event::PromptVolume(n)],
        _ => unknown_one(raw),
    }
}

type Handler = fn(Variant, &[u8]) -> Vec<Event>;

/// Minimum notification length (RoseLink's field-safety guard) and handler for
/// a command key on a model; `None` when the model does not interpret the key.
fn route(variant: Variant, group: u8, op: u8) -> Option<(usize, Handler)> {
    use Variant::{HeadFeel, I3, I5};
    let hf = variant == HeadFeel;
    Some(match (group, op) {
        (0x01, 0x01) if !hf => (16, battery_lrc),
        (0x01, 0x03) if hf => (10, battery_single),
        (0x0D, 0x01) => (13, firmware),
        (0x02, 0x01) => (10, eq_preset),
        (0x02, 0x02) if hf => (20, custom_eq),
        (0x02, 0x03) if hf => (10, gain_level),
        (0x04, 0x01) => (17, touch_actions),
        (0x06, 0x02) => (14, noise_mode),
        (0x06, 0x03) => (10, game_mode),
        (0x06, 0x04) => (10, transparency_level),
        (0x06, 0x05) => (13, anc_cycle),
        (0x06, 0x07) if hf => (11, anc_trans_levels),
        (0x06, 0x07) => (10, anc_level),
        (0x08, 0x01) => (10, audio_mode),
        (0x08, 0x02) if hf => (10, multipoint),
        (0x0A, 0x01) => (10, touch_enabled),
        (0x0B, 0x01) if variant == I3 => (10, hide_search),
        (0x0C, 0x01) => (10, ear_detection),
        // HeadFeel's handler does not implement findMeReceived.
        (0x0E, 0x02) if matches!(variant, I3 | I5) => (11, find_status),
        // HeadFeel skips `0e03` and reports on `0e06`.
        (0x0E, 0x03) if !hf => (10, prompt_volume),
        (0x0E, 0x06) if hf => (10, prompt_volume_headfeel),
        _ => return None,
    })
}

impl Codec for ZtCodec {
    fn model(&self) -> &'static ModelSpec {
        self.model
    }

    fn transport(&self) -> Transport {
        Transport {
            service: SERVICE,
            write: WRITE,
            notify: NOTIFY,
            write_gap_ms: WRITE_GAP_MS,
            spp_uuid: self.model.spp_uuid,
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        init_queries(self.variant)
            .iter()
            .map(|&(group, op)| InitStep { frame: query_frame(group, op), delay_ms: 0 })
            .collect()
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        self.encode_command(command)
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut frames: Vec<Frame> = Vec::with_capacity(capabilities.len());
        for &capability in capabilities {
            if !self.model.has(capability) {
                return Err(EncodeError::NotOffered(capability));
            }
            let frame = self.query_one(capability)?;
            // Audio mode and multipoint share one query on i3/i5.
            if !frames.contains(&frame) {
                frames.push(frame);
            }
        }
        Ok(frames)
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        if chunk.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(chunk);
        let mut events = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == RX_HEAD) {
                None => {
                    let keep = usize::from(self.buf.last() == Some(&RX_HEAD[0]));
                    let discard = self.buf.len() - keep;
                    if discard > 0 {
                        events.push(Event::Malformed {
                            raw: self.buf.drain(..discard).collect(),
                            reason: "no 09 FF frame start",
                        });
                    }
                    return events;
                }
                Some(0) => {}
                Some(p) => {
                    events.push(Event::Malformed {
                        raw: self.buf.drain(..p).collect(),
                        reason: "bytes before 09 FF frame start",
                    });
                }
            }
            if let Some(len) = frame_len(&self.buf) {
                events.extend(decode_frame(self.variant, &self.buf[..len]));
                self.buf.drain(..len);
                continue;
            }
            // If a later 09 FF starts a valid frame, what precedes it is lost/corrupt.
            let later = (2..self.buf.len())
                .filter(|&p| self.buf[p..].starts_with(&RX_HEAD))
                .find(|&p| frame_len(&self.buf[p..]).is_some());
            if let Some(p) = later {
                events.push(Event::Malformed {
                    raw: self.buf.drain(..p).collect(),
                    reason: "discarded bytes before a valid frame",
                });
                continue;
            }
            if self.buf.len() >= 10 {
                let declared = usize::from(u16::from_le_bytes([self.buf[7], self.buf[8]]));
                if !(10..=MAX_BUFFER).contains(&declared) && sum8(&self.buf[..9]) != self.buf[9] {
                    let next = self.buf[2..].windows(2).position(|w| w == RX_HEAD).map(|p| p + 2);
                    let drop_len = next.unwrap_or_else(|| {
                        self.buf.len() - usize::from(self.buf.last() == Some(&RX_HEAD[0]))
                    });
                    events.push(Event::Malformed {
                        raw: self.buf.drain(..drop_len).collect(),
                        reason: "invalid ZT frame length",
                    });
                    if next.is_some() {
                        continue;
                    }
                    return events;
                }
                if (10..=MAX_BUFFER).contains(&declared) && self.buf.len() >= declared {
                    let next = self.buf[2..].windows(2).position(|w| w == RX_HEAD).map(|p| p + 2);
                    let drop_len = next.unwrap_or(declared);
                    events.push(Event::Malformed {
                        raw: self.buf.drain(..drop_len).collect(),
                        reason: "bad ZT frame checksum",
                    });
                    continue;
                }
            }
            if self.buf.len() > MAX_BUFFER {
                events.push(Event::Malformed {
                    raw: std::mem::take(&mut self.buf),
                    reason: "unterminated frame exceeds buffer limit",
                });
            }
            return events;
        }
    }

    fn reset(&mut self) {
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EarType, Family, OptionValue};

    // ------------------------------------------------------------ fixtures

    const fn ov(name: &'static str, value: u8) -> OptionValue {
        OptionValue { name, value }
    }

    const EQ_POP_HIFI_ROCK: &[OptionValue] = &[ov("POP", 0), ov("HIFI", 1), ov("ROCK", 2)];
    // HeadFeel: the registry adds the custom curve as preset 3.
    const EQ_HF: &[OptionValue] =
        &[ov("POP", 0), ov("HIFI", 1), ov("ROCK", 2), ov("customCurve", 3)];
    const EQ_WITH_LIGHT: &[OptionValue] =
        &[ov("POP", 0), ov("HIFI", 1), ov("ROCK", 2), ov("LIGHT", 3)];
    const AUDIO_2: &[OptionValue] = &[ov("aacSbc", 0), ov("ldac", 1)];
    const AUDIO_HF: &[OptionValue] =
        &[ov("aacSbc", 0), ov("ldac", 1), ov("lhdc", 2), ov("ldacLhdc", 8)];
    const ACTIONS_8: &[OptionValue] = &[
        ov("touch-up-volume", 0),
        ov("touch-down-volume", 1),
        ov("touch-pre-music", 2),
        ov("touch-next-music", 3),
        ov("touch-assistant", 4),
        ov("touch-play-pause", 5),
        ov("touch-none", 6),
        ov("touch-anc-control", 7),
    ];
    const ACTIONS_6: &[OptionValue] = &[
        ov("touch-up-volume", 0),
        ov("touch-down-volume", 1),
        ov("touch-pre-music", 2),
        ov("touch-next-music", 3),
        ov("touch-play-pause", 5),
        ov("touch-none", 6),
    ];
    const fn ts(side: Side, gesture: Gesture) -> TouchSlot {
        TouchSlot { side, gesture }
    }
    const SLOTS_I5: &[TouchSlot] = &[
        ts(Side::Left, Gesture::Single),
        ts(Side::Left, Gesture::Double),
        ts(Side::Left, Gesture::Triple),
        ts(Side::Left, Gesture::Long),
        ts(Side::Right, Gesture::Single),
        ts(Side::Right, Gesture::Double),
        ts(Side::Right, Gesture::Triple),
        ts(Side::Right, Gesture::Long),
    ];
    const SLOTS_I3: &[TouchSlot] = &[
        ts(Side::Left, Gesture::Single),
        ts(Side::Left, Gesture::Double),
        ts(Side::Left, Gesture::Triple),
        ts(Side::Right, Gesture::Single),
        ts(Side::Right, Gesture::Double),
        ts(Side::Right, Gesture::Triple),
    ];
    // HeadFeel: power key (left) single/double/triple, ANC key (right)
    // double/triple.
    const SLOTS_HF: &[TouchSlot] = &[
        ts(Side::Left, Gesture::Single),
        ts(Side::Left, Gesture::Double),
        ts(Side::Left, Gesture::Triple),
        ts(Side::Right, Gesture::Double),
        ts(Side::Right, Gesture::Triple),
    ];
    const ALL_MODES: &[NoiseMode] =
        &[NoiseMode::Anc, NoiseMode::Wind, NoiseMode::Normal, NoiseMode::Transparency];

    use Capability as C;

    static I5: ModelSpec = ModelSpec {
        id: "EARFREE_I5",
        branch: None,
        display_name: "EarFeel-i5",
        internal_name: "EARFREE-i5",
        family: Family::Zt,
        ear_type: EarType::Tws,
        prefixes: &["525300010001"],
        spp_allowed: false,
        spp_uuid: None,
        battery_slots: &[],
        single_battery: false,
        capabilities: &[
            C::Battery,
            C::Firmware,
            C::NoiseMode,
            C::AncLevel,
            C::TransparencyLevel,
            C::AncCycle,
            C::EqPreset,
            C::GameMode,
            C::Multipoint,
            C::AudioMode,
            C::TouchEnabled,
            C::TouchActions,
            C::EarDetection,
            C::PromptVolume,
            C::FindDevice,
        ],
        noise_modes: ALL_MODES,
        anc_levels: &[1, 3, 5],
        transparency_levels: &[1, 3, 5],
        prompt_volume_levels: &[1, 2, 3, 4, 5],
        eq_presets: EQ_WITH_LIGHT,
        audio_modes: AUDIO_2,
        bass_boost_levels: &[],
        touch_slots: SLOTS_I5,
        touch_actions: ACTIONS_8,
        thresholds: &[],
        init_query_ids: &[],
        seen_in: &["3.8.0", "3.8.6"],
        audio_multipoint_coupled: false,
    };

    static I3: ModelSpec = ModelSpec {
        id: "EARFREE_I3",
        branch: None,
        display_name: "EarFree-i3",
        internal_name: "earfree-i3",
        family: Family::Zt,
        ear_type: EarType::Tws,
        prefixes: &["f10203", "010203"],
        spp_allowed: false,
        spp_uuid: None,
        battery_slots: &[],
        single_battery: false,
        capabilities: &[
            C::Battery,
            C::NoiseMode,
            C::EqPreset,
            C::GameMode,
            C::Multipoint,
            C::AudioMode,
            C::TouchEnabled,
            C::TouchActions,
            C::HideSearch,
        ],
        noise_modes: &[NoiseMode::Anc, NoiseMode::Normal, NoiseMode::Transparency],
        anc_levels: &[],
        transparency_levels: &[],
        prompt_volume_levels: &[],
        eq_presets: EQ_POP_HIFI_ROCK,
        audio_modes: AUDIO_2,
        bass_boost_levels: &[],
        touch_slots: SLOTS_I3,
        touch_actions: ACTIONS_6,
        thresholds: &[],
        init_query_ids: &[],
        seen_in: &["3.8.0", "3.8.6"],
        audio_multipoint_coupled: false,
    };

    static HF: ModelSpec = ModelSpec {
        id: "HEADFREE",
        branch: None,
        display_name: "HeadFeel",
        internal_name: "headfree",
        family: Family::Zt,
        ear_type: EarType::Head,
        prefixes: &["525300020002"],
        spp_allowed: true,
        spp_uuid: Some("0cf12d31-fac3-4553-bd80-d6832e7b3931"),
        battery_slots: &[],
        single_battery: true,
        capabilities: &[
            C::Battery,
            C::Firmware,
            C::NoiseMode,
            C::AncLevel,
            C::TransparencyLevel,
            C::AncCycle,
            C::EqPreset,
            C::CustomEq,
            C::GameMode,
            C::Multipoint,
            C::AudioMode,
            C::TouchEnabled,
            C::TouchActions,
            C::PromptVolume,
            C::FindDevice,
            C::GainLevel,
        ],
        noise_modes: ALL_MODES,
        anc_levels: &[1, 3, 5],
        transparency_levels: &[1, 3, 5],
        prompt_volume_levels: &[1, 2, 3, 4, 5],
        eq_presets: EQ_HF,
        audio_modes: AUDIO_HF,
        bass_boost_levels: &[],
        touch_slots: SLOTS_HF,
        touch_actions: ACTIONS_8,
        thresholds: &[],
        init_query_ids: &[],
        seen_in: &["3.8.0", "3.8.6"],
        audio_multipoint_coupled: false,
    };

    fn hex(s: &str) -> Vec<u8> {
        let digits: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        assert!(digits.len().is_multiple_of(2), "odd hex length");
        digits
            .chunks(2)
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }

    /// An RX notification shaped like the live captures (`09 ff 00 00 01 …`)
    /// with valid total length and sum8 checksum.
    fn rx(group: u8, op: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x09, 0xFF, 0x00, 0x00, 0x01, group, op];
        v.extend_from_slice(&((payload.len() + 10) as u16).to_le_bytes());
        v.extend_from_slice(payload);
        v.push(sum8(&v));
        v
    }

    /// Like [`rx`] but `tail` already includes the trailing checksum byte
    /// (the `0602` match covers byte 13 too).
    fn rx_bare(group: u8, op: u8, tail: &[u8]) -> Vec<u8> {
        let mut v = vec![0x09, 0xFF, 0x00, 0x00, 0x01, group, op];
        v.extend_from_slice(&((9 + tail.len()) as u16).to_le_bytes());
        v.extend_from_slice(tail);
        v
    }

    fn enc(c: &mut Box<dyn Codec>, cmd: Command) -> Vec<String> {
        c.encode(&cmd)
            .unwrap()
            .iter()
            .map(|f| f.iter().map(|b| format!("{b:02x}")).collect())
            .collect()
    }

    fn one(c: &mut Box<dyn Codec>, cmd: Command) -> String {
        let mut frames = enc(c, cmd);
        assert_eq!(frames.len(), 1);
        frames.remove(0)
    }

    fn feed1(c: &mut Box<dyn Codec>, raw: &[u8]) -> Event {
        let mut events = c.feed(raw);
        assert_eq!(events.len(), 1, "{events:?}");
        events.remove(0)
    }

    fn cell(raw: u8, charging: Option<bool>) -> Option<BatteryCell> {
        Some(BatteryCell {
            raw,
            percent: (1..=100).contains(&raw).then_some(raw),
            charging,
            in_case: None,
        })
    }

    fn slot(side: Side, gesture: Gesture) -> TouchSlot {
        TouchSlot { side, gesture }
    }

    // ---------------------------------------------------------- transport

    #[test]
    fn transport_is_the_family_default_and_spp_comes_from_the_model() {
        let t = codec(&I5).transport();
        assert_eq!(t.service, "011bf5da-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.write, "00007777-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.notify, "00008888-0000-1000-8000-00805f9b34fb");
        assert_eq!(t.write_gap_ms, 100);
        assert_eq!(t.spp_uuid, None);
        assert_eq!(codec(&HF).transport().spp_uuid, Some("0cf12d31-fac3-4553-bd80-d6832e7b3931"));
        assert_eq!(codec(&I3).model().id, "EARFREE_I3");
    }

    #[test]
    #[should_panic(expected = "unknown model id")]
    fn unknown_model_id_is_a_registry_bug() {
        static BAD: ModelSpec = ModelSpec { id: "NOPE", ..I5 };
        let _ = codec(&BAD);
    }

    // ------------------------------------------------------- init / query

    fn init_hex(model: &'static ModelSpec) -> Vec<String> {
        let steps = codec(model).init_sequence();
        assert!(steps.iter().all(|s| s.delay_ms == 0));
        steps.iter().map(|s| s.frame.iter().map(|b| format!("{b:02x}")).collect()).collect()
    }

    #[test]
    fn i5_init_sequence_matches_the_live_capture_tx_lines() {
        // TX lines of analysis/i5_live_read_2026-10-18.jsonl, in order.
        assert_eq!(
            init_hex(&I5),
            [
                "08ee00000001010a0002",
                "08ee00000006020a0008",
                "08ee00000002010a0003",
                "08ee00000006030a0009",
                "08ee00000008010a0009",
                "08ee0000000d010a000e",
                "08ee00000004010a0005",
                "08ee0000000a010a000b",
                "08ee00000006050a000b",
                "08ee0000000c010a000d",
                "08ee00000006070a000d",
                "08ee00000006040a000a",
                "08ee0000000e030a0011",
            ]
        );
    }

    #[test]
    fn i3_init_sequence_matches_the_doc_table() {
        // earfree-i3-protocol.md "初始化" (8 queries).
        assert_eq!(
            init_hex(&I3),
            [
                "08ee00000001010a0002",
                "08ee00000006020a0008",
                "08ee00000002010a0003",
                "08ee00000006030a0009",
                "08ee00000008010a0009",
                "08ee00000004010a0005",
                "08ee0000000a010a000b",
                "08ee0000000b010a000c",
            ]
        );
    }

    #[test]
    fn headfeel_init_sequence_matches_the_doc_table() {
        // headfeel-protocol.md "初始化" (17 queries; getLoseLoss repeats 0801),
        // with RoseLink 3.8.7's `06 07` level and `0E 06` prompt-volume queries.
        assert_eq!(
            init_hex(&HF),
            [
                "08ee00000001010a0002",
                "08ee00000006020a0008",
                "08ee00000002010a0003",
                "08ee00000002020a0004",
                "08ee00000002030a0005",
                "08ee00000006030a0009",
                "08ee00000008010a0009",
                "08ee0000000d010a000e",
                "08ee00000004010a0005",
                "08ee0000000a010a000b",
                "08ee00000001030a0004",
                "08ee00000008010a0009",
                "08ee00000008020a000a",
                "08ee00000008030a000b",
                "08ee00000006070a000d",
                "08ee0000000e060a0014",
                "08ee00000006050a000b",
            ]
        );
    }

    fn hexes(frames: Vec<Frame>) -> Vec<String> {
        frames.iter().map(|f| f.iter().map(|b| format!("{b:02x}")).collect()).collect()
    }

    #[test]
    fn query_picks_the_model_specific_frame_and_dedups() {
        let mut i5 = codec(&I5);
        // Multipoint and audio mode share getAudioLdac on i5.
        assert_eq!(
            hexes(i5.query(&[C::Multipoint, C::AudioMode]).unwrap()),
            ["08ee00000008010a0009"]
        );
        assert_eq!(hexes(i5.query(&[C::Battery]).unwrap()), ["08ee00000001010a0002"]);
        assert_eq!(
            hexes(i5.query(&[C::Firmware, C::NoiseMode]).unwrap()),
            ["08ee0000000d010a000e", "08ee00000006020a0008"]
        );

        let mut hf = codec(&HF);
        assert_eq!(
            hexes(hf.query(&[C::Multipoint, C::AudioMode]).unwrap()),
            ["08ee00000008020a000a", "08ee00000008010a0009"]
        );
        assert_eq!(hexes(hf.query(&[C::Battery]).unwrap()), ["08ee00000001030a0004"]);
        assert_eq!(hexes(hf.query(&[C::CustomEq]).unwrap()), ["08ee00000002020a0004"]);
        assert_eq!(hexes(hf.query(&[C::GainLevel]).unwrap()), ["08ee00000002030a0005"]);

        assert_eq!(hexes(codec(&I3).query(&[C::HideSearch]).unwrap()), ["08ee0000000b010a000c"]);
    }

    #[test]
    fn query_errors() {
        let mut i5 = codec(&I5);
        assert_eq!(i5.query(&[C::GainLevel]), Err(EncodeError::NotOffered(C::GainLevel)));
        assert!(matches!(i5.query(&[C::FindDevice]), Err(EncodeError::NoEncoding(_))));
        // One bad capability fails the whole call.
        assert_eq!(
            i5.query(&[C::Battery, C::HideSearch]),
            Err(EncodeError::NotOffered(C::HideSearch))
        );
    }

    // ------------------------------------------------------------ encode

    #[test]
    fn i5_encode_matches_doc_and_python_vectors() {
        let mut c = codec(&I5);
        // zt.md "合成 TX 示例" and tests/test_i5_protocol.py.
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Anc)),
            "08ee00000006820e00010000008d"
        );
        assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008810b00018b");
        assert_eq!(one(&mut c, Command::SetAncLevel(5)), "08ee00000006870b000290");
        assert_eq!(
            one(
                &mut c,
                Command::SetTouchAction { slot: slot(Side::Left, Gesture::Double), action: 5 }
            ),
            "08ee00000004810d000001058e"
        );
        assert_eq!(
            one(&mut c, Command::SetAncCycle(vec![NoiseMode::Normal, NoiseMode::Anc])),
            "08ee00000006850e000100000191"
        );
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Stop)), "08ee0000000e820c00030095");
        assert_eq!(
            one(
                &mut c,
                Command::SetTouchAction { slot: slot(Side::Right, Gesture::Long), action: 7 }
            ),
            "08ee00000004810d0001030793"
        );
        assert_eq!(one(&mut c, Command::SetTransparencyLevel(3)), "08ee00000006840b00018c");
        assert_eq!(one(&mut c, Command::SetPromptVolume(5)), "08ee0000000e830b000496");
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Left)), "08ee0000000e820c00000193");
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Right)), "08ee0000000e820c00010194");
        // setFindDeviceBoth is setFindDeviceLeft.
        assert_eq!(
            one(&mut c, Command::FindDevice(FindTarget::Both)),
            one(&mut c, Command::FindDevice(FindTarget::Left))
        );
    }

    #[test]
    fn i5_remaining_setters() {
        // Expected frames generated with the reference `frame()` of
        // examples/i5_protocol.py.
        let mut c = codec(&I5);
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Normal)),
            "08ee00000006820e00000100008d"
        );
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Wind)),
            "08ee00000006820e00000001008d"
        );
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Transparency)),
            "08ee00000006820e00000000018d"
        );
        assert_eq!(one(&mut c, Command::SetEqPreset(1)), "08ee00000002810b000185");
        assert_eq!(one(&mut c, Command::SetEqPreset(3)), "08ee00000002810b000387");
        assert_eq!(one(&mut c, Command::SetGameMode(true)), "08ee00000006830b00008a");
        assert_eq!(one(&mut c, Command::SetGameMode(false)), "08ee00000006830b00018b");
        assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008810b00008a");
        assert_eq!(one(&mut c, Command::SetAudioMode(0)), "08ee00000008810b00008a");
        assert_eq!(one(&mut c, Command::SetAudioMode(1)), "08ee00000008810b00018b");
        assert_eq!(one(&mut c, Command::SetTouchEnabled(true)), "08ee0000000a810b00008c");
        assert_eq!(one(&mut c, Command::SetTouchEnabled(false)), "08ee0000000a810b00018d");
        assert_eq!(one(&mut c, Command::SetEarDetection(true)), "08ee0000000c810b00008e");
        assert_eq!(one(&mut c, Command::SetEarDetection(false)), "08ee0000000c810b00018f");
        assert_eq!(one(&mut c, Command::SetAncLevel(1)), "08ee00000006870b00008e");
        assert_eq!(one(&mut c, Command::SetTransparencyLevel(5)), "08ee00000006840b00028d");
        assert_eq!(one(&mut c, Command::SetPromptVolume(1)), "08ee0000000e830b000092");
        assert_eq!(
            one(
                &mut c,
                Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 0 }
            ),
            "08ee00000004810d0000000088"
        );
    }

    #[test]
    fn i3_encode_uses_three_byte_noise_payload_and_coupled_multipoint() {
        let mut c = codec(&I3);
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Anc)),
            "08ee00000006820d000100008c"
        );
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Transparency)),
            "08ee00000006820d000001008c"
        );
        assert_eq!(
            one(&mut c, Command::SetNoiseMode(NoiseMode::Normal)),
            "08ee00000006820d000000018c"
        );
        // Wind is only an alias of normal in the app: not encodable.
        assert_eq!(
            c.encode(&Command::SetNoiseMode(NoiseMode::Wind)),
            Err(EncodeError::InvalidValue("noise mode not offered by model"))
        );
        assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008810b00008a");
        assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008810b00018b");
        assert_eq!(one(&mut c, Command::SetHideSearch(true)), "08ee0000000b810b00018e");
        assert_eq!(one(&mut c, Command::SetHideSearch(false)), "08ee0000000b810b00008d");
        assert_eq!(
            one(
                &mut c,
                Command::SetTouchAction { slot: slot(Side::Right, Gesture::Triple), action: 3 }
            ),
            "08ee00000004810d000102038e"
        );
        // i3 has no long press and no voice assistant / ANC cycle action.
        assert_eq!(
            c.encode(&Command::SetTouchAction { slot: slot(Side::Left, Gesture::Long), action: 0 }),
            Err(EncodeError::InvalidValue("touch slot not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetTouchAction {
                slot: slot(Side::Left, Gesture::Single),
                action: 4
            }),
            Err(EncodeError::InvalidValue("touch action not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetEqPreset(3)),
            Err(EncodeError::InvalidValue("EQ preset not offered by model"))
        );
    }

    #[test]
    fn headfeel_quirks() {
        let mut c = codec(&HF);
        // Independent multipoint `08 82`, 01 = on.
        assert_eq!(one(&mut c, Command::SetMultipoint(true)), "08ee00000008820b00018c");
        assert_eq!(one(&mut c, Command::SetMultipoint(false)), "08ee00000008820b00008b");
        // Audio: LHDC 02, app value 8 (LDAC+LHDC) is wire 03.
        assert_eq!(one(&mut c, Command::SetAudioMode(2)), "08ee00000008810b00028c");
        assert_eq!(one(&mut c, Command::SetAudioMode(8)), "08ee00000008810b00038d");
        assert_eq!(
            c.encode(&Command::SetAudioMode(3)),
            Err(EncodeError::InvalidValue("audio mode not offered by model"))
        );
        // Find uses `0E 02` for start and stop (only the i5 class sends `0E 82`).
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Stop)), "08ee0000000e020c00030015");
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Left)), "08ee0000000e020c00000113");
        assert_eq!(one(&mut c, Command::FindDevice(FindTarget::Right)), "08ee0000000e020c00010114");
        // Prompt volume: `0E 03`, UI value as is.
        assert_eq!(one(&mut c, Command::SetPromptVolume(5)), "08ee0000000e030b000517");
        assert_eq!(one(&mut c, Command::SetPromptVolume(1)), "08ee0000000e030b000113");
        // ANC / transparency level: base class sends 01/02/03.
        assert_eq!(one(&mut c, Command::SetAncLevel(5)), "08ee00000006870b000391");
        assert_eq!(one(&mut c, Command::SetAncLevel(3)), "08ee00000006870b000290");
        assert_eq!(one(&mut c, Command::SetAncLevel(1)), "08ee00000006870b00018f");
        assert_eq!(one(&mut c, Command::SetTransparencyLevel(1)), "08ee00000006840b00018c");
        assert_eq!(one(&mut c, Command::SetTransparencyLevel(5)), "08ee00000006840b00038e");
        // Gain UI 0..=2 -> wire 01..=03.
        assert_eq!(one(&mut c, Command::SetGainLevel(0)), "08ee00000002830b000187");
        assert_eq!(one(&mut c, Command::SetGainLevel(2)), "08ee00000002830b000389");
        assert_eq!(
            c.encode(&Command::SetGainLevel(3)),
            Err(EncodeError::InvalidValue("gain level must be 0..=2"))
        );
        // HeadFeel offers no ear-detection or hide search.
        assert_eq!(
            c.encode(&Command::SetEarDetection(true)),
            Err(EncodeError::NotOffered(C::EarDetection))
        );
        assert_eq!(
            c.encode(&Command::SetHideSearch(true)),
            Err(EncodeError::NotOffered(C::HideSearch))
        );
    }

    #[test]
    fn headfeel_custom_eq_selects_custom_then_sends_a_20_byte_data_frame() {
        let mut c = codec(&HF);
        let frames =
            c.encode(&Command::SetCustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1])).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(hexes(vec![frames[0].clone()]), ["08ee00000002810b000387"]);
        // Picking the custom preset on its own is that same first frame.
        assert_eq!(hexes(c.encode(&Command::SetEqPreset(3)).unwrap()), ["08ee00000002810b000387"]);
        assert_eq!(frames[1].len(), 20);
        // Sign-magnitude gains: negative = 0x80 | |g|.
        assert_eq!(hexes(vec![frames[1].clone()]), ["08ee0000000282140000810286830506000181a7"]);
        assert_eq!(
            c.encode(&Command::SetCustomEq(vec![0; 9])),
            Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"))
        );
        assert_eq!(
            c.encode(&Command::SetCustomEq(vec![7, 0, 0, 0, 0, 0, 0, 0, 0, 0])),
            Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"))
        );
        assert_eq!(
            codec(&I5).encode(&Command::SetCustomEq(vec![0; 10])),
            Err(EncodeError::NotOffered(C::CustomEq))
        );
    }

    #[test]
    fn invalid_and_unoffered_values_are_rejected() {
        let mut c = codec(&I5);
        assert_eq!(
            c.encode(&Command::SetAncLevel(2)),
            Err(EncodeError::InvalidValue("level must be 1, 3 or 5"))
        );
        assert_eq!(
            c.encode(&Command::SetAncLevel(0)),
            Err(EncodeError::InvalidValue("level must be 1, 3 or 5"))
        );
        assert_eq!(
            c.encode(&Command::SetPromptVolume(0)),
            Err(EncodeError::InvalidValue("prompt volume not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetPromptVolume(6)),
            Err(EncodeError::InvalidValue("prompt volume not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetEqPreset(4)),
            Err(EncodeError::InvalidValue("EQ preset not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetAudioMode(2)),
            Err(EncodeError::InvalidValue("audio mode not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetNoiseMode(NoiseMode::DeepAnc)),
            Err(EncodeError::InvalidValue("noise mode not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetTouchAction {
                slot: slot(Side::Left, Gesture::Single),
                action: 8
            }),
            Err(EncodeError::InvalidValue("touch action not offered by model"))
        );
        assert_eq!(
            c.encode(&Command::SetAncCycle(vec![NoiseMode::AutoAnc])),
            Err(EncodeError::InvalidValue("cycle mode not offered by model"))
        );
        // Capabilities i5 lacks.
        assert_eq!(c.encode(&Command::SetGainLevel(1)), Err(EncodeError::NotOffered(C::GainLevel)));
        assert_eq!(
            c.encode(&Command::SetHideSearch(true)),
            Err(EncodeError::NotOffered(C::HideSearch))
        );
        assert_eq!(c.encode(&Command::SetBassBoost(1)), Err(EncodeError::NotOffered(C::BassBoost)));
        // i3: no find, no ear detection, no prompt volume.
        let mut i3 = codec(&I3);
        assert_eq!(
            i3.encode(&Command::FindDevice(FindTarget::Left)),
            Err(EncodeError::NotOffered(C::FindDevice))
        );
        assert_eq!(
            i3.encode(&Command::SetEarDetection(true)),
            Err(EncodeError::NotOffered(C::EarDetection))
        );
        assert_eq!(
            i3.encode(&Command::SetPromptVolume(1)),
            Err(EncodeError::NotOffered(C::PromptVolume))
        );
    }

    #[test]
    fn commands_without_a_zt_wire_format_are_no_encoding() {
        // Even when a (hypothetical) model lists the capability.
        static WIDE: ModelSpec = ModelSpec {
            capabilities: &[
                C::BassBoost,
                C::PromptLanguage,
                C::HearingProtection,
                C::GainLevel,
                C::HideSearch,
                C::CustomEq,
            ],
            ..I5
        };
        let mut c = codec(&WIDE);
        for cmd in [
            Command::SetBassBoost(1),
            Command::SetPromptLanguage(crate::PromptLanguage::English),
            Command::SetHearingProtection(1),
            Command::SetGainLevel(1),
            Command::SetHideSearch(true),
            Command::SetCustomEq(vec![0; 10]),
        ] {
            assert!(matches!(c.encode(&cmd), Err(EncodeError::NoEncoding(_))), "{cmd:?}");
        }
    }

    // ------------------------------------------------------------ decode

    #[test]
    fn decodes_every_live_i5_notification_to_the_recorded_values() {
        // RX lines of analysis/i5_live_read_2026-10-18.jsonl with the parsed
        // fields recorded there.
        let mut c = codec(&I5);
        let battery = Event::Battery {
            left: cell(100, Some(false)),
            right: cell(98, Some(false)),
            case: None,
        };
        let live: Vec<(&str, Vec<Event>)> = vec![
            ("09ff00000101011100000164620000ffe2", vec![battery]),
            ("09ff00000106020e000000010020", vec![Event::NoiseMode(NoiseMode::Wind)]),
            ("09ff00000102010b000118", vec![Event::EqPreset(1)]),
            ("09ff00000106030b00011e", vec![Event::GameMode(false)]),
            ("09ff00000108010b00011e", vec![Event::AudioMode(1), Event::Multipoint(false)]),
            (
                "09ff0000010d010e00010205002d",
                vec![Event::Firmware { raw: vec![1, 2, 5], display: "125".into() }],
            ),
            (
                "09ff00000104011200060502040605030746",
                vec![Event::TouchActions(vec![
                    (slot(Side::Left, Gesture::Single), 6),
                    (slot(Side::Left, Gesture::Double), 5),
                    (slot(Side::Left, Gesture::Triple), 2),
                    (slot(Side::Left, Gesture::Long), 4),
                    (slot(Side::Right, Gesture::Single), 6),
                    (slot(Side::Right, Gesture::Double), 5),
                    (slot(Side::Right, Gesture::Triple), 3),
                    (slot(Side::Right, Gesture::Long), 7),
                ])],
            ),
            ("09ff0000010a010b00001f", vec![Event::TouchEnabled(true)]),
            (
                "09ff00000106050e000101010126",
                vec![Event::AncCycle(vec![
                    NoiseMode::Normal,
                    NoiseMode::Transparency,
                    NoiseMode::Wind,
                    NoiseMode::Anc,
                ])],
            ),
            ("09ff0000010c010b000122", vec![Event::EarDetection(false)]),
            ("09ff00000106070b000223", vec![Event::AncLevel(5)]),
            ("09ff00000106040b00001e", vec![Event::TransparencyLevel(1)]),
            ("09ff0000010e030b000126", vec![Event::PromptVolume(2)]),
        ];
        for (raw, expected) in live {
            assert_eq!(c.feed(&hex(raw)), expected, "{raw}");
        }
    }

    #[test]
    fn rx_rejects_bad_checksum_and_invalid_length() {
        let mut c = codec(&I5);
        // Live game-mode notification with a corrupted checksum.
        let mut bad_sum = hex("09ff00000106030b00011e");
        *bad_sum.last_mut().unwrap() ^= 0xFF;
        assert_eq!(
            c.feed(&bad_sum),
            [Event::Malformed { raw: bad_sum, reason: "bad ZT frame checksum" }]
        );
        // Impossible length (< 10) with non-matching header checksum.
        let bad_len = hex("09ff0000010603050000");
        assert_eq!(
            c.feed(&bad_len),
            [Event::Malformed { raw: bad_len, reason: "invalid ZT frame length" }]
        );
        // Trailing junk after a valid frame is reported, not silently dropped.
        let mut with_junk = hex("09ff00000106030b00011e");
        with_junk.extend_from_slice(&[0xAA, 0xBB]);
        assert_eq!(
            c.feed(&with_junk),
            [
                Event::GameMode(false),
                Event::Malformed { raw: vec![0xAA, 0xBB], reason: "no 09 FF frame start" },
            ]
        );
    }

    #[test]
    fn battery_slots_and_charging_flags() {
        let mut c = codec(&I5);
        // Python test vector: left 100 charging, right 50, case 80.
        // Battery payload: left 100 charging, right 50, case 80.
        let raw = rx(0x01, 0x01, &[0xAA, 0xBB, 0x64, 0x32, 0x01, 0x00, 0x50]);
        assert_eq!(
            c.feed(&raw),
            [Event::Battery {
                left: cell(100, Some(true)),
                right: cell(50, Some(false)),
                case: cell(80, None)
            }]
        );
        // FF case: no case data, not 0 %.
        let ff = rx(0x01, 0x01, &[0xAA, 0xBB, 0x64, 0x32, 0x01, 0x00, 0xFF]);
        assert_eq!(
            c.feed(&ff),
            [Event::Battery {
                left: cell(100, Some(true)),
                right: cell(50, Some(false)),
                case: None
            }]
        );
        // 0 and out-of-range readings keep the wire byte but have no percent.
        let odd = rx(0x01, 0x01, &[0xAA, 0xBB, 0, 101, 0x01, 0x02, 0x50]);
        let Event::Battery { left, right, .. } = feed1(&mut c, &odd) else { panic!() };
        assert_eq!(
            left,
            Some(BatteryCell { raw: 0, percent: None, charging: Some(true), in_case: None })
        );
        assert_eq!(
            right,
            Some(BatteryCell { raw: 101, percent: None, charging: Some(true), in_case: None })
        );
        // i3 shares the three-slot layout.
        assert_eq!(
            codec(&I3).feed(&raw),
            [Event::Battery {
                left: cell(100, Some(true)),
                right: cell(50, Some(false)),
                case: cell(80, None)
            }]
        );
    }

    #[test]
    fn headfeel_battery_is_a_single_cell_in_the_case_slot() {
        let mut c = codec(&HF);
        assert_eq!(
            c.feed(&rx(0x01, 0x03, &[0x55, 0, 0, 0, 0, 0, 0, 0])),
            [Event::Battery { left: None, right: None, case: cell(0x55, None) }]
        );
        // 0103 is not interpreted on i5, 0101 not on HeadFeel: both are kept raw.
        let hf_0101 = rx(0x01, 0x01, &[0, 0, 1, 0x64, 0x62, 0, 0, 0xFF]);
        assert_eq!(c.feed(&hf_0101), [Event::Unknown { key: vec![1, 1], raw: hf_0101.clone() }]);
        let i5_0103 = rx(0x01, 0x03, &[0x55, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            codec(&I5).feed(&i5_0103),
            [Event::Unknown { key: vec![1, 3], raw: i5_0103.clone() }]
        );
    }

    #[test]
    fn firmware_display_concatenates_low_nibbles_as_decimals() {
        // zt.md: `9A 0B 0C` -> [10, 11, 12] -> "101112"; byte 12 is ignored.
        let mut c = codec(&I5);
        assert_eq!(
            c.feed(&rx(0x0D, 0x01, &[0x9A, 0x0B, 0x0C, 0xFF])),
            [Event::Firmware { raw: vec![10, 11, 12], display: "101112".into() }]
        );
    }

    #[test]
    fn noise_tail_is_matched_exactly() {
        let mut c = codec(&I5);
        let table: [(&[u8], NoiseMode); 5] = [
            (&[1, 0, 0, 0, 0x20], NoiseMode::Anc),
            (&[0, 1, 0, 0, 0x20], NoiseMode::Normal),
            (&[0, 0, 1, 0, 0x20], NoiseMode::Wind),
            (&[0, 0, 0, 1, 0x20], NoiseMode::Transparency),
            (&[2, 0, 0, 0, 0x21], NoiseMode::AutoAnc),
        ];
        for (tail, mode) in table {
            let raw = rx_bare(0x06, 0x02, tail);
            assert_eq!(c.feed(&raw), [Event::NoiseMode(mode)]);
        }
        // Extra byte or mixed/zero flags with valid checksums: kept as unknown,
        // never downgraded to "normal".
        for payload in [&[1u8, 0, 0, 0, 0x20][..], &[1, 1, 0, 0], &[0, 0, 0, 0]] {
            let raw = rx(0x06, 0x02, payload);
            assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 2], raw }]);
        }
        // Shorter than the 5-byte tail (valid 13-byte frame).
        let short = rx(0x06, 0x02, &[1, 0, 0]);
        assert!(matches!(c.feed(&short)[..], [Event::Malformed { .. }]));
    }

    #[test]
    fn find_status_follows_the_i5_cross_assignment_table() {
        // zt.md "固件版本与寻机" table (left finding, right finding).
        let mut c = codec(&I5);
        let table = [
            ([0u8, 1u8], (true, false)),
            ([0, 0], (false, false)),
            ([1, 1], (false, true)),
            ([1, 0], (true, false)),
            ([2, 1], (true, true)),
            ([2, 0], (false, false)),
        ];
        for (payload, (left, right)) in table {
            assert_eq!(
                c.feed(&rx(0x0E, 0x02, &payload)),
                [Event::FindStatus { left: Some(left), right: Some(right) }],
                "{payload:?}"
            );
        }
        // Direction 3 (stop) and state > 1 are not handled by the app.
        for payload in [[3u8, 0u8], [3, 1], [0, 2], [4, 1]] {
            let raw = rx(0x0E, 0x02, &payload);
            assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0x0E, 0x02], raw }]);
        }
        // HeadFeel's handler does not implement 0e02.
        let raw = rx(0x0E, 0x02, &[0, 1]);
        assert_eq!(codec(&HF).feed(&raw), [Event::Unknown { key: vec![0x0E, 0x02], raw }]);
    }

    #[test]
    fn prompt_volume_plus_one_on_i5_but_not_on_headfeel() {
        let mut i5 = codec(&I5);
        for (wire, level) in [(0u8, 1u8), (1, 2), (4, 5)] {
            assert_eq!(i5.feed(&rx(0x0E, 0x03, &[wire])), [Event::PromptVolume(level)]);
        }
        let raw = rx(0x0E, 0x03, &[5]);
        assert_eq!(i5.feed(&raw), [Event::Unknown { key: vec![0x0E, 3], raw }]);
        // HeadFeel reports on `0E 06`: low nibble of an 11-byte frame, else the
        // whole byte; `0E 03` is skipped like in RoseLink.
        let mut hf = codec(&HF);
        for level in 1..=5u8 {
            assert_eq!(hf.feed(&rx(0x0E, 0x06, &[0xA0 | level])), [Event::PromptVolume(level)]);
            assert_eq!(hf.feed(&rx(0x0E, 0x06, &[level, 0])), [Event::PromptVolume(level)]);
        }
        let raw = rx(0x0E, 0x06, &[0]);
        assert_eq!(hf.feed(&raw), [Event::Unknown { key: vec![0x0E, 6], raw }]);
        let raw = rx(0x0E, 0x03, &[3]);
        assert_eq!(hf.feed(&raw), [Event::Unknown { key: vec![0x0E, 3], raw }]);
    }

    #[test]
    fn nibble_tags_ignore_the_high_nibble_but_level_tags_do_not() {
        // tests/test_i5_protocol.py uses A0 as a high-nibble sentinel.
        let mut c = codec(&I5);
        assert_eq!(c.feed(&rx(0x06, 0x03, &[0xA0])), [Event::GameMode(true)]);
        assert_eq!(c.feed(&rx(0x0A, 0x01, &[0xA1])), [Event::TouchEnabled(false)]);
        assert_eq!(c.feed(&rx(0x0C, 0x01, &[0xA0])), [Event::EarDetection(true)]);
        assert_eq!(c.feed(&rx(0x02, 0x01, &[0xA3])), [Event::EqPreset(3)]);
        assert_eq!(
            c.feed(&rx(0x08, 0x01, &[0xA0])),
            [Event::AudioMode(0), Event::Multipoint(true)]
        );
        // 0604/0607 read the full byte.
        let raw = rx(0x06, 0x07, &[0xA0]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 7], raw }]);
        assert_eq!(c.feed(&rx(0x06, 0x04, &[1])), [Event::TransparencyLevel(3)]);
        // Unknown enumerations are kept, not turned into "off".
        let raw = rx(0x06, 0x03, &[2]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 3], raw }]);
        let raw = rx(0x02, 0x01, &[4]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![2, 1], raw }]);
    }

    #[test]
    fn touch_actions_keep_the_record_when_a_slot_is_not_an_action() {
        let mut c = codec(&I5);
        let raw = rx(0x04, 0x01, &[0, 1, 2, 3, 4, 5, 6, 0x0F]);
        let events = c.feed(&raw);
        assert_eq!(events.len(), 2);
        let Event::TouchActions(slots) = &events[0] else { panic!("{events:?}") };
        assert_eq!(slots.len(), 7);
        assert_eq!(slots[6], (slot(Side::Right, Gesture::Triple), 6));
        assert_eq!(events[1], Event::Unknown { key: vec![4, 1], raw });
        // High nibbles are ignored.
        assert_eq!(
            c.feed(&rx(0x04, 0x01, &[0x10, 0x21, 0x32, 0x43, 0x54, 0x65, 0x76, 0x07])),
            [Event::TouchActions(vec![
                (slot(Side::Left, Gesture::Single), 0),
                (slot(Side::Left, Gesture::Double), 1),
                (slot(Side::Left, Gesture::Triple), 2),
                (slot(Side::Left, Gesture::Long), 3),
                (slot(Side::Right, Gesture::Single), 4),
                (slot(Side::Right, Gesture::Double), 5),
                (slot(Side::Right, Gesture::Triple), 6),
                (slot(Side::Right, Gesture::Long), 7),
            ])]
        );
    }

    #[test]
    fn anc_cycle_flags_use_wire_order_normal_trans_wind_anc() {
        // Python test: flags 0,0,1,0,1,0,0 -> normal=True, wind=True.
        let mut c = codec(&I5);
        assert_eq!(
            c.feed(&rx(0x06, 0x05, &[0x01, 0x00, 0x01, 0x00])),
            [Event::AncCycle(vec![NoiseMode::Normal, NoiseMode::Wind])]
        );
        assert_eq!(c.feed(&rx(0x06, 0x05, &[0, 0, 0, 0])), [Event::AncCycle(vec![])]);
        let raw = rx(0x06, 0x05, &[0, 2, 0, 0]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![6, 5], raw }]);
    }

    #[test]
    fn headfeel_audio_multipoint_gain_and_custom_eq() {
        let mut c = codec(&HF);
        // 0801 carries the audio mode only; multipoint is 0802.
        assert_eq!(c.feed(&rx(0x08, 0x01, &[0])), [Event::AudioMode(0)]);
        assert_eq!(c.feed(&rx(0x08, 0x01, &[1])), [Event::AudioMode(1)]);
        assert_eq!(c.feed(&rx(0x08, 0x01, &[2])), [Event::AudioMode(2)]);
        assert_eq!(c.feed(&rx(0x08, 0x01, &[3])), [Event::AudioMode(8)]);
        let raw = rx(0x08, 0x01, &[4]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![8, 1], raw }]);
        assert_eq!(c.feed(&rx(0x08, 0x02, &[1])), [Event::Multipoint(true)]);
        assert_eq!(c.feed(&rx(0x08, 0x02, &[0])), [Event::Multipoint(false)]);
        // 0802 on i5 is not part of its protocol: kept raw.
        let raw = rx(0x08, 0x02, &[1]);
        assert_eq!(codec(&I5).feed(&raw), [Event::Unknown { key: vec![8, 2], raw }]);
        // Gain: wire 1..=3 is UI 0..=2.
        assert_eq!(c.feed(&rx(0x02, 0x03, &[1])), [Event::GainLevel(0)]);
        assert_eq!(c.feed(&rx(0x02, 0x03, &[3])), [Event::GainLevel(2)]);
        let raw = rx(0x02, 0x03, &[0]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![2, 3], raw }]);
        // Custom EQ data, sign-magnitude (inverse of the TX test vector).
        let eq = rx(0x02, 0x02, &[0, 0x81, 2, 0x86, 0x83, 5, 6, 0, 1, 0x81]);
        assert_eq!(eq.len(), 20);
        assert_eq!(c.feed(&eq), [Event::CustomEq(vec![0, -1, 2, -6, -3, 5, 6, 0, 1, -1])]);
        // Custom EQ is not interpreted on i5.
        assert!(matches!(codec(&I5).feed(&eq)[..], [Event::Unknown { .. }]));
        // Too short for ten gains (valid 19-byte frame).
        assert!(matches!(c.feed(&rx(0x02, 0x02, &[0; 9]))[..], [Event::Malformed { .. }]));
    }

    #[test]
    fn i3_hide_search_uses_the_apps_read_polarity() {
        let mut c = codec(&I3);
        assert_eq!(c.feed(&rx(0x0B, 0x01, &[0])), [Event::HideSearch(true)]);
        assert_eq!(c.feed(&rx(0x0B, 0x01, &[1])), [Event::HideSearch(false)]);
        let raw = rx(0x0B, 0x01, &[2]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0x0B, 1], raw }]);
        let raw = rx(0x0B, 0x01, &[0]);
        assert_eq!(codec(&I5).feed(&raw), [Event::Unknown { key: vec![0x0B, 1], raw }]);
    }

    #[test]
    fn headfeel_shares_the_common_tags() {
        let mut c = codec(&HF);
        assert_eq!(c.feed(&rx(0x06, 0x04, &[2])), [Event::TransparencyLevel(5)]);
        // `06 07` carries both levels: ANC first in a 12-byte frame, swapped otherwise.
        assert_eq!(
            c.feed(&rx(0x06, 0x07, &[0, 2])),
            [Event::AncLevel(1), Event::TransparencyLevel(5)]
        );
        assert_eq!(
            c.feed(&rx(0x06, 0x07, &[0, 2, 0])),
            [Event::AncLevel(5), Event::TransparencyLevel(1)]
        );
        assert_eq!(
            c.feed(&rx_bare(0x06, 0x02, &[0, 0, 0, 1, 0x20])),
            [Event::NoiseMode(NoiseMode::Transparency)]
        );
        assert_eq!(c.feed(&rx(0x02, 0x01, &[2])), [Event::EqPreset(2)]);
        // 0803 (multipoint name list) is dropped by the app; here it is kept raw.
        let raw = rx(0x08, 0x03, &[1, 2, 3]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![8, 3], raw }]);
    }

    #[test]
    fn unknown_tags_and_short_reports_are_never_dropped() {
        let mut c = codec(&I5);
        let raw = rx(0xFF, 0xFF, &[0x01]);
        assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![0xFF, 0xFF], raw }]);
        // Shared-receiver branches with no known model use.
        for key in [(0x0C, 0x00), (0x0E, 0x06), (0x0B, 0x00)] {
            let raw = rx(key.0, key.1, &[0, 0, 0]);
            assert_eq!(c.feed(&raw), [Event::Unknown { key: vec![key.0, key.1], raw }]);
        }
        // Non-ZT bytes are reported as malformed.
        assert!(matches!(c.feed(&[0x08])[..], [Event::Malformed { .. }]));
        assert!(c.feed(&[]).is_empty());
        // Complete frame shorter than the fields its tag reads.
        let short_batt = rx(0x01, 0x01, &[0x00, 0x01, 0x64, 0x62, 0x00]);
        assert_eq!(
            c.feed(&short_batt),
            [Event::Malformed {
                raw: short_batt,
                reason: "shorter than the fields this tag reads"
            }]
        );
    }

    /// Captured from an i5 (fw 125) on 2026-11-30 during live writes.
    #[test]
    fn setter_acknowledgements_and_empty_reports_from_a_live_i5() {
        let mut c = codec(&I5);
        // After `02 81 02` (EQ ROCK) and `06 83 00` (game on).
        assert_eq!(
            c.feed(&hex("09ff00000102810a0096")),
            [Event::Acknowledged { key: vec![0x02, 0x81] }]
        );
        assert_eq!(
            c.feed(&hex("09ff00000106830a009c")),
            [Event::Acknowledged { key: vec![0x06, 0x83] }]
        );
        // Empty `06 02` sent next to the full noise report: well formed, not truncated.
        let empty = hex("09ff00000106020e001f");
        assert_eq!(c.feed(&empty), [Event::Unknown { key: vec![0x06, 0x02], raw: empty.clone() }]);
        // The full report that came with it still decodes.
        assert_eq!(
            c.feed(&hex("09ff00000106020e000100000020")),
            [Event::NoiseMode(NoiseMode::Anc)]
        );
        // A 10-byte chunk with a bad sum is not taken for an acknowledgement.
        assert!(!matches!(c.feed(&hex("09ff00000102810a0097"))[..], [Event::Acknowledged { .. }]));
    }

    #[test]
    fn stream_reassembly_handles_splits_coalescing_quirk_resync_and_reset() {
        let mut c = codec(&I5);
        let game = hex("09ff00000106030b00011e");
        let eq = hex("09ff00000102010b000118");
        let empty_noise = hex("09ff00000106020e001f");
        let full_noise = hex("09ff00000106020e000100000020");

        // Split across reads, including splitting the 09 FF header.
        assert!(c.feed(&game[..1]).is_empty());
        assert!(c.feed(&game[1..8]).is_empty());
        assert_eq!(c.feed(&game[8..]), [Event::GameMode(false)]);

        // Byte-by-byte stream of two back-to-back frames.
        let mut combined = game.clone();
        combined.extend_from_slice(&eq);
        let mut got = Vec::new();
        for &b in &combined {
            got.extend(c.feed(&[b]));
        }
        assert_eq!(got, [Event::GameMode(false), Event::EqPreset(1)]);

        // Coalesced i5 empty 06 02 quirk immediately followed by full 06 02.
        let mut pair = empty_noise.clone();
        pair.extend_from_slice(&full_noise);
        assert_eq!(
            c.feed(&pair),
            [
                Event::Unknown { key: vec![0x06, 0x02], raw: empty_noise },
                Event::NoiseMode(NoiseMode::Anc),
            ]
        );

        // Truncated frame followed by a valid frame resynchronizes.
        let mut resync = game[..6].to_vec();
        resync.extend_from_slice(&eq);
        assert_eq!(
            c.feed(&resync),
            [
                Event::Malformed {
                    raw: game[..6].to_vec(),
                    reason: "discarded bytes before a valid frame"
                },
                Event::EqPreset(1),
            ]
        );

        // reset() drops any buffered half-frame.
        assert!(c.feed(&game[..5]).is_empty());
        c.reset();
        assert_eq!(c.feed(&eq), [Event::EqPreset(1)]);

        // Over-limit declared length is rejected immediately without unbounded buffering.
        let mut big = vec![0x09, 0xFF, 0x00, 0x00, 0x01, 0x01, 0x01, 0x01, 0x10];
        big.resize(MAX_BUFFER + 1, 0x00);
        assert!(matches!(
            c.feed(&big)[..],
            [Event::Malformed { reason: "invalid ZT frame length", .. }]
        ));
    }

    #[test]
    fn touch_actions_are_validated_against_the_models_slots() {
        // HeadFeel: power key (left) has single, the ANC key (right) does not.
        let mut hf = codec(&HF);
        assert_eq!(
            one(
                &mut hf,
                Command::SetTouchAction { slot: slot(Side::Left, Gesture::Single), action: 7 }
            ),
            "08ee00000004810d000000078f"
        );
        assert_eq!(
            hf.encode(&Command::SetTouchAction {
                slot: slot(Side::Right, Gesture::Single),
                action: 0
            }),
            Err(EncodeError::InvalidValue("touch slot not offered by model"))
        );
        assert_eq!(
            hf.encode(&Command::SetTouchAction {
                slot: slot(Side::Left, Gesture::Long),
                action: 0
            }),
            Err(EncodeError::InvalidValue("touch slot not offered by model"))
        );
        // Right double is the ANC key's first gesture: side byte 01, gesture 01.
        let frame = hf
            .encode(&Command::SetTouchAction {
                slot: slot(Side::Right, Gesture::Double),
                action: 7,
            })
            .unwrap();
        assert_eq!(&frame[0][9..12], &[1, 1, 7]);
        // RX still reports every slot on the wire, offered or not.
        let raw = rx(0x04, 0x01, &[6, 5, 2, 0, 6, 5, 3, 0]);
        let [Event::TouchActions(slots)] = &hf.feed(&raw)[..] else { panic!() };
        assert_eq!(slots.len(), 8);
    }

    #[test]
    fn commands_outside_zt_are_not_offered_or_not_encodable() {
        let mut c = codec(&I5);
        let time =
            crate::LocalTime { year: 2026, month: 11, day: 30, hour: 1, minute: 2, second: 3 };
        for (cmd, cap) in [
            (Command::SetSpatialAudio(true), C::SpatialAudio),
            (Command::SetSpatialMode(crate::SpatialMode::Fixed), C::SpatialAudio),
            (Command::SetSpatialContent(crate::SpatialContent::Music), C::SpatialAudio),
            (Command::SetEarAdaptive(true), C::EarAdaptive),
            (Command::SetTapEnabled(true), C::TapControl),
            (
                Command::SetTapAction { slot: slot(Side::Left, Gesture::Single), action: 0 },
                C::TapControl,
            ),
            (Command::SetIndependentMicActive(true), C::IndependentMic),
            (Command::SetIndependentMicMode(true), C::IndependentMic),
            (Command::SyncTime(time), C::TimeSync),
        ] {
            assert_eq!(c.encode(&cmd), Err(EncodeError::NotOffered(cap)), "{cmd:?}");
        }
        // A model that lists them still has no ZT encoding.
        static WIDE: ModelSpec = ModelSpec {
            capabilities: &[
                C::SpatialAudio,
                C::EarAdaptive,
                C::TapControl,
                C::IndependentMic,
                C::TimeSync,
            ],
            ..I5
        };
        let mut wide = codec(&WIDE);
        for cmd in [
            Command::SetSpatialAudio(true),
            Command::SetEarAdaptive(true),
            Command::SetTapEnabled(true),
            Command::SetIndependentMicActive(true),
            Command::SyncTime(time),
        ] {
            assert!(matches!(wide.encode(&cmd), Err(EncodeError::NoEncoding(_))), "{cmd:?}");
        }
    }
}
