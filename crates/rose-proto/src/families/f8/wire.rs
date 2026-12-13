//! F8 wire format and key table, read by the host codec (`encode`, `decode`)
//! and by the simulated headphone.
//!
//! Transmit: `HDR0 CMD 01 00 LEN DATA…`, `HDR0 = 00` except `getKey` (`02`).
//! No checksum, no sequence number, no escaping (`F8Sender.transform` is the
//! identity).
//!
//! Receive: `?? (27|28) ?? LEN_HI LEN_LO TYPE …` (`total = 5 + LEN`).

use super::F8Handler;
use crate::{Capability, Frame, Gesture, Side, TouchSlot};

/// First byte of every frame the host sends, except [`HDR_GET_KEY`].
pub(super) const HDR: u8 = 0x00;
/// `getKey` is the only frame with another first byte; do not normalize it.
pub(super) const HDR_GET_KEY: u8 = 0x02;

/// Bytes before the data of a transmit frame, and before the type byte of a
/// receive frame.
pub(super) const HEADER_LEN: usize = 5;
/// Index of the notification type byte in a receive frame.
pub(super) const RX_TAG_AT: usize = 5;

/// Command bytes (byte 1 of a transmit frame).
pub(super) mod cmd {
    pub const EQ: u8 = 0x20;
    pub const TOUCH_ACTION: u8 = 0x22;
    pub const GAME_MODE: u8 = 0x25;
    pub const EAR_DETECTION: u8 = 0x26;
    pub const QUERY: u8 = 0x27;
    pub const EAR_LANGUAGE: u8 = 0x29;
    pub const FIND: u8 = 0x2A;
    pub const AUDIO_MODE: u8 = 0x2B;
    pub const NOISE_MODE: u8 = 0x2C;
    pub const ANC_LEVEL: u8 = 0x30;
    pub const TRANSPARENCY_LEVEL: u8 = 0x31;
    pub const PROMPT_VOLUME: u8 = 0x32;
    pub const TOUCH_SWITCH: u8 = 0x33;
}

/// Query / notification types (byte 5 of a frame, last byte of a query).
pub(super) mod tag {
    pub const BATTERY: u8 = 0x01;
    pub const FIRMWARE: u8 = 0x02;
    pub const EQ: u8 = 0x04;
    pub const KEYS: u8 = 0x05;
    pub const GAME_MODE: u8 = 0x08;
    pub const EAR_DETECTION: u8 = 0x09;
    pub const EAR_LANGUAGE: u8 = 0x0A;
    pub const AUDIO_MODE: u8 = 0x0B;
    pub const NOISE_MODE: u8 = 0x0C;
    pub const ANC_LEVEL: u8 = 0x11;
    pub const TRANSPARENCY_LEVEL: u8 = 0x12;
    pub const PROMPT_VOLUME: u8 = 0x13;
    pub const TOUCH_SWITCH: u8 = 0x16;
}

/// The query type that reads each Capability, which is also the type of the
/// notification that reports it. F8 has one query per notification type, so
/// `Multipoint` and `AudioMode` share `0B`. `FindDevice` has no status query.
const QUERIES: [(Capability, u8); 14] = [
    (Capability::Battery, tag::BATTERY),
    (Capability::Firmware, tag::FIRMWARE),
    (Capability::NoiseMode, tag::NOISE_MODE),
    (Capability::AncLevel, tag::ANC_LEVEL),
    (Capability::TransparencyLevel, tag::TRANSPARENCY_LEVEL),
    (Capability::EqPreset, tag::EQ),
    (Capability::GameMode, tag::GAME_MODE),
    (Capability::Multipoint, tag::AUDIO_MODE),
    (Capability::AudioMode, tag::AUDIO_MODE),
    (Capability::TouchEnabled, tag::TOUCH_SWITCH),
    (Capability::TouchActions, tag::KEYS),
    (Capability::EarDetection, tag::EAR_DETECTION),
    (Capability::PromptVolume, tag::PROMPT_VOLUME),
    (Capability::PromptLanguage, tag::EAR_LANGUAGE),
];

pub(super) fn query_tag(capability: Capability) -> Option<u8> {
    QUERIES.iter().find(|&&(c, _)| c == capability).map(|&(_, t)| t)
}

/// The Capabilities a notification of type `tag` reports.
#[cfg(any(test, feature = "sim"))]
pub(super) fn reported_capabilities(tag: u8) -> impl Iterator<Item = Capability> {
    QUERIES.into_iter().filter(move |&(_, t)| t == tag).map(|(c, _)| c)
}

/// The Capability a setter command writes. `AUDIO_MODE` is shared by
/// `AudioMode` and `Multipoint`; the codec decides which from the model.
#[cfg(any(test, feature = "sim"))]
pub(super) fn setter_capability(command: u8) -> Option<Capability> {
    Some(match command {
        cmd::EQ => Capability::EqPreset,
        cmd::TOUCH_ACTION => Capability::TouchActions,
        cmd::GAME_MODE => Capability::GameMode,
        cmd::EAR_DETECTION => Capability::EarDetection,
        cmd::EAR_LANGUAGE => Capability::PromptLanguage,
        cmd::FIND => Capability::FindDevice,
        cmd::AUDIO_MODE => Capability::AudioMode,
        cmd::NOISE_MODE => Capability::NoiseMode,
        cmd::ANC_LEVEL => Capability::AncLevel,
        cmd::TRANSPARENCY_LEVEL => Capability::TransparencyLevel,
        cmd::PROMPT_VOLUME => Capability::PromptVolume,
        cmd::TOUCH_SWITCH => Capability::TouchEnabled,
        _ => return None,
    })
}

/// `HDR0 CMD 01 00 LEN DATA…`. LEN is one byte; every known frame has LEN ≤ 3.
pub(super) fn tx_frame(hdr: u8, command: u8, data: &[u8]) -> Frame {
    let mut f = Vec::with_capacity(HEADER_LEN + data.len());
    f.extend_from_slice(&[hdr, command, 0x01, 0x00, data.len() as u8]);
    f.extend_from_slice(data);
    f
}

/// A transmit frame with the ordinary first byte.
pub(super) fn command_frame(command: u8, data: &[u8]) -> Frame {
    tx_frame(HDR, command, data)
}

/// `00 27 01 00 01 <tag>` (`02 27 …` for the key-binding query).
pub(super) fn query_frame(kind: u8) -> Frame {
    let hdr = if kind == tag::KEYS { HDR_GET_KEY } else { HDR };
    tx_frame(hdr, cmd::QUERY, &[kind])
}

/// A transmit frame cut into its fields.
#[cfg(any(test, feature = "sim"))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct TxFrame<'a> {
    pub hdr: u8,
    pub command: u8,
    pub data: &'a [u8],
}

/// Cuts one complete transmit frame; `None` when bytes 2/3 are not `01 00` or
/// LEN does not match the frame length.
#[cfg(any(test, feature = "sim"))]
pub(super) fn parse_tx(frame: &[u8]) -> Option<TxFrame<'_>> {
    let [hdr, command, 0x01, 0x00, len, data @ ..] = frame else { return None };
    (data.len() == usize::from(*len)).then_some(TxFrame { hdr: *hdr, command: *command, data })
}

/// Byte 0 and byte 2 of a receive frame; RoseLink never checks them, so the
/// values are the ones the documentation shows.
#[cfg(any(test, feature = "sim"))]
const RX_BYTE0: u8 = 0x00;
#[cfg(any(test, feature = "sim"))]
const RX_BYTE2: u8 = 0x01;
/// Byte 1 of the receive frames the documentation shows.
#[cfg(any(test, feature = "sim"))]
const RX_DOOR: u8 = 0x27;

/// A receive frame: `00 27 01 LEN_HI LEN_LO TYPE BODY…`, where LEN counts the
/// type byte and `body` (bytes from index 6).
#[cfg(any(test, feature = "sim"))]
pub(super) fn rx_frame(notification_tag: u8, body: &[u8]) -> Frame {
    let len = u16::try_from(1 + body.len()).expect("notification fits the 16-bit length");
    let mut f = Vec::with_capacity(HEADER_LEN + 1 + body.len());
    f.extend_from_slice(&[RX_BYTE0, RX_DOOR, RX_BYTE2]);
    f.extend_from_slice(&len.to_be_bytes());
    f.push(notification_tag);
    f.extend_from_slice(body);
    f
}

/// RoseLink's only frame check (3.8.7 `F8Receiver.process`): byte 1 is `27` or `28`.
fn is_door(b: u8) -> bool {
    b == 0x27 || b == 0x28
}

/// Index of the first frame start: any byte followed by `27`/`28`. Bytes 0
/// and 2 (`00|02`, `01` on the wire RoseLink sends) are not checked.
pub(super) fn find_frame_start(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| is_door(w[1]))
}

/// How many trailing bytes could begin a frame across chunks: the last byte
/// always can, since byte 0 is unchecked.
pub(super) fn trailing_prefix(buf: &[u8]) -> usize {
    buf.len().min(1)
}

/// `LEN` of a receive frame starting with `header` (at least [`HEADER_LEN`]
/// bytes): the bytes after the first five.
pub(super) fn rx_body_len(header: &[u8]) -> usize {
    usize::from(u16::from_be_bytes([header[3], header[4]]))
}

impl F8Handler {
    /// Query targets RoseLink's `sendInitCommands` sends, in order. AGATE,
    /// AGATE X and CERAMICS use the 11-query `CeramicsDeviceConfig` target;
    /// the other three share EXPLORER's 12-query target (one extra
    /// `getEarLanguage`).
    pub(super) fn init_tags(self) -> &'static [u8] {
        use tag::*;
        match self {
            Self::Agate => &[
                BATTERY,
                NOISE_MODE,
                EQ,
                GAME_MODE,
                AUDIO_MODE,
                FIRMWARE,
                KEYS,
                EAR_DETECTION,
                PROMPT_VOLUME,
                ANC_LEVEL,
                TOUCH_SWITCH,
            ],
            Self::CeramicsX | Self::Explorer => &[
                BATTERY,
                NOISE_MODE,
                EQ,
                GAME_MODE,
                AUDIO_MODE,
                FIRMWARE,
                KEYS,
                EAR_DETECTION,
                PROMPT_VOLUME,
                ANC_LEVEL,
                TOUCH_SWITCH,
                EAR_LANGUAGE,
            ],
        }
    }

    /// Whether RoseLink leaves the receive handler of this group a thrower
    /// for notifications of type `tag`; they stay [`crate::Event::Unknown`].
    pub(super) fn leaves_unhandled(self, notification_tag: u8) -> bool {
        matches!(
            (self, notification_tag),
            (
                Self::Agate,
                tag::EAR_DETECTION
                    | tag::EAR_LANGUAGE
                    | tag::NOISE_MODE
                    | tag::ANC_LEVEL
                    | tag::TRANSPARENCY_LEVEL
                    | tag::PROMPT_VOLUME
                    | tag::TOUCH_SWITCH
            ) | (Self::CeramicsX, tag::TOUCH_SWITCH)
        )
    }

    /// Frame length and byte index of every action code in the key-binding
    /// notification (type `05`). Each handler reads action codes from the low
    /// nibble of fixed bytes; slot assignment follows the order of RoseLink's
    /// index list and the transmit template's `SS` codes.
    ///
    /// * `Agate`: 13+ bytes. Byte pairs (7,8) (9,10) (11,12) are the
    ///   left/right single, double, long actions.
    /// * `CeramicsX` / `Explorer`: 31+ bytes. Eight 3-byte `SS 01 A` entries
    ///   start at byte 7 in `SS` order 01..08, so the action sits at byte 9,
    ///   12, 15, … 30 for slots left-single, right-single, left-double,
    ///   right-double, …
    pub(super) fn keys_layout(self) -> (usize, &'static [(Side, Gesture, usize)]) {
        match self {
            Self::Agate => (
                13,
                &[
                    (Side::Left, Gesture::Single, 7),
                    (Side::Left, Gesture::Double, 9),
                    (Side::Left, Gesture::Long, 11),
                    (Side::Right, Gesture::Single, 8),
                    (Side::Right, Gesture::Double, 10),
                    (Side::Right, Gesture::Long, 12),
                ],
            ),
            Self::CeramicsX | Self::Explorer => (
                31,
                &[
                    (Side::Left, Gesture::Single, 9),
                    (Side::Left, Gesture::Double, 15),
                    (Side::Left, Gesture::Triple, 21),
                    (Side::Left, Gesture::Long, 27),
                    (Side::Right, Gesture::Single, 12),
                    (Side::Right, Gesture::Double, 18),
                    (Side::Right, Gesture::Triple, 24),
                    (Side::Right, Gesture::Long, 30),
                ],
            ),
        }
    }
}

/// `SS` of the touch-binding template: left/right × single/double/triple/long
/// are `01/02, 03/04, 05/06, 07/08`.
pub(super) fn touch_slot_code(slot: TouchSlot) -> u8 {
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

/// The slot a touch-binding `SS` code addresses; the inverse of [`touch_slot_code`].
#[cfg(any(test, feature = "sim"))]
pub(super) fn touch_slot(code: u8) -> Option<TouchSlot> {
    let index = code.checked_sub(1).filter(|&i| i < 8)?;
    let gesture = match index / 2 {
        0 => Gesture::Single,
        1 => Gesture::Double,
        2 => Gesture::Triple,
        _ => Gesture::Long,
    };
    let side = if index % 2 == 0 { Side::Left } else { Side::Right };
    Some(TouchSlot { side, gesture })
}
