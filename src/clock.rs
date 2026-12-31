//! Days and times in words, from seconds since 1601 by the clock on the wall.

use alloc::format;
use alloc::string::String;

pub const DAY: u64 = 86_400;
const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// "Wednesday 23 December", and the year.
fn day(secs: u64) -> (String, i64) {
    let days = (secs / DAY) as i64; // since Monday 1 January 1601
    // Days to a date, with years starting in March (Howard Hinnant's method).
    let z = days + 584_694; // since 1 March of year 0
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let year = z / 146_097 * 400 + yoe + (mp > 9) as i64;
    (format!("{} {} {}", NAMES[(days % 7) as usize], doy - (153 * mp + 2) / 5 + 1, MONTHS[((mp + 2) % 12) as usize]), year)
}

/// The hour, and the date for the start page.
pub fn now(secs: u64) -> (u8, String) {
    ((secs / 3600 % 24) as u8, day(secs).0)
}

/// The day of `then`, seen from `now`.
pub fn day_of(then: u64, now: u64) -> String {
    match (now / DAY).checked_sub(then / DAY) {
        Some(0) => "Today".into(),
        Some(1) => "Yesterday".into(),
        _ => match (day(then), day(now)) {
            ((d, y), (_, this)) if y == this => d,
            ((d, y), _) => format!("{d} {y}"),
        },
    }
}

pub fn time(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 3600 % 24, secs / 60 % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        // 2026-12-30 14:05, a Wednesday: 155,591 days after 1 January 1601.
        let t = 155_591 * DAY + 14 * 3600 + 5 * 60;
        assert_eq!(now(t), (14, "Wednesday 30 December".into()));
        assert_eq!((day_of(t - 60, t), day_of(t - DAY, t), time(t)), ("Today".into(), "Yesterday".into(), "14:05".into()));
        assert_eq!(day_of(t - 2 * DAY, t), "Monday 28 December");
        // Into a new year, and over a 29 February.
        assert_eq!(day_of(t, t + 2 * DAY + DAY), "Wednesday 30 December 2026");
        assert_eq!(day_of(t + 426 * DAY, t + 440 * DAY), "Tuesday 29 February");
    }
}
