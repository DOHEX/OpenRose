//! One module per protocol family. Each exposes
//! `pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec>`.

pub mod f8;
pub mod rs_common;
pub mod rs_common_v2;
pub mod zt;

/// 8-bit wrapping sum, the checksum ZT and RS Common V2 frames carry.
pub fn sum8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, b| sum.wrapping_add(*b))
}
