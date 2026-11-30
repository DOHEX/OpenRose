//! Host time for `Command::SyncTime`.
//!
//! The standard library has no local-time-zone API and the session takes no
//! time dependency, so the time sent is UTC.

use std::time::{SystemTime, UNIX_EPOCH};

use rose_proto::LocalTime;

pub(crate) fn utc_now() -> LocalTime {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    from_unix(secs)
}

/// Civil date from days since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn from_unix(secs: u64) -> LocalTime {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
    LocalTime {
        year,
        month,
        day,
        hour: (rem / 3_600) as u8,
        minute: (rem % 3_600 / 60) as u8,
        second: (rem % 60) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> LocalTime {
        LocalTime { year, month, day, hour, minute, second }
    }

    #[test]
    fn converts_known_timestamps() {
        assert_eq!(from_unix(0), t(1970, 1, 1, 0, 0, 0));
        assert_eq!(from_unix(951_782_400), t(2000, 2, 29, 0, 0, 0));
        assert_eq!(from_unix(1_781_341_508), t(2026, 6, 13, 9, 5, 8));
        assert_eq!(from_unix(1_798_761_599), t(2026, 12, 31, 23, 59, 59));
    }
}
