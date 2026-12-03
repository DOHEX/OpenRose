//! Pure device → model matching, shared by every backend.

use rose_proto::ModelSpec;
use rose_proto::adv::manufacturer_hex;
use rose_registry::{MODELS, identify};
use rose_session::Mac;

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

/// Splits a raw BLE manufacturer-data blob (little-endian 16-bit company ID
/// followed by payload, as returned by CoreBluetooth) into `(company_id, payload)`.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn parse_manufacturer_blob(raw: &[u8]) -> Option<(u16, &[u8])> {
    if raw.len() < 2 {
        return None;
    }
    let company_id = u16::from_le_bytes([raw[0], raw[1]]);
    Some((company_id, &raw[2..]))
}

/// A paired Classic Bluetooth device known to the host (used on macOS to map
/// CoreBluetooth peripheral UUIDs to Classic MAC addresses).
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PairedClassic {
    pub mac: Mac,
    pub name: Option<String>,
}

/// Matches a BLE peripheral to a single paired Classic device.
///
/// 1. Exact normalized Bluetooth name match (returns `None` if multiple paired
///    devices share that name, so two identical headsets are never confused).
/// 2. Otherwise, when `model` is known, matches paired devices whose name
///    identifies as the same model (or matches the model's internal/display
///    name); again returns `None` when more than one candidate matches.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn match_classic_mac(
    name: Option<&str>,
    model: Option<&'static ModelSpec>,
    paired: &[PairedClassic],
) -> Option<Mac> {
    if let Some(ble_name) = name {
        let wanted = normalize(ble_name);
        if !wanted.is_empty() {
            let mut hits = paired.iter().filter(|p| {
                p.name.as_deref().is_some_and(|n| normalize(n) == wanted)
            });
            if let Some(first) = hits.next() {
                return hits.next().is_none().then_some(first.mac);
            }
        }
    }
    let model = model?;
    let m_internal = normalize(model.internal_name);
    let m_display = normalize(model.display_name);
    let mut hits = paired.iter().filter(|p| {
        let Some(p_name) = p.name.as_deref() else {
            return false;
        };
        if identify_name(p_name) == Some(model) {
            return true;
        }
        let norm = normalize(p_name);
        let stripped = norm.strip_prefix("rose").unwrap_or(&norm);
        !stripped.is_empty() && (stripped == m_internal || stripped == m_display)
    });
    let first = hits.next()?;
    hits.next().is_none().then_some(first.mac)
}

/// Normalizes a Bluetooth UUID string (4-char 16-bit, 8-char 32-bit, or full
/// 128-bit UUID) into canonical lowercase `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`
/// form for comparing CoreBluetooth `CBUUID.UUIDString` values.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn canonical_uuid(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() == 4 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return format!("0000{}-0000-1000-8000-00805f9b34fb", trimmed.to_ascii_lowercase());
    }
    if trimmed.len() == 8 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return format!("{}-0000-1000-8000-00805f9b34fb", trimmed.to_ascii_lowercase());
    }
    trimmed.to_ascii_lowercase()
}

/// Extracts a Bluetooth MAC address from a system audio/device identifier such
/// as macOS CoreAudio UIDs (`"AA-BB-CC-DD-EE-FF:output"`) or Windows PnP /
/// endpoint IDs (`"BTHENUM\\DEV_AABBCCDDEEFF..."`, `"Bluetooth#Bluetooth...-aa:bb:cc:dd:ee:ff"`).
#[cfg_attr(not(any(target_os = "macos", target_os = "windows", test)), allow(dead_code))]
pub(crate) fn extract_mac_from_id(id: &str) -> Option<Mac> {
    let bytes = id.as_bytes();
    // Pass 1: separated 17-char MAC (`AA:BB:CC:DD:EE:FF` or `AA-BB-CC-DD-EE-FF`).
    if bytes.len() >= 17 {
        for i in 0..=bytes.len() - 17 {
            let sep = bytes[i + 2];
            if (sep == b':' || sep == b'-')
                && [5, 8, 11, 14].into_iter().all(|off| bytes[i + off] == sep)
                && [0, 1, 3, 4, 6, 7, 9, 10, 12, 13, 15, 16]
                    .into_iter()
                    .all(|off| bytes[i + off].is_ascii_hexdigit())
                && let Ok(mac) = id[i..i + 17].replace('-', ":").parse::<Mac>()
            {
                return Some(mac);
            }
        }
    }
    // Pass 2: contiguous 12-hex-digit MAC after common Windows Bluetooth markers
    // (`DEV_`, `BluetoothLE#BluetoothLE...`, `BTHHFENUM\...&<mac>_`).
    let upper = id.to_ascii_uppercase();
    if let Some(pos) = upper.find("DEV_")
        && let Some(mac) = first_12_hex_mac(&upper[pos + 4..])
    {
        return Some(mac);
    }
    if (upper.contains("BTHENUM\\") || upper.contains("BTHHFENUM\\"))
        && let Some(instance) = upper.rsplit('\\').next()
        && let Some(mac) = first_12_hex_mac(instance)
    {
        return Some(mac);
    }
    None
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows", test)), allow(dead_code))]
fn first_12_hex_mac(s: &str) -> Option<Mac> {
    let bytes = s.as_bytes();
    if bytes.len() < 12 {
        return None;
    }
    for i in 0..=bytes.len() - 12 {
        let before_ok = i == 0 || !bytes[i - 1].is_ascii_hexdigit();
        let after_ok = i + 12 == bytes.len() || !bytes[i + 12].is_ascii_hexdigit();
        if before_ok
            && after_ok
            && bytes[i..i + 12].iter().all(|b| b.is_ascii_hexdigit())
        {
            let mut out = [0u8; 6];
            for (idx, b) in out.iter_mut().enumerate() {
                *b = u8::from_str_radix(&s[i + idx * 2..i + idx * 2 + 2], 16).ok()?;
            }
            return Some(Mac(out));
        }
    }
    None
}

/// Converts a 48-bit Windows Bluetooth address (`u64`, big-endian octets) to a [`Mac`].
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn mac_from_u64(addr: u64) -> Mac {
    Mac([
        ((addr >> 40) & 0xff) as u8,
        ((addr >> 32) & 0xff) as u8,
        ((addr >> 24) & 0xff) as u8,
        ((addr >> 16) & 0xff) as u8,
        ((addr >> 8) & 0xff) as u8,
        (addr & 0xff) as u8,
    ])
}

/// Converts a [`Mac`] to a 48-bit Windows Bluetooth address (`u64`).
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn mac_to_u64(mac: Mac) -> u64 {
    let [b0, b1, b2, b3, b4, b5] = mac.0;
    ((u64::from(b0)) << 40)
        | ((u64::from(b1)) << 32)
        | ((u64::from(b2)) << 24)
        | ((u64::from(b3)) << 16)
        | ((u64::from(b4)) << 8)
        | u64::from(b5)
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

    #[test]
    fn parses_corebluetooth_manufacturer_blob() {
        let raw = [0x52, 0x53, 0x00, 0x01, 0x00, 0x01, 0xaa];
        let (cid, payload) = parse_manufacturer_blob(&raw).unwrap();
        assert_eq!(cid, 0x5352);
        assert_eq!(payload, &I5_PAYLOAD);
        assert!(parse_manufacturer_blob(&[0x52]).is_none());
    }

    #[test]
    fn matches_unique_paired_classic_mac_and_rejects_ambiguous_candidates() {
        let i5 = identify_name("EARFREE i5").unwrap();
        let mac_a: Mac = "AA:BB:CC:DD:EE:01".parse().unwrap();
        let mac_b: Mac = "AA:BB:CC:DD:EE:02".parse().unwrap();
        let paired_one = vec![PairedClassic { mac: mac_a, name: Some("ROSE EARFREE i5".into()) }];
        assert_eq!(match_classic_mac(Some("ROSE EARFREE i5"), Some(i5), &paired_one), Some(mac_a));
        assert_eq!(match_classic_mac(None, Some(i5), &paired_one), Some(mac_a));

        let paired_two = vec![
            PairedClassic { mac: mac_a, name: Some("ROSE EARFREE i5".into()) },
            PairedClassic { mac: mac_b, name: Some("EARFREE i5".into()) },
        ];
        // Exact name matches only mac_a, while model-only lookup is ambiguous.
        assert_eq!(match_classic_mac(Some("ROSE EARFREE i5"), Some(i5), &paired_two), Some(mac_a));
        assert_eq!(match_classic_mac(None, Some(i5), &paired_two), None);

        let paired_same = vec![
            PairedClassic { mac: mac_a, name: Some("ROSE EARFREE i5".into()) },
            PairedClassic { mac: mac_b, name: Some("ROSE EARFREE i5".into()) },
        ];
        assert_eq!(match_classic_mac(Some("ROSE EARFREE i5"), Some(i5), &paired_same), None);
    }

    #[test]
    fn canonicalizes_short_and_full_bluetooth_uuids() {
        assert_eq!(canonical_uuid("FE95"), "0000fe95-0000-1000-8000-00805f9b34fb");
        assert_eq!(canonical_uuid("0000FE95"), "0000fe95-0000-1000-8000-00805f9b34fb");
        assert_eq!(
            canonical_uuid("0000FE95-0000-1000-8000-00805F9B34FB"),
            "0000fe95-0000-1000-8000-00805f9b34fb"
        );
    }

    #[test]
    fn extracts_mac_from_macos_and_windows_audio_ids() {
        let expected: Mac = "AA:BB:CC:DD:EE:FF".parse().unwrap();
        assert_eq!(extract_mac_from_id("aa-bb-cc-dd-ee-ff:output"), Some(expected));
        assert_eq!(extract_mac_from_id("AA:BB:CC:DD:EE:FF:input"), Some(expected));
        assert_eq!(
            extract_mac_from_id(
                r"BTHENUM\{0000110b-0000-1000-8000-00805f9b34fb}_VID&00010094\7&1234&0&AABBCCDDEEFF_C00000000"
            ),
            Some(expected)
        );
        assert_eq!(
            extract_mac_from_id(r"BTHHFENUM\BthHFPAudio\8&2345&0&AABBCCDDEEFF"),
            Some(expected)
        );
        assert_eq!(extract_mac_from_id("BuiltInSpeakerDevice"), None);
    }

    #[test]
    fn windows_bluetooth_u64_round_trips() {
        let mac: Mac = "12:34:56:78:9A:BC".parse().unwrap();
        let raw = mac_to_u64(mac);
        assert_eq!(raw, 0x1234_5678_9abc);
        assert_eq!(mac_from_u64(raw), mac);
    }
}
