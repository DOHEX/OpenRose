//! The two i5 protocol pieces the spike needs: the `getInfo` frame and the
//! `0101` battery notification. Hand-rolled because the ZT codec in
//! `rose-proto` is being written in parallel.

/// BLE control service, `7777` write, `8888` notify
/// (rose_reverse docs/families/zt.md "默认传输").
pub const SERVICE_UUID: &str = "011bf5da-0000-1000-8000-00805f9b34fb";
pub const WRITE_UUID: &str = "00007777-0000-1000-8000-00805f9b34fb";
pub const NOTIFY_UUID: &str = "00008888-0000-1000-8000-00805f9b34fb";

/// Normalized manufacturer-data prefix of the retail i5.
pub const ADV_PREFIX: &str = "525300010001";

/// Paired i5 of the development machine, the fallback when no advertisement is seen.
pub const FALLBACK_ADDRESS: &str = "D1:02:03:04:14:87";

/// `getInfo` TX frame (rose_reverse docs/models/earfeel-i5-protocol.md, init step 1).
pub const GET_INFO: [u8; 10] = [0x08, 0xEE, 0x00, 0x00, 0x00, 0x01, 0x01, 0x0A, 0x00, 0x02];

/// One decoded `0101` battery notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryFrame {
    /// Raw byte 11, 1..=100 when valid.
    pub left: Option<u8>,
    /// Raw byte 12.
    pub right: Option<u8>,
    /// Raw byte 15; `None` when the box reports `FF` (absent) or an out-of-range value.
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
}

/// Why a notification is not a battery frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// Another tag (the two bytes at offsets 5, 6).
    OtherTag([u8; 2]),
    /// A `0101` frame shorter than the 16 bytes the offsets need.
    Short(usize),
}

fn percent(raw: u8) -> Option<u8> {
    (1..=100).contains(&raw).then_some(raw)
}

/// Parses an RX frame by offsets (docs/families/zt.md "电量"): tag at 5/6,
/// byte 11 left, 12 right, 13/14 charging flags, 15 case.
pub fn parse_battery(frame: &[u8]) -> Result<BatteryFrame, FrameError> {
    if frame.len() < 7 {
        return Err(FrameError::Short(frame.len()));
    }
    let tag = [frame[5], frame[6]];
    if tag != [0x01, 0x01] {
        return Err(FrameError::OtherTag(tag));
    }
    if frame.len() < 16 {
        return Err(FrameError::Short(frame.len()));
    }
    Ok(BatteryFrame {
        left: percent(frame[11]),
        right: percent(frame[12]),
        case: percent(frame[15]),
        left_charging: frame[13] != 0,
        right_charging: frame[14] != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn get_info_checksum_is_low_byte_of_sum() {
        let sum: u32 = GET_INFO[..9].iter().map(|b| *b as u32).sum();
        assert_eq!((sum & 0xFF) as u8, GET_INFO[9]);
        // total length LE16 at offsets 7/8 includes the checksum byte
        assert_eq!(u16::from_le_bytes([GET_INFO[7], GET_INFO[8]]) as usize, GET_INFO.len());
    }

    #[test]
    fn live_battery_frame() {
        // rose_reverse analysis/i5_live_read_2026-10-18.jsonl line 3: left 100, right 98, case FF.
        let f = parse_battery(&unhex("09ff00000101011100000164620000ffe2")).unwrap();
        assert_eq!(
            f,
            BatteryFrame {
                left: Some(100),
                right: Some(98),
                case: None,
                left_charging: false,
                right_charging: false,
            }
        );
    }

    #[test]
    fn charging_flags_and_case() {
        // Synthetic: live frame with byte13=01, byte14=00, case=0x32 (the checksum is not checked).
        let f = parse_battery(&unhex("09ff00000101011100000164620100 32e2".replace(' ', "").as_str())).unwrap();
        assert!(f.left_charging && !f.right_charging);
        assert_eq!(f.case, Some(0x32));
    }

    #[test]
    fn zero_is_not_a_percentage() {
        let f = parse_battery(&unhex("09ff00000101011100000100000000ffe2")).unwrap();
        assert_eq!((f.left, f.right), (None, None));
    }

    #[test]
    fn other_tag_and_short_frames() {
        // live line 6: 0602 noise-mode reply
        assert_eq!(
            parse_battery(&unhex("09ff00000106020e000000010020")),
            Err(FrameError::OtherTag([0x06, 0x02]))
        );
        assert_eq!(parse_battery(&unhex("09ff000001010111")), Err(FrameError::Short(8)));
        assert_eq!(parse_battery(&[]), Err(FrameError::Short(0)));
    }
}
