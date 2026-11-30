//! Pure device → model matching, shared by every backend.

use rose_proto::ModelSpec;
use rose_proto::adv::manufacturer_hex;
use rose_registry::{MODELS, identify};

/// Normalized manufacturer-data hex of an advertisement (see
/// [`rose_proto::adv::manufacturer_hex`]).
pub fn advert_hex(manufacturer_data: &[(u16, &[u8])]) -> String {
    manufacturer_hex(manufacturer_data)
}

/// Identifies a model from advertisement manufacturer data first, then from
/// the device name (for paired devices whose cached data is gone).
pub fn identify_device(
    name: Option<&str>,
    manufacturer_data: &[(u16, &[u8])],
) -> Option<&'static ModelSpec> {
    identify(&advert_hex(manufacturer_data)).or_else(|| name.and_then(identify_name))
}

/// Matches a Bluetooth name such as `ROSE EARFREE i5` against the registry's
/// `internal_name` / `display_name`, ignoring case, spaces, hyphens and a
/// leading `ROSE`. Returns a model only when the name selects exactly one
/// registry entry (branch specs of one configuration share a name, so they
/// stay ambiguous).
pub fn identify_name(name: &str) -> Option<&'static ModelSpec> {
    let wanted = normalize(name);
    let wanted = wanted.strip_prefix("rose").unwrap_or(&wanted);
    if wanted.is_empty() {
        return None;
    }
    let mut hits = MODELS
        .iter()
        .filter(|m| normalize(m.internal_name) == wanted || normalize(m.display_name) == wanted);
    let first = hits.next()?;
    hits.next().is_none().then_some(first)
}

fn normalize(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const I5_PAYLOAD: [u8; 5] = [0x00, 0x01, 0x00, 0x01, 0xaa];

    #[test]
    fn manufacturer_data_identifies_i5() {
        let m = identify_device(None, &[(0x5352, &I5_PAYLOAD)]).unwrap();
        assert_eq!(m.id, "EARFREE_I5");
    }

    #[test]
    fn manufacturer_data_wins_over_name() {
        let m = identify_device(Some("Some Speaker"), &[(0x5352, &I5_PAYLOAD)]).unwrap();
        assert_eq!(m.id, "EARFREE_I5");
    }

    #[test]
    fn name_identifies_cached_device_without_manufacturer_data() {
        let m = identify_device(Some("ROSE EARFREE i5"), &[]).unwrap();
        assert_eq!(m.id, "EARFREE_I5");
        assert_eq!(identify_name("earfree-i5").unwrap().id, "EARFREE_I5");
    }

    #[test]
    fn unknown_devices_do_not_match() {
        assert!(identify_device(Some("JBL Flip 6"), &[(0x004c, &[0x10, 0x05])]).is_none());
        assert!(identify_device(None, &[]).is_none());
        assert!(identify_name("ROSE").is_none());
        assert!(identify_name("").is_none());
    }

    #[test]
    fn branch_specs_sharing_a_name_stay_ambiguous() {
        let branched = MODELS.iter().find(|m| m.branch.is_some()).unwrap();
        assert!(identify_name(branched.internal_name).is_none());
    }
}
