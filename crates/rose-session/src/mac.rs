//! A Classic Bluetooth address: the audio link's address, and how the hosts
//! of a handoff group name a headphone (`docs/architecture.md` 4.3, 7.4).

use std::fmt;
use std::str::FromStr;

/// A Classic (BR/EDR) Bluetooth address, most significant byte first.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mac(pub [u8; 6]);

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{g:02X}")
    }
}

impl fmt::Debug for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mac({self})")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseMacError;

impl fmt::Display for ParseMacError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a Bluetooth address like 0A:1B:2C:3D:4E:5F")
    }
}

impl std::error::Error for ParseMacError {}

/// Six colon-separated two-digit hex bytes, either case.
impl FromStr for Mac {
    type Err = ParseMacError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut bytes = [0u8; 6];
        let mut parts = s.split(':');
        for byte in &mut bytes {
            let part = parts.next().ok_or(ParseMacError)?;
            if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(ParseMacError);
            }
            *byte = u8::from_str_radix(part, 16).map_err(|_| ParseMacError)?;
        }
        if parts.next().is_some() {
            return Err(ParseMacError);
        }
        Ok(Self(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_form_is_upper_case_colon_separated() {
        let mac = Mac([0x0a, 0x1b, 0x2c, 0x3d, 0x4e, 0x5f]);
        assert_eq!(mac.to_string(), "0A:1B:2C:3D:4E:5F");
    }

    #[test]
    fn parses_either_case() {
        let want = Mac([0x0a, 0x1b, 0x2c, 0x3d, 0x4e, 0xff]);
        assert_eq!("0A:1B:2C:3D:4E:FF".parse(), Ok(want));
        assert_eq!("0a:1b:2c:3d:4e:ff".parse(), Ok(want));
    }

    #[test]
    fn rejects_malformed_text() {
        for text in [
            "",
            "0A:1B:2C:3D:4E",
            "0A:1B:2C:3D:4E:5F:60",
            "0A-1B-2C-3D-4E-5F",
            "0A:1B:2C:3D:4E:5",
            "0A:1B:2C:3D:4E:5FF",
            "0A:1B:2C:3D:4E:+F",
            "0A:1B:2C:3D:4E:GG",
            "0A:1B:2C:3D:4E:5F:",
        ] {
            assert_eq!(text.parse::<Mac>(), Err(ParseMacError), "{text:?}");
        }
    }
}
