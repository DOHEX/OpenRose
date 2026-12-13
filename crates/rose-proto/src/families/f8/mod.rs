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
//! needs `LEN` to cut a byte stream into frames. Both formats and the command
//! and type tables live in `wire`.
//! Frames are reassembled across [`Codec::feed`] calls so byte-stream transports
//! (RFCOMM/SPP) work identically to GATT notifications.
//!
//! RoseLink wires three receive-handler groups ([`F8Handler`]); they differ in
//! what they decode, which this module reproduces:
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
#[cfg(feature = "sim")]
pub(crate) mod sim;
#[cfg(test)]
mod tests;
mod wire;

use crate::{
    Capability, Codec, Command, EncodeError, Event, F8Handler, Frame, InitStep, ModelSpec,
    Transport,
};

const SERVICE: &str = "0000fdb3-0000-1000-8000-00805f9b34fb";
const WRITE: &str = "0000ff16-0000-1000-8000-00805f9b34fb";
const NOTIFY: &str = "0000ff17-0000-1000-8000-00805f9b34fb";
/// RoseLink's default gap between writes (BleConnector on OHOS uses 350 ms).
const WRITE_GAP_MS: u32 = 100;

struct F8Codec {
    model: &'static ModelSpec,
    handler: F8Handler,
    rx: decode::Reassembler,
}

/// Builds the codec for an F8 model bound to `handler`.
pub fn codec(model: &'static ModelSpec, handler: F8Handler) -> Box<dyn Codec> {
    Box::new(F8Codec { model, handler, rx: decode::Reassembler::default() })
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
            spp_uuid: self.model.spp_uuid.filter(|_| self.model.spp_allowed),
        }
    }

    fn init_sequence(&mut self) -> Vec<InitStep> {
        self.handler
            .init_tags()
            .iter()
            .map(|&t| InitStep { frame: wire::query_frame(t), delay_ms: 0 })
            .collect()
    }

    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError> {
        encode::encode(self.handler, command)
    }

    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError> {
        encode::query(capabilities)
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Event> {
        self.rx.feed(self.model, self.handler, chunk)
    }

    fn reset(&mut self) {
        self.rx.clear();
    }
}
