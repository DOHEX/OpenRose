//! Codecs for the four RoseLink control protocol families.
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
mod spec;
mod types;

pub use codec::{Codec, EncodeError, Frame, InitStep, Transport, codec_for};
pub use spec::{BatterySlot, Capability, EarType, Family, ModelSpec, OptionValue, Threshold};
pub use types::{
    BatteryCell, Command, Event, FindTarget, Gesture, LocalTime, NoiseMode, PromptLanguage, Side,
    SpatialContent, SpatialMode, TouchSlot,
};
