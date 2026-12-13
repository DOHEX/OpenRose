//! RS Common frame format and key table, shared by the host codec and the
//! simulated headphone so both sides speak one wire.
//!
//! ```text
//! host   FF SS LL BODY AA            BODY = key VALUE..
//! device ?? SS LL KEY VALUE.. AA     head byte unchecked by the host (SportFeel: DD)
//! ```
//!
//! `LL` counts BODY and there is no checksum. A report carries the key of its
//! query or setter (RoseLink 3.8.7 `RsCommonSender` / `RsCommonReceiver`), so
//! one [`key`] table serves both directions.

use crate::{Capability, FindTarget, Frame, Gesture, NoiseMode, PromptLanguage, Side, TouchSlot};

/// First byte of every host frame.
const HOST_HEAD: u8 = 0xFF;
/// First byte of a SportFeel notification (issue #17 capture).
#[cfg(any(test, feature = "sim"))]
const DEVICE_HEAD: u8 = 0xDD;
pub(super) const END: u8 = 0xAA;
/// `?? SS LL`: the bytes before BODY.
pub(super) const HEADER_LEN: usize = 3;

/// First BODY byte of a query: `FA <id>...`.
pub(super) const QUERY: u8 = 0xFA;

/// Keys, from RoseLink 3.8.7 `RsCommonSender`. Blutter prints Dart Smi
/// constants tagged (`r16 = 92` is `0x2E`); every byte here is the untagged
/// value. A setter, its query id and the report of its value share the byte
/// unless noted.
pub(super) mod key {
    /// Touch key actions: setter `01 <slot> <action>`, report `01` plus the
    /// action nibbles at [`super::KEY_ACTIONS`].
    pub const KEYS: u8 = 0x01;
    /// Touch switch: `00` on / `01` off.
    pub const TOUCH: u8 = 0x07;
    /// Ear detection: `00` on / `01` off.
    pub const EAR_DETECTION: u8 = 0x08;
    pub const NOISE_MODE: u8 = 0x09;
    pub const BATTERY: u8 = 0x0C;
    pub const FIRMWARE: u8 = 0x0D;
    /// Game mode: `01` on / `00` off.
    pub const GAME: u8 = 0x0E;
    /// Queried by `getInfo`, but RoseLink never handles a reply tagged `12`.
    pub const UNHANDLED_QUERY: u8 = 0x12;
    pub const EQ: u8 = 0x2A;
    /// Audio codec *and* multipoint (`04`).
    pub const AUDIO: u8 = 0x2B;
    pub const ANC_LEVEL: u8 = 0x2C;
    pub const TRANS_LEVEL: u8 = 0x2D;
    pub const PROMPT_VOLUME: u8 = 0x2E;
    /// Setter of the prompt language (`00` Chinese / `01` English); it has no
    /// report, see [`LANGUAGE_QUERY`].
    pub const LANGUAGE: u8 = 0x2F;
    /// Setter of find device (`01..04`); it shares the byte with
    /// [`LANGUAGE`] in RoseLink's sender and has no query or report.
    pub const FIND: u8 = 0x2F;
    /// Query id of the prompt language. RoseLink's receiver handles no reply
    /// to it, so the host codec decodes none.
    pub const LANGUAGE_QUERY: u8 = 0x31;
    /// `33 01` on / `33 00` off (setSpatialAudioSwitchOn/Off).
    pub const SPATIAL_AUDIO: u8 = 0x33;
    /// OpenLink's gain level (`45 00..02`).
    pub const GAIN_LEVEL: u8 = 0x45;
}

/// IDs queried by `RsCommonSender.getInfo`, in wire order.
pub(super) const GET_INFO_IDS: [u8; 14] = [
    key::KEYS,
    key::TOUCH,
    key::EAR_DETECTION,
    key::NOISE_MODE,
    key::BATTERY,
    key::FIRMWARE,
    key::GAME,
    key::UNHANDLED_QUERY,
    key::EQ,
    key::AUDIO,
    key::ANC_LEVEL,
    key::TRANS_LEVEL,
    key::PROMPT_VOLUME,
    key::SPATIAL_AUDIO,
];

/// App value RoseLink uses for OpenFeel's "multi-device" audio entry.
pub(super) const AUDIO_MULTI_DEVICE_APP: u8 = 7;
/// Wire value of multipoint on / "multi-device".
pub(super) const AUDIO_MULTIPOINT_WIRE: u8 = 4;

/// EQ app value ↔ wire byte. The mapping is its own inverse.
const EQ_SWAP: [u8; 3] = [1, 0, 2];

const NOISE_MODES: [(NoiseMode, u8); 4] = [
    (NoiseMode::Anc, 1),
    (NoiseMode::Normal, 2),
    (NoiseMode::Transparency, 3),
    (NoiseMode::Wind, 4),
];

/// Payload byte indices (BODY byte 0 is the key) of the key action nibbles in
/// a [`key::KEYS`] report, in RoseLink order: left single/double/triple, right
/// single/double/triple.
pub(super) const KEY_ACTIONS: [(Side, Gesture, usize); 6] = [
    (Side::Left, Gesture::Single, 1),
    (Side::Left, Gesture::Double, 3),
    (Side::Left, Gesture::Triple, 5),
    (Side::Right, Gesture::Single, 11),
    (Side::Right, Gesture::Double, 13),
    (Side::Right, Gesture::Triple, 15),
];
/// Payload length that covers the left key group / all six actions.
pub(super) const KEYS_LEFT_LEN: usize = 6;
pub(super) const KEYS_ALL_LEN: usize = 16;

fn frame(head: u8, seq: u8, body: &[u8]) -> Frame {
    debug_assert!(body.len() <= usize::from(u8::MAX));
    let mut out = Vec::with_capacity(body.len() + HEADER_LEN + 1);
    out.push(head);
    out.push(seq);
    out.push(body.len() as u8);
    out.extend_from_slice(body);
    out.push(END);
    out
}

/// `FF SS LL BODY AA`.
pub(super) fn host_frame(seq: u8, body: &[u8]) -> Frame {
    frame(HOST_HEAD, seq, body)
}

/// `DD SS LL BODY AA`, as SportFeel sends it.
#[cfg(any(test, feature = "sim"))]
pub(super) fn device_frame(seq: u8, body: &[u8]) -> Frame {
    frame(DEVICE_HEAD, seq, body)
}

/// `FF 00 LL FA <ids> AA`.
pub(super) fn query_frame(ids: &[u8]) -> Frame {
    let mut body = Vec::with_capacity(ids.len() + 1);
    body.push(QUERY);
    body.extend_from_slice(ids);
    host_frame(0, &body)
}

/// Sequence byte and BODY of a complete host frame; `None` for anything else.
#[cfg(any(test, feature = "sim"))]
pub(super) fn parse_host_frame(frame: &[u8]) -> Option<(u8, &[u8])> {
    let len = frame_len(frame)?;
    (len == frame.len() && frame[0] == HOST_HEAD).then(|| (frame[1], body(frame, len)))
}

/// Length of the complete `?? SS LL BODY AA` frame at the start of `buf`.
pub(super) fn frame_len(buf: &[u8]) -> Option<usize> {
    let len = HEADER_LEN + usize::from(*buf.get(2)?) + 1;
    (buf.get(len - 1) == Some(&END)).then_some(len)
}

/// BODY of the frame of length `len` at the start of `buf`.
pub(super) fn body(buf: &[u8], len: usize) -> &[u8] {
    &buf[HEADER_LEN..len - 1]
}

/// Key under which the device reports `capability`, which is also the id
/// that queries it. `None` when the family has no readback for it.
pub(super) fn report_key(capability: Capability) -> Option<u8> {
    match capability {
        Capability::Battery => Some(key::BATTERY),
        Capability::Firmware => Some(key::FIRMWARE),
        Capability::NoiseMode => Some(key::NOISE_MODE),
        Capability::AncLevel => Some(key::ANC_LEVEL),
        Capability::TransparencyLevel => Some(key::TRANS_LEVEL),
        Capability::EqPreset => Some(key::EQ),
        Capability::GameMode => Some(key::GAME),
        Capability::Multipoint | Capability::AudioMode => Some(key::AUDIO),
        Capability::TouchEnabled => Some(key::TOUCH),
        Capability::TouchActions => Some(key::KEYS),
        Capability::EarDetection => Some(key::EAR_DETECTION),
        Capability::PromptVolume => Some(key::PROMPT_VOLUME),
        Capability::SpatialAudio => Some(key::SPATIAL_AUDIO),
        Capability::GainLevel => Some(key::GAIN_LEVEL),
        Capability::PromptLanguage => Some(key::LANGUAGE_QUERY),
        Capability::FindDevice
        | Capability::AncCycle
        | Capability::CustomEq
        | Capability::BassBoost
        | Capability::HearingProtection
        | Capability::HideSearch
        | Capability::EarAdaptive
        | Capability::TapControl
        | Capability::IndependentMic
        | Capability::TimeSync => None,
    }
}

/// Wire byte of a noise mode; `None` for modes RS Common does not have.
pub(super) fn noise_wire(mode: NoiseMode) -> Option<u8> {
    NOISE_MODES.iter().find(|(m, _)| *m == mode).map(|&(_, wire)| wire)
}

pub(super) fn noise_mode(wire: u8) -> Option<NoiseMode> {
    NOISE_MODES.iter().find(|&&(_, w)| w == wire).map(|&(mode, _)| mode)
}

pub(super) fn eq_wire(app: u8) -> Option<u8> {
    EQ_SWAP.get(usize::from(app)).copied()
}

pub(super) fn eq_app(wire: u8) -> Option<u8> {
    eq_wire(wire)
}

/// Audio wire value of an app value: 0..=3 as is, OpenFeel's "multi-device"
/// is the multipoint byte.
pub(super) fn audio_wire(app: u8) -> Option<u8> {
    match app {
        AUDIO_MULTI_DEVICE_APP => Some(AUDIO_MULTIPOINT_WIRE),
        0..=3 => Some(app),
        _ => None,
    }
}

pub(super) fn audio_app(wire: u8) -> u8 {
    if wire == AUDIO_MULTIPOINT_WIRE { AUDIO_MULTI_DEVICE_APP } else { wire }
}

/// Wire byte of "on" for a switch key: touch and ear detection use `00` on /
/// `01` off, game mode and spatial audio `01` on / `00` off.
const fn on_wire(key: u8) -> u8 {
    match key {
        key::TOUCH | key::EAR_DETECTION => 0,
        _ => 1,
    }
}

/// Wire byte of the switch `key`.
pub(super) fn switch_wire(key: u8, on: bool) -> u8 {
    let on_wire = on_wire(key);
    if on { on_wire } else { 1 - on_wire }
}

/// Whether the value nibble of a report of the switch `key` means on.
pub(super) fn switch_is_on(key: u8, nibble: u8) -> bool {
    nibble == on_wire(key)
}

pub(super) fn language_wire(language: PromptLanguage) -> u8 {
    match language {
        PromptLanguage::Chinese => 0x00,
        PromptLanguage::English => 0x01,
    }
}

pub(super) fn find_wire(target: FindTarget) -> u8 {
    match target {
        FindTarget::Left => 0x01,
        FindTarget::Right => 0x02,
        FindTarget::Both => 0x03,
        FindTarget::Stop => 0x04,
    }
}

/// Slot byte of `01 <slot> 0<action>`: left single/double/triple/long =
/// 01/02/03/04, right = 11/12/13/14.
pub(super) fn touch_slot_key(slot: TouchSlot) -> u8 {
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
    base + offset
}

/// The slot whose byte in a setter is `slot_key`.
#[cfg(any(test, feature = "sim"))]
pub(super) fn touch_slot(slot_key: u8) -> Option<TouchSlot> {
    let sides = [Side::Left, Side::Right];
    let gestures = [Gesture::Single, Gesture::Double, Gesture::Triple, Gesture::Long];
    sides
        .into_iter()
        .flat_map(|side| gestures.into_iter().map(move |gesture| TouchSlot { side, gesture }))
        .find(|slot| touch_slot_key(*slot) == slot_key)
}
