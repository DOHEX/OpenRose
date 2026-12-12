use std::fmt;

use crate::families;
use crate::models::{Capability, Family, ModelSpec};
use crate::types::{Command, Event};

/// One complete write to the control characteristic or SPP socket.
pub type Frame = Vec<u8>;

/// GATT / SPP endpoints and pacing for a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transport {
    pub service: &'static str,
    pub write: &'static str,
    pub notify: &'static str,
    /// Gap the session waits after a write completes before the next one.
    pub write_gap_ms: u32,
    pub spp_uuid: Option<&'static str>,
}

/// One handshake write. `delay_ms` is waited after the previous step's write
/// completes, on top of [`Transport::write_gap_ms`] (e.g. Cambrian re-sends
/// `getInfo` after 500 ms, [`crate::InitExtra::Resend`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitStep {
    pub frame: Frame,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The model's configuration does not expose this capability.
    NotOffered(Capability),
    /// The family has no known wire encoding for this request.
    NoEncoding(&'static str),
    /// The value is outside what the model offers.
    InvalidValue(&'static str),
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOffered(c) => write!(f, "model does not offer {c:?}"),
            Self::NoEncoding(what) => write!(f, "no known encoding for {what}"),
            Self::InvalidValue(what) => write!(f, "invalid value for {what}"),
        }
    }
}

impl std::error::Error for EncodeError {}

/// Encoder/decoder bound to one model. Stateful: it may hold a sequence
/// number and a reassembly buffer.
pub trait Codec: Send {
    fn model(&self) -> &'static ModelSpec;

    fn transport(&self) -> Transport;

    /// The handshake RoseLink sends after subscribing to notifications.
    fn init_sequence(&mut self) -> Vec<InitStep>;

    /// Frames that change state. Fails without side effects (sequence numbers
    /// are not consumed on error).
    fn encode(&mut self, command: &Command) -> Result<Vec<Frame>, EncodeError>;

    /// Frames that make the device report the given capabilities again.
    /// Families with batch queries return one frame for all of them.
    fn query(&mut self, capabilities: &[Capability]) -> Result<Vec<Frame>, EncodeError>;

    /// Feeds bytes from one notification or socket read; returns every event
    /// completed by them, in wire order.
    fn feed(&mut self, chunk: &[u8]) -> Vec<Event>;

    /// Drops reassembly state and resets sequence numbers (on disconnect).
    fn reset(&mut self);
}

/// Builds the codec for a registered model.
pub fn codec_for(model: &'static ModelSpec) -> Box<dyn Codec> {
    match model.family {
        Family::F8(handler) => families::f8::codec(model, handler),
        Family::Zt(sender) => families::zt::codec(model, sender),
        Family::RsCommon => families::rs_common::codec(model),
        Family::RsCommonV2(_) => families::rs_common_v2::codec(model),
    }
}
