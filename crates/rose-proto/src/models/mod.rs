//! The registered RoseLink headphone configurations ([`MODELS`], one
//! [`ModelSpec`] per **Model** or **Branch**) and their lookups.
//!
//! `generated.rs` is written by `cargo xtask gen-models` from the rose_reverse
//! research data (RoseLink 3.8.7 headphone configurations plus Magician from
//! 3.8.0) and committed. Every spec is also a named constant (`EARFREE_I5`,
//! `OPENFREE_0B0A0A0D`), so tests build on the shipped data.

mod spec;
#[rustfmt::skip]
mod generated;
#[cfg(test)]
mod tests;

pub use generated::*;
pub use spec::{
    BatterySlot, Capability, EarType, F8Handler, Family, InitExtra, ModelSpec, OptionValue,
    RsCommonV2Handler, Threshold, ZtSender,
};

use crate::adv::PREFIX_LENGTHS;

/// All specs of one RoseLink `RDeviceType` enum name (e.g. `EARFREE_I5`).
///
/// Configurations whose options vary by advertised prefix (OpenFeel, OpenFun)
/// have one spec per branch (`ModelSpec::branch`), so the slice can hold more
/// than one entry; it is empty for unknown ids. Branches of one id are
/// contiguous in [`MODELS`].
pub fn by_id(id: &str) -> &'static [ModelSpec] {
    let Some(start) = MODELS.iter().position(|m| m.id == id) else {
        return &[];
    };
    let len = MODELS[start..].iter().take_while(|m| m.id == id).count();
    &MODELS[start..start + len]
}

/// The spec of one branch: `branch` is `None` for single-branch configurations,
/// else the branch prefix (e.g. `Some("0b0a0a0d")`).
pub fn by_key(id: &str, branch: Option<&str>) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|m| m.id == id && m.branch == branch)
}

/// Identifies a model from normalized manufacturer-data hex (see
/// [`crate::adv::manufacturer_hex`]) with RoseLink's longest-prefix rule:
/// the first 12, then 8, then 6 hex characters are compared with registered
/// prefixes of exactly that length. Case-insensitive.
///
/// RoseLink's generic RS-Common / RS-Common-v2 debug configs (`0a0b0a0b`,
/// `0a0b0a0c`) are not registered, so they never match.
pub fn identify(manufacturer_hex: &str) -> Option<&'static ModelSpec> {
    identify_in(MODELS, manufacturer_hex)
}

fn identify_in<'a>(models: &'a [ModelSpec], hex: &str) -> Option<&'a ModelSpec> {
    for len in PREFIX_LENGTHS {
        let Some(head) = hex.get(..len) else { continue };
        let hit = models
            .iter()
            .find(|m| m.prefixes.iter().any(|p| p.len() == len && p.eq_ignore_ascii_case(head)));
        if hit.is_some() {
            return hit;
        }
    }
    None
}
