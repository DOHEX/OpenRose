//! BLE advertisement normalization shared by every family.
//!
//! RoseLink's `RBleScanner` concatenates the little-endian company IDs of all
//! manufacturer-data entries, sorted ascending, then all their payloads in the
//! same order, and renders the result as lowercase hex. Model identification
//! matches the longest registered prefix of that string (12, then 8, then 6
//! hex characters).

/// Normalizes manufacturer data the way RoseLink's scanner does.
///
/// `entries` are `(company_id, payload)` pairs in any order.
pub fn manufacturer_hex(entries: &[(u16, &[u8])]) -> String {
    let mut sorted: Vec<&(u16, &[u8])> = entries.iter().collect();
    sorted.sort_by_key(|(id, _)| *id);
    let mut bytes = Vec::with_capacity(sorted.iter().map(|(_, p)| p.len() + 2).sum());
    for (id, _) in &sorted {
        bytes.extend_from_slice(&id.to_le_bytes());
    }
    for (_, payload) in &sorted {
        bytes.extend_from_slice(payload);
    }
    hex(&bytes)
}

/// Lowercase hex without separators.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decodes hex in either case, ignoring ASCII whitespace anywhere.
///
/// Returns `None` on a non-hex character or an odd digit count.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let mut digits = text.bytes().filter(|b| !b.is_ascii_whitespace());
    let mut out = Vec::with_capacity(text.len() / 2);
    while let Some(hi) = digits.next() {
        let lo = digits.next()?;
        out.push((nibble(hi)? << 4) | nibble(lo)?);
    }
    Some(out)
}

fn nibble(digit: u8) -> Option<u8> {
    (digit as char).to_digit(16).map(|d| d as u8)
}

/// The prefix lengths RoseLink tries, longest first.
pub const PREFIX_LENGTHS: [usize; 3] = [12, 8, 6];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i5_single_entry_normalizes_company_id_little_endian() {
        // Company 0x5352 + payload 00010001… → "525300010001…"
        let payload = [0x00, 0x01, 0x00, 0x01, 0xaa];
        assert_eq!(manufacturer_hex(&[(0x5352, &payload)]), "525300010001aa");
    }

    #[test]
    fn multiple_entries_put_all_ids_before_all_payloads() {
        let a = [0x01];
        let b = [0x02];
        assert_eq!(manufacturer_hex(&[(0x0200, &b), (0x0100, &a)]), "000100020102");
    }

    #[test]
    fn unhex_round_trips_and_ignores_whitespace() {
        assert_eq!(unhex("01aB ff\n\t0 0").as_deref(), Some(&[0x01, 0xab, 0xff, 0x00][..]));
        assert_eq!(unhex(&hex(&[0x12, 0xfe])).as_deref(), Some(&[0x12, 0xfe][..]));
        assert_eq!(unhex("").as_deref(), Some(&[][..]));
    }

    #[test]
    fn unhex_rejects_odd_length_and_non_hex() {
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("a b c"), None);
        assert_eq!(unhex("0g"), None);
        assert_eq!(unhex("+1"), None);
    }
}
