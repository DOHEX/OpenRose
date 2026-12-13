//! ZT family codec: EarFree-i3 (`Zt219Sender`), EarFeel-i5 (`Zt229Sender`) and
//! HeadFeel (`Zt231Sender`).
//!
//! The frame format and key table live in [`wire`]. Frames are reassembled
//! across [`Codec::feed`] calls so byte-stream transports (RFCOMM/SPP) work
//! identically to GATT notifications.
//!
//! Semantic values: enumerations are RoseLink app values (EQ, audio, touch
//! action values equal the wire value except HeadFeel `ldacLhdc` = 8 on the
//! wire `03`); levels are UI values (ANC/transparency 1/3/5, prompt volume
//! 1..5, HeadFeel gain 0..2).
//!
//! Model quirks switch on the model's Sender class ([`ZtSender`]).

#[cfg(feature = "sim")]
pub(crate) mod sim;
mod wire;

use crate::{
    BatteryCell, Capability, Codec, Command, EncodeError, Event, FindTarget, Frame, Gesture,
    InitStep, ModelSpec, NoiseMode, Side, TouchSlot, Transport, ZtSender,
};

const SERVICE: &str = "011bf5da-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "00007777-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "00008888-0000-1000-8000-00805f9b34fb";
/// RoseLink's shared send queue gap (`ConnectManager.write`, non-OHOS).
const WRITE_GAP_MS: u32 = 100;

/// Builds the codec for a ZT-family model with RoseLink Sender class `sender`.
pub fn codec(model: &'static ModelSpec, sender: ZtSender) -> Box<dyn Codec> {
    Box::new(ZtCodec { model, sender, buf: Vec::new() })
}

struct ZtCodec {
    model: &'static ModelSpec,
    sender: ZtSender,
    buf: Vec<u8>,
}

/// ZT writes use `00` for "on" and `01` for "off" almost everywhere.
fn on_zero(on: bool) -> u8 {
    if on { 0 } else { 1 }
}

impl ZtCodec {
    fn noise_payload(&self, mode: NoiseMode) -> Result<Vec<u8>, EncodeError> {
        const BAD: EncodeError = EncodeError::InvalidValue("noise mode has no ZT encoding");
        Ok(match (self.sender, mode) {
            (ZtSender::Zt219, NoiseMode::Anc) => vec![1, 0, 0],
            (ZtSender::Zt219, NoiseMode::Transparency) => vec![0, 1, 0],
            (ZtSender::Zt219, NoiseMode::Normal) => vec![0, 0, 1],
            (ZtSender::Zt219, _) => return Err(BAD),
            (_, NoiseMode::Anc) => vec![1, 0, 0, 0],
            (_, NoiseMode::Normal) => vec![0, 1, 0, 0],
            (_, NoiseMode::Wind) => vec![0, 0, 1, 0],
            (_, NoiseMode::Transparency) => vec![0, 0, 0, 1],
            _ => return Err(BAD),
        })
    }

    /// UI level 1/3/5 to wire: i5 `00/01/02`; HeadFeel (base `ZtSender`)
    /// `01/02/03`.
    fn level_wire(&self, level: u8) -> Result<u8, EncodeError> {
        let index = match level {
            1 => 0,
            3 => 1,
            5 => 2,
            _ => return Err(EncodeError::InvalidValue("level must be 1, 3 or 5")),
        };
        Ok(match self.sender {
            ZtSender::Zt231 => index + 1,
            _ => index,
        })
    }

    fn set_level(&self, key: wire::Key, level: u8) -> Result<Vec<Frame>, EncodeError> {
        if self.sender == ZtSender::Zt219 {
            return Err(EncodeError::NoEncoding("i3 has no ANC/transparency level command"));
        }
        Ok(vec![wire::host_frame(key, &[self.level_wire(level)?])])
    }

    fn audio_wire(&self, value: u8) -> Result<u8, EncodeError> {
        match (self.sender, value) {
            (_, 0 | 1) => Ok(value),
            (ZtSender::Zt231, 2) => Ok(2),
            (ZtSender::Zt231, 8) => Ok(3),
            _ => Err(EncodeError::InvalidValue("audio mode has no ZT encoding")),
        }
    }

    fn touch_payload(slot: TouchSlot, action: u8) -> Result<[u8; 3], EncodeError> {
        if action > 7 {
            return Err(EncodeError::InvalidValue("touch action has no ZT encoding"));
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

    fn cycle_payload(modes: &[NoiseMode]) -> Result<[u8; 4], EncodeError> {
        let order = [NoiseMode::Normal, NoiseMode::Transparency, NoiseMode::Wind, NoiseMode::Anc];
        if modes.iter().any(|mode| !order.contains(mode)) {
            return Err(EncodeError::InvalidValue("cycle mode has no ZT encoding"));
        }
        Ok(order.map(|m| u8::from(modes.contains(&m))))
    }

    fn find_frame(&self, target: FindTarget) -> Frame {
        let start = wire::set_find(self.sender, false);
        match target {
            FindTarget::Left | FindTarget::Both => wire::host_frame(start, &[0, 1]),
            FindTarget::Right => wire::host_frame(start, &[1, 1]),
            FindTarget::Stop => wire::host_frame(wire::set_find(self.sender, true), &[3, 0]),
        }
    }

    fn encode_command(&self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        match command {
            Command::SetNoiseMode(mode) => {
                Ok(vec![wire::host_frame(wire::SET_NOISE_MODE, &self.noise_payload(*mode)?)])
            }
            Command::SetAncLevel(level) => self.set_level(wire::SET_ANC_LEVEL, *level),
            Command::SetTransparencyLevel(level) => {
                self.set_level(wire::SET_TRANSPARENCY_LEVEL, *level)
            }
            Command::SetAncCycle(modes) => {
                if self.sender == ZtSender::Zt219 {
                    return Err(EncodeError::NoEncoding("i3 has no ANC cycle list"));
                }
                Ok(vec![wire::host_frame(wire::SET_ANC_CYCLE, &Self::cycle_payload(modes)?)])
            }
            Command::SetEqPreset(value) => {
                if *value > 3 {
                    return Err(EncodeError::InvalidValue("EQ preset has no ZT encoding"));
                }
                Ok(vec![wire::host_frame(wire::SET_EQ_PRESET, &[*value])])
            }
            Command::SetCustomEq(gains) => {
                if self.sender != ZtSender::Zt231 {
                    return Err(EncodeError::NoEncoding("only HeadFeel has a custom EQ"));
                }
                if gains.len() != 10 || gains.iter().any(|g| !(-6..=6).contains(g)) {
                    return Err(EncodeError::InvalidValue("custom EQ needs 10 gains in -6..=6"));
                }
                let data: Vec<u8> = gains
                    .iter()
                    .map(|g| if *g < 0 { 0x80 | g.unsigned_abs() } else { *g as u8 })
                    .collect();
                Ok(vec![
                    wire::host_frame(wire::SET_EQ_PRESET, &[3]),
                    wire::host_frame(wire::SET_CUSTOM_EQ, &data),
                ])
            }
            Command::SetBassBoost(_) => {
                Err(EncodeError::NoEncoding("ZT has no bass boost command"))
            }
            Command::SetGameMode(on) => {
                Ok(vec![wire::host_frame(wire::SET_GAME_MODE, &[on_zero(*on)])])
            }
            Command::SetMultipoint(on) => {
                let payload = match self.sender {
                    ZtSender::Zt219 | ZtSender::Zt229 => on_zero(*on),
                    ZtSender::Zt231 => u8::from(*on),
                };
                Ok(vec![wire::host_frame(wire::set_multipoint(self.sender), &[payload])])
            }
            Command::SetAudioMode(value) => {
                Ok(vec![wire::host_frame(wire::SET_AUDIO_MODE, &[self.audio_wire(*value)?])])
            }
            Command::SetTouchEnabled(on) => {
                Ok(vec![wire::host_frame(wire::SET_TOUCH_ENABLED, &[on_zero(*on)])])
            }
            Command::SetTouchAction { slot, action } => Ok(vec![wire::host_frame(
                wire::SET_TOUCH_ACTION,
                &Self::touch_payload(*slot, *action)?,
            )]),
            Command::SetEarDetection(on) => {
                Ok(vec![wire::host_frame(wire::SET_EAR_DETECTION, &[on_zero(*on)])])
            }
            Command::SetPromptVolume(level) => {
                if self.sender == ZtSender::Zt219 {
                    return Err(EncodeError::NoEncoding("i3 has no prompt volume command"));
                }
                if !(1..=5).contains(level) {
                    return Err(EncodeError::InvalidValue("prompt volume has no ZT encoding"));
                }
                let payload = match self.sender {
                    ZtSender::Zt231 => *level,
                    _ => level - 1,
                };
                Ok(vec![wire::host_frame(wire::set_prompt_volume(self.sender), &[payload])])
            }
            Command::SetPromptLanguage(_) => {
                Err(EncodeError::NoEncoding("ZT prompt language is only switched through OTA"))
            }
            Command::FindDevice(target) => {
                if self.sender == ZtSender::Zt219 {
                    return Err(EncodeError::NoEncoding("i3 has no find command"));
                }
                Ok(vec![self.find_frame(*target)])
            }
            Command::SetGainLevel(level) => {
                if self.sender != ZtSender::Zt231 {
                    return Err(EncodeError::NoEncoding("only HeadFeel has a gain command"));
                }
                if *level > 2 {
                    return Err(EncodeError::InvalidValue("gain level must be 0..=2"));
                }
                Ok(vec![wire::host_frame(wire::SET_GAIN_LEVEL, &[level + 1])])
            }
            Command::SetHearingProtection(_) => {
                Err(EncodeError::NoEncoding("ZT has no hearing protection command"))
            }
            Command::SetHideSearch(on) => {
                if self.sender != ZtSender::Zt219 {
                    return Err(EncodeError::NoEncoding("only i3 has hide search"));
                }
                Ok(vec![wire::host_frame(wire::SET_HIDE_SEARCH, &[u8::from(*on)])])
            }
            Command::SetSpatialAudio(_)
            | Command::SetSpatialMode(_)
            | Command::SetSpatialContent(_) => {
                Err(EncodeError::NoEncoding("ZT has no spatial audio command"))
            }
            Command::SetEarAdaptive(_) => {
                Err(EncodeError::NoEncoding("ZT has no ear adaptive command"))
            }
            Command::SetTapEnabled(_) | Command::SetTapAction { .. } => {
                Err(EncodeError::NoEncoding("ZT has no tap control command"))
            }
            Command::SetIndependentMicActive(_) | Command::SetIndependentMicMode(_) => {
                Err(EncodeError::NoEncoding("ZT has no independent mic command"))
            }
            Command::SyncTime(_) => Err(EncodeError::NoEncoding("ZT has no time sync command")),
        }
    }

    fn query_one(&self, capability: Capability) -> Result<Frame, EncodeError> {
        if capability == Capability::FindDevice {
            return Err(EncodeError::NoEncoding("find reports through 0e02 only, no query"));
        }
        let key = wire::report_key(self.sender, capability)
            .ok_or(EncodeError::NoEncoding("no ZT query for this capability"))?;
        Ok(wire::host_frame(key, &[]))
    }
}

fn unknown(raw: &[u8]) -> Event {
    let (group, op) = wire::key_of(raw);
    Event::Unknown { key: vec![group, op], raw: raw.to_vec() }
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
fn header_only(raw: &[u8]) -> Option<Event> {
    if !wire::is_header_only(raw) {
        return None;
    }
    let (group, op) = wire::key_of(raw);
    Some(if wire::is_setter((group, op)) {
        Event::Acknowledged { key: vec![group, op] }
    } else {
        unknown(raw)
    })
}

fn decode_frame(sender: ZtSender, raw: &[u8]) -> Vec<Event> {
    if let Some(event) = header_only(raw) {
        return vec![event];
    }
    match route(sender, wire::key_of(raw)) {
        None => unknown_one(raw),
        Some((min_len, _)) if raw.len() < min_len => {
            vec![Event::Malformed {
                raw: raw.to_vec(),
                reason: "shorter than the fields this tag reads",
            }]
        }
        Some((_, handler)) => handler(sender, raw),
    }
}

fn percent(raw: u8) -> Option<u8> {
    (1..=100).contains(&raw).then_some(raw)
}

/// `0101` (i3/i5): left byte 11, right byte 12, in-case flags 13/14 (reported
/// as in the case, and as charging the way RoseLink shows them), case byte 15.
/// The case slot is reported only when it is current: in `1..=100` with an
/// earbud in the case (`FF` = no case data).
fn battery_lrc(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    let cell = |value: u8, in_case: Option<bool>| BatteryCell {
        raw: value,
        percent: percent(value),
        charging: in_case,
        in_case,
    };
    let (left_in_case, right_in_case) = (raw[13] != 0, raw[14] != 0);
    let case_current = percent(raw[15]).is_some() && (left_in_case || right_in_case);
    vec![Event::Battery {
        left: Some(cell(raw[11], Some(left_in_case))),
        right: Some(cell(raw[12], Some(right_in_case))),
        case: case_current.then(|| cell(raw[15], None)),
    }]
}

/// `0103` (HeadFeel): one battery in payload byte 0, reported in the case slot.
fn battery_single(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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
fn firmware(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    let parts: Vec<u8> = raw[9..12].iter().map(|b| b & 0x0F).collect();
    let display = parts.iter().map(|p| p.to_string()).collect();
    vec![Event::Firmware { raw: parts, display }]
}

fn eq_preset(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        n @ 0..=3 => vec![Event::EqPreset(n)],
        _ => unknown_one(raw),
    }
}

/// `0202` (HeadFeel): ten sign-magnitude gain bytes at 9..=18.
fn custom_eq(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    let gains = raw[9..19]
        .iter()
        .map(|b| if b & 0x80 != 0 { -((b & 0x7F) as i8) } else { (b & 0x7F) as i8 })
        .collect();
    vec![Event::CustomEq(gains)]
}

/// `0203` (HeadFeel): wire 1..=3 is UI 0..=2.
fn gain_level(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    match raw[9] {
        n @ 1..=3 => vec![Event::GainLevel(n - 1)],
        _ => unknown_one(raw),
    }
}

/// `0401`: bytes 9..=16, low nibbles: left single/double/triple/long, then
/// right. A nibble above 7 is not an action: the valid slots are reported and
/// the whole record is kept as [`Event::Unknown`].
fn touch_actions(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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
fn noise_mode(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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

fn game_mode(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    on_when_zero(raw[9] & 0x0F).map_or_else(|| unknown_one(raw), |on| vec![Event::GameMode(on)])
}

fn touch_enabled(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    on_when_zero(raw[9] & 0x0F).map_or_else(|| unknown_one(raw), |on| vec![Event::TouchEnabled(on)])
}

fn ear_detection(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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

fn transparency_level(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    ui_level(raw[9]).map_or_else(|| unknown_one(raw), |l| vec![Event::TransparencyLevel(l)])
}

fn anc_level(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    ui_level(raw[9]).map_or_else(|| unknown_one(raw), |l| vec![Event::AncLevel(l)])
}

/// `0607` (HeadFeel): both levels. RoseLink 3.8.7 `ZTReceiver.process` reads
/// ANC from byte 9 and transparency from byte 10 when the length field is 12,
/// and the other way round otherwise.
fn anc_trans_levels(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    let (anc, trans) =
        if wire::declared_len(raw) == 12 { (raw[9], raw[10]) } else { (raw[10], raw[9]) };
    match (ui_level(anc), ui_level(trans)) {
        (Some(a), Some(t)) => vec![Event::AncLevel(a), Event::TransparencyLevel(t)],
        _ => unknown_one(raw),
    }
}

/// `0605`: low nibbles of bytes 9..=12 are normal/transparency/wind/ANC.
fn anc_cycle(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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
fn audio_mode(sender: ZtSender, raw: &[u8]) -> Vec<Event> {
    let nibble = raw[9] & 0x0F;
    match (sender, nibble) {
        (ZtSender::Zt231, 0..=2) => vec![Event::AudioMode(nibble)],
        (ZtSender::Zt231, 3) => vec![Event::AudioMode(8)],
        (ZtSender::Zt231, _) => unknown_one(raw),
        (_, 0 | 1) => vec![Event::AudioMode(nibble), Event::Multipoint(nibble == 0)],
        _ => unknown_one(raw),
    }
}

/// `0802` (HeadFeel): `1` multipoint on, `0` off.
fn multipoint(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        0 => vec![Event::Multipoint(false)],
        1 => vec![Event::Multipoint(true)],
        _ => unknown_one(raw),
    }
}

/// `0b01` (i3): RoseLink shows the switch on for byte `00` (the setter sends
/// `01` for on; the asymmetry is the app's). Values other than `00`/`01` are
/// kept as unknown.
fn hide_search(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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
fn find_status(_: ZtSender, raw: &[u8]) -> Vec<Event> {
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
fn prompt_volume(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    match raw[9] & 0x0F {
        n @ 0..=4 => vec![Event::PromptVolume(n + 1)],
        _ => unknown_one(raw),
    }
}

/// `0e06` (HeadFeel, `_handlePromptToneLevelHeadfree`): the low nibble of
/// byte 9 when the length field is 11, else the whole byte; no plus one.
fn prompt_volume_headfeel(_: ZtSender, raw: &[u8]) -> Vec<Event> {
    let level = if wire::declared_len(raw) == 11 { raw[9] & 0x0F } else { raw[9] };
    match level {
        n @ 1..=5 => vec![Event::PromptVolume(n)],
        _ => unknown_one(raw),
    }
}

type Handler = fn(ZtSender, &[u8]) -> Vec<Event>;

/// Minimum notification length (RoseLink's field-safety guard) and handler for
/// a command key on a model; `None` when the model does not interpret the key.
fn route(sender: ZtSender, key: wire::Key) -> Option<(usize, Handler)> {
    use ZtSender::{Zt219, Zt229, Zt231};
    let hf = sender == Zt231;
    Some(match key {
        wire::BATTERY_LRC if !hf => (16, battery_lrc),
        wire::BATTERY_SINGLE if hf => (10, battery_single),
        wire::FIRMWARE => (13, firmware),
        wire::EQ_PRESET => (10, eq_preset),
        wire::CUSTOM_EQ if hf => (20, custom_eq),
        wire::GAIN_LEVEL if hf => (10, gain_level),
        wire::TOUCH_ACTIONS => (17, touch_actions),
        wire::NOISE_MODE => (14, noise_mode),
        wire::GAME_MODE => (10, game_mode),
        wire::TRANSPARENCY_LEVEL => (10, transparency_level),
        wire::ANC_CYCLE => (13, anc_cycle),
        wire::ANC_LEVELS if hf => (11, anc_trans_levels),
        wire::ANC_LEVELS => (10, anc_level),
        wire::AUDIO_MODE => (10, audio_mode),
        wire::MULTIPOINT if hf => (10, multipoint),
        wire::TOUCH_ENABLED => (10, touch_enabled),
        wire::HIDE_SEARCH if sender == Zt219 => (10, hide_search),
        wire::EAR_DETECTION => (10, ear_detection),
        wire::FIND_STATUS if matches!(sender, Zt219 | Zt229) => (11, find_status),
        wire::PROMPT_VOLUME if !hf => (10, prompt_volume),
        wire::PROMPT_VOLUME_HEADFEEL if hf => (10, prompt_volume_headfeel),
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
        wire::init_keys(self.sender)
            .iter()
            .map(|&key| InitStep { frame: wire::host_frame(key, &[]), delay_ms: 0 })
            .collect()
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        self.encode_command(command)
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        let mut frames: Vec<Frame> = Vec::with_capacity(capabilities.len());
        for &capability in capabilities {
            let frame = self.query_one(capability)?;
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
            match self.buf.windows(2).position(|w| w == wire::DEVICE_START) {
                None => {
                    let keep = usize::from(self.buf.last() == Some(&wire::DEVICE_START[0]));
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
            if let Some(len) = wire::device_frame_len(&self.buf) {
                events.extend(decode_frame(self.sender, &self.buf[..len]));
                self.buf.drain(..len);
                continue;
            }
            let later = (2..self.buf.len())
                .filter(|&p| self.buf[p..].starts_with(&wire::DEVICE_START))
                .find(|&p| wire::device_frame_len(&self.buf[p..]).is_some());
            if let Some(p) = later {
                events.push(Event::Malformed {
                    raw: self.buf.drain(..p).collect(),
                    reason: "discarded bytes before a valid frame",
                });
                continue;
            }
            if self.buf.len() >= wire::MIN_LEN {
                let declared = wire::declared_len(&self.buf);
                if !wire::LEN_RANGE.contains(&declared) && !wire::header_sum_valid(&self.buf) {
                    let next = self.buf[2..]
                        .windows(2)
                        .position(|w| w == wire::DEVICE_START)
                        .map(|p| p + 2);
                    let drop_len = next.unwrap_or_else(|| {
                        self.buf.len()
                            - usize::from(self.buf.last() == Some(&wire::DEVICE_START[0]))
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
                if wire::LEN_RANGE.contains(&declared) && self.buf.len() >= declared {
                    let next = self.buf[2..]
                        .windows(2)
                        .position(|w| w == wire::DEVICE_START)
                        .map(|p| p + 2);
                    let drop_len = next.unwrap_or(declared);
                    events.push(Event::Malformed {
                        raw: self.buf.drain(..drop_len).collect(),
                        reason: "bad ZT frame checksum",
                    });
                    continue;
                }
            }
            if self.buf.len() > wire::MAX_BUFFER {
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
mod sim_tests;
#[cfg(test)]
mod tests;
