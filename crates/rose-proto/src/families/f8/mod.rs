//! F8 family: AGATE, AGATE X, CERAMICS, CERAMICS-X, CERAMICS-X-7034, EXPLORER.
//!
//! Spec: `rose_reverse/docs/families/f8.md` plus the per-model documents. Every
//! statement here comes from static analysis of RoseLink 3.8.0; no F8 headset
//! has been captured on the air, so all receive layouts are unverified.
//!
//! Wire format (transmit): `HDR0 CMD 01 00 LEN DATA…`, `HDR0 = 00` except
//! `getKey` (`02`). No checksum, no sequence number, no escaping
//! (`F8Sender.transform` is the identity).
//!
//! Wire format (receive): `?? (27|28) ?? LEN_HI LEN_LO TYPE …` (`total = 5 + LEN`).
//! RoseLink 3.8.7 checks only byte 1 and never reads the length; this module
//! needs `LEN` to cut a byte stream into frames.
//! Frames are reassembled across [`Codec::feed`] calls so byte-stream transports
//! (RFCOMM/SPP) work identically to GATT notifications.
//!
//! RoseLink wires three receive-handler groups; they differ in what they
//! decode, which this module reproduces:
//!
//! | group | models | differences |
//! |---|---|---|
//! | `Agate` | AGATE, AGATE X, CERAMICS | no case battery, compact 6-value key record, ANC/ear-detection/language/levels/prompt volume/touch switch notifications have no handler |
//! | `CeramicsX` | CERAMICS-X, CERAMICS-X-7034 | case battery, 8-value key record, ANC/levels mapped, touch switch has no handler |
//! | `Explorer` | EXPLORER | as `CeramicsX`, but the ANC notification maps differently and the touch switch is decoded |
//!
//! Notifications whose handler RoseLink leaves as a thrower decode to
//! [`Event::Unknown`] instead of being interpreted.

mod decode;
mod encode;
#[cfg(test)]
mod tests;

use crate::{
    Capability, Codec, Command, EncodeError, Event, Frame, InitStep, ModelSpec, Transport,
};

const SERVICE: &str = "0000fdb3-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "0000ff16-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "0000ff17-0000-1000-8000-00805f9b34fb";
/// RoseLink's default gap between writes (BleConnector on OHOS uses 350 ms).
const WRITE_GAP_MS: u32 = 100;

/// Query / notification types (byte5 of a frame, last byte of a query).
pub(crate) mod tag {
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

/// Receive-handler group RoseLink binds to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handler {
    Agate,
    CeramicsX,
    Explorer,
}

impl Handler {
    fn of(model: &ModelSpec) -> Self {
        match model.id {
            "AGATE" | "AGATE_X" | "CERAMICS" => Self::Agate,
            "CERAMICS_X" | "CERAMICS_X_7034" => Self::CeramicsX,
            "EXPLORER" => Self::Explorer,
            other => panic!("`{other}` is not a known F8 model"),
        }
    }

    /// Query targets RoseLink's `sendInitCommands` sends, in order. AGATE,
    /// AGATE X and CERAMICS use the 11-query `CeramicsDeviceConfig` target;
    /// the other three share EXPLORER's 12-query target (one extra
    /// `getEarLanguage`).
    fn init_tags(self) -> &'static [u8] {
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
}

struct F8Codec {
    model: &'static ModelSpec,
    handler: Handler,
    rx: decode::Reassembler,
}

/// Builds the codec for an F8 model.
///
/// # Panics
///
/// If `model.id` is not one of the six F8 configurations: the per-model
/// quirks cannot be guessed, and the registry only lists these six.
pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec> {
    Box::new(F8Codec { model, handler: Handler::of(model), rx: decode::Reassembler::default() })
}

impl Codec for F8Codec {
    fn model(&self) -> &'static ModelSpec {
        self.model
    }

    fn transport(&self) -> Transport {
        Transport {
            service: SERVICE,
            write: WRITE,
            notify: NOTIFY,
            write_gap_ms: WRITE_GAP_MS,
            // Only CERAMICS-X-7034 and EXPLORER allow SPP.
            spp_uuid: self.model.spp_uuid.filter(|_| self.model.spp_allowed),
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        self.handler
            .init_tags()
            .iter()
            .map(|&t| InitStep { frame: encode::query_frame(t), delay_ms: 0 })
            .collect()
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        encode::encode(self.model, self.handler, command)
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        encode::query(self.model, capabilities)
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        self.rx.feed(self.model, self.handler, chunk)
    }

    fn reset(&mut self) {
        self.rx.clear();
    }
}
