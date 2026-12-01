//! Host time for `Command::SyncTime`: the local wall clock, as the device
//! shows it to the user.

use chrono::{Datelike, Local, Timelike};
use rose_proto::LocalTime;

pub(crate) fn local_now() -> LocalTime {
    let now = Local::now();
    LocalTime {
        // Codecs reject years outside their wire range; a clock past 65535 is not a concern.
        year: now.year() as u16,
        month: now.month() as u8,
        day: now.day() as u8,
        hour: now.hour() as u8,
        minute: now.minute() as u8,
        second: now.second() as u8,
    }
}
