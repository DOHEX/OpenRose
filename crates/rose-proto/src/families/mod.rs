//! One module per protocol family. Each exposes
//! `pub fn codec(model: &'static ModelSpec) -> Box<dyn Codec>`.

pub mod f8;
pub mod rs_common;
pub mod rs_common_v2;
pub mod zt;
