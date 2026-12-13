//! Codecs for the four RoseLink control protocol families, and the table of
//! registered models ([`models`]) they serve.
//!
//! The crate is pure: no IO, no timers, no threads. A session layer owns the
//! transport and the send queue; it asks a [`Codec`] for frames and feeds it
//! the bytes that arrive on the notify characteristic or SPP socket.
//!
//! Values in [`Command`] and [`Event`] are *semantic*: enumerations use the
//! RoseLink app value listed in the model's [`ModelSpec`] option lists, and
//! levels use the value the RoseLink UI shows. Each family converts them to
//! and from wire bytes, including per-model quirks.

pub mod adv;
mod codec;
pub mod families;
pub mod models;
#[cfg(feature = "sim")]
pub mod sim;
mod types;

pub use codec::{Codec, EncodeError, Frame, InitStep, Transport, codec_for};
pub use models::{
    BatterySlot, Capability, EarType, F8Handler, Family, InitExtra, ModelSpec, OptionValue,
    RsCommonV2Handler, Threshold, ZtSender,
};
pub use types::{
    BatteryCell, Command, Event, FindTarget, Gesture, LocalTime, NoiseMode, PromptLanguage, Side,
    SpatialContent, SpatialMode, TouchSlot,
};
