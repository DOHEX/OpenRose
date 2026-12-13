//! ZT wire format: frame layout in both directions and the key table, shared
//! by the host codec and the simulated headphone (research:
//! `rose_reverse/docs/families/zt.md`).
//!
//! * Host to device: `08 EE 00 00 00 | group | op | total length LE16 |
//!   payload | sum8`; the length includes the checksum byte, the checksum is
//!   the low 8 bits of the sum of every preceding byte.
//! * Device to host: `09 FF 00 00 01 | group | op | total length LE16 |
//!   payload | sum8`. The i5 also emits a 10-byte empty `06 02` report whose
//!   length field says 14 while byte 9 holds a valid sum8; the framer accepts
//!   that quirk.
//!
//! A key is the `(group, op)` pair. A report carries the key of its query;
//! setters have op bit 7 set and are answered with an empty report of their own
//! key on the i5.

use std::ops::RangeInclusive;

use crate::families::sum8;
use crate::{Capability, Frame, ZtSender};

/// Group and operation of a frame.
pub(super) type Key = (u8, u8);

const HOST_HEAD: [u8; 5] = [0x08, 0xEE, 0x00, 0x00, 0x00];
#[cfg(any(test, feature = "sim"))]
const DEVICE_HEAD: [u8; 5] = [0x09, 0xFF, 0x00, 0x00, 0x01];

/// First two bytes of every device frame, used to resynchronise a stream.
pub(super) const DEVICE_START: [u8; 2] = [0x09, 0xFF];
/// Bytes before the payload.
pub(super) const HEADER_LEN: usize = 9;
/// A frame without payload: the header and the checksum.
pub(super) const MIN_LEN: usize = HEADER_LEN + 1;
/// Upper bound for an unfinished frame. Real frames are a few dozen bytes.
pub(super) const MAX_BUFFER: usize = 4096;
/// Total lengths a length field may declare.
pub(super) const LEN_RANGE: RangeInclusive<usize> = MIN_LEN..=MAX_BUFFER;

pub(super) const BATTERY_LRC: Key = (0x01, 0x01);
pub(super) const BATTERY_SINGLE: Key = (0x01, 0x03);
pub(super) const EQ_PRESET: Key = (0x02, 0x01);
pub(super) const CUSTOM_EQ: Key = (0x02, 0x02);
pub(super) const GAIN_LEVEL: Key = (0x02, 0x03);
pub(super) const TOUCH_ACTIONS: Key = (0x04, 0x01);
pub(super) const NOISE_MODE: Key = (0x06, 0x02);
pub(super) const GAME_MODE: Key = (0x06, 0x03);
pub(super) const TRANSPARENCY_LEVEL: Key = (0x06, 0x04);
pub(super) const ANC_CYCLE: Key = (0x06, 0x05);
/// ANC level on i3/i5; ANC and transparency level in one record on HeadFeel.
pub(super) const ANC_LEVELS: Key = (0x06, 0x07);
/// On i3/i5 this record is also multipoint (`0` = on).
pub(super) const AUDIO_MODE: Key = (0x08, 0x01);
pub(super) const MULTIPOINT: Key = (0x08, 0x02);
/// Queried by HeadFeel's `sendInitCommands`; nothing reads it.
pub(super) const HEADFEEL_QUERY_0803: Key = (0x08, 0x03);
pub(super) const TOUCH_ENABLED: Key = (0x0A, 0x01);
pub(super) const HIDE_SEARCH: Key = (0x0B, 0x01);
pub(super) const EAR_DETECTION: Key = (0x0C, 0x01);
pub(super) const FIRMWARE: Key = (0x0D, 0x01);
/// Find status; only reported after a find command, there is no query.
pub(super) const FIND_STATUS: Key = (0x0E, 0x02);
pub(super) const PROMPT_VOLUME: Key = (0x0E, 0x03);
pub(super) const PROMPT_VOLUME_HEADFEEL: Key = (0x0E, 0x06);

pub(super) const SET_EQ_PRESET: Key = (0x02, 0x81);
pub(super) const SET_CUSTOM_EQ: Key = (0x02, 0x82);
pub(super) const SET_GAIN_LEVEL: Key = (0x02, 0x83);
pub(super) const SET_TOUCH_ACTION: Key = (0x04, 0x81);
pub(super) const SET_NOISE_MODE: Key = (0x06, 0x82);
pub(super) const SET_GAME_MODE: Key = (0x06, 0x83);
pub(super) const SET_TRANSPARENCY_LEVEL: Key = (0x06, 0x84);
pub(super) const SET_ANC_CYCLE: Key = (0x06, 0x85);
pub(super) const SET_ANC_LEVEL: Key = (0x06, 0x87);
/// On i3/i5 this also sets multipoint (`0` = on).
pub(super) const SET_AUDIO_MODE: Key = (0x08, 0x81);
const SET_MULTIPOINT_HEADFEEL: Key = (0x08, 0x82);
pub(super) const SET_TOUCH_ENABLED: Key = (0x0A, 0x81);
pub(super) const SET_HIDE_SEARCH: Key = (0x0B, 0x81);
pub(super) const SET_EAR_DETECTION: Key = (0x0C, 0x81);
const SET_FIND: Key = (0x0E, 0x82);
const SET_PROMPT_VOLUME: Key = (0x0E, 0x83);

/// The multipoint setter: HeadFeel has its own record, i3/i5 share the audio
/// mode's.
pub(super) fn set_multipoint(sender: ZtSender) -> Key {
    match sender {
        ZtSender::Zt231 => SET_MULTIPOINT_HEADFEEL,
        ZtSender::Zt219 | ZtSender::Zt229 => SET_AUDIO_MODE,
    }
}

/// HeadFeel sets the prompt volume on the key of its report, the others on
/// `0e83`.
pub(super) fn set_prompt_volume(sender: ZtSender) -> Key {
    match sender {
        ZtSender::Zt231 => PROMPT_VOLUME,
        ZtSender::Zt219 | ZtSender::Zt229 => SET_PROMPT_VOLUME,
    }
}

/// Find start (or stop with `stop`). The i5 uses `0e82` for both and HeadFeel
/// `0e02` for both; the i3 has no find command, its stop is `0e82` and its
/// start `0e02`.
pub(super) fn set_find(sender: ZtSender, stop: bool) -> Key {
    match (sender, stop) {
        (ZtSender::Zt229, false) | (ZtSender::Zt219 | ZtSender::Zt229, true) => SET_FIND,
        _ => FIND_STATUS,
    }
}

/// The key a capability is queried and reported on; `None` for capabilities
/// the model has no query for (find has none, it only reports after a find
/// command).
pub(super) fn report_key(sender: ZtSender, capability: Capability) -> Option<Key> {
    let hf = sender == ZtSender::Zt231;
    Some(match capability {
        Capability::Battery if hf => BATTERY_SINGLE,
        Capability::Battery => BATTERY_LRC,
        Capability::Firmware => FIRMWARE,
        Capability::NoiseMode => NOISE_MODE,
        Capability::AncLevel => ANC_LEVELS,
        Capability::TransparencyLevel if hf => ANC_LEVELS,
        Capability::TransparencyLevel => TRANSPARENCY_LEVEL,
        Capability::AncCycle => ANC_CYCLE,
        Capability::EqPreset => EQ_PRESET,
        Capability::CustomEq if hf => CUSTOM_EQ,
        Capability::GameMode => GAME_MODE,
        Capability::Multipoint if hf => MULTIPOINT,
        Capability::Multipoint | Capability::AudioMode => AUDIO_MODE,
        Capability::TouchEnabled => TOUCH_ENABLED,
        Capability::TouchActions => TOUCH_ACTIONS,
        Capability::EarDetection => EAR_DETECTION,
        Capability::PromptVolume if hf => PROMPT_VOLUME_HEADFEEL,
        Capability::PromptVolume => PROMPT_VOLUME,
        Capability::GainLevel if hf => GAIN_LEVEL,
        Capability::HideSearch if sender == ZtSender::Zt219 => HIDE_SEARCH,
        _ => return None,
    })
}

/// `getInfo` queries in the order of each model's `sendInitCommands`.
pub(super) fn init_keys(sender: ZtSender) -> &'static [Key] {
    match sender {
        ZtSender::Zt229 => &[
            BATTERY_LRC,
            NOISE_MODE,
            EQ_PRESET,
            GAME_MODE,
            AUDIO_MODE,
            FIRMWARE,
            TOUCH_ACTIONS,
            TOUCH_ENABLED,
            ANC_CYCLE,
            EAR_DETECTION,
            ANC_LEVELS,
            TRANSPARENCY_LEVEL,
            PROMPT_VOLUME,
        ],
        ZtSender::Zt219 => &[
            BATTERY_LRC,
            NOISE_MODE,
            EQ_PRESET,
            GAME_MODE,
            AUDIO_MODE,
            TOUCH_ACTIONS,
            TOUCH_ENABLED,
            HIDE_SEARCH,
        ],
        ZtSender::Zt231 => &[
            BATTERY_LRC,
            NOISE_MODE,
            EQ_PRESET,
            CUSTOM_EQ,
            GAIN_LEVEL,
            GAME_MODE,
            AUDIO_MODE,
            FIRMWARE,
            TOUCH_ACTIONS,
            TOUCH_ENABLED,
            BATTERY_SINGLE,
            AUDIO_MODE,
            MULTIPOINT,
            HEADFEEL_QUERY_0803,
            ANC_LEVELS,
            PROMPT_VOLUME_HEADFEEL,
            ANC_CYCLE,
        ],
    }
}

/// Setters carry op bit 7; a device answers them with an empty report of the
/// same key.
pub(super) fn is_setter((_, op): Key) -> bool {
    op & 0x80 != 0
}

fn build(head: [u8; 5], (group, op): Key, declared: usize, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(MIN_LEN + payload.len());
    frame.extend_from_slice(&head);
    frame.extend_from_slice(&[group, op]);
    frame.extend_from_slice(&(declared as u16).to_le_bytes());
    frame.extend_from_slice(payload);
    frame.push(sum8(&frame));
    frame
}

/// A host frame; a query has an empty payload.
pub(super) fn host_frame(key: Key, payload: &[u8]) -> Frame {
    build(HOST_HEAD, key, MIN_LEN + payload.len(), payload)
}

/// A device frame with a correct length field; with an empty payload it is an
/// acknowledgement.
#[cfg(any(test, feature = "sim"))]
pub(super) fn device_frame(key: Key, payload: &[u8]) -> Vec<u8> {
    build(DEVICE_HEAD, key, MIN_LEN + payload.len(), payload)
}

/// The header-only `06 02` an i5 sends on a noise-mode change: no payload but
/// a length field that says 14.
#[cfg(any(test, feature = "sim"))]
pub(super) fn i5_empty_noise_report() -> Vec<u8> {
    build(DEVICE_HEAD, NOISE_MODE, 14, &[])
}

/// Key and payload of a well-formed host frame: prefix, length field and
/// checksum all valid.
#[cfg(any(test, feature = "sim"))]
pub(super) fn parse_host_frame(frame: &[u8]) -> Option<(Key, &[u8])> {
    let (&sum, body) = frame.split_last()?;
    if !body.starts_with(&HOST_HEAD) || body.len() < HEADER_LEN {
        return None;
    }
    (declared_len(body) == frame.len() && sum == sum8(body))
        .then(|| (key_of(body), &body[HEADER_LEN..]))
}

/// Key of a frame of at least the header's length.
pub(super) fn key_of(raw: &[u8]) -> Key {
    (raw[5], raw[6])
}

/// The total length a frame of at least the header's length declares.
pub(super) fn declared_len(raw: &[u8]) -> usize {
    usize::from(u16::from_le_bytes([raw[7], raw[8]]))
}

/// Whether byte 9 of `raw` (at least 10 bytes) is the sum8 of the header.
pub(super) fn header_sum_valid(raw: &[u8]) -> bool {
    sum8(&raw[..HEADER_LEN]) == raw[HEADER_LEN]
}

/// A complete 10-byte device frame with no payload and a valid sum8 at byte 9,
/// whatever its length field says.
pub(super) fn is_header_only(raw: &[u8]) -> bool {
    raw.len() == MIN_LEN && header_sum_valid(raw)
}

/// Length of a complete device frame at the start of `buf`, if present: the
/// declared length with a valid checksum, or a header-only frame (the i5 quirk
/// above) that ends the buffer or is followed by another device frame.
pub(super) fn device_frame_len(buf: &[u8]) -> Option<usize> {
    if buf.len() < MIN_LEN || !buf.starts_with(&DEVICE_START) {
        return None;
    }
    let declared = declared_len(buf);
    if LEN_RANGE.contains(&declared)
        && buf.len() >= declared
        && sum8(&buf[..declared - 1]) == buf[declared - 1]
    {
        return Some(declared);
    }
    if header_sum_valid(buf) && (buf.len() == MIN_LEN || buf[MIN_LEN..].starts_with(&DEVICE_START))
    {
        return Some(MIN_LEN);
    }
    None
}
