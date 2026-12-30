//! Numbers and times as the interface writes them.

use overworld_core::model::Timestamp;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How long ago `at` was: "now", "5 min", "3 h", "2 d", "Dec 12".
#[must_use]
pub fn ago(now: Timestamp, at: Timestamp) -> String {
    let past = (now - at).max(0);
    match past {
        p if p < MINUTE => "now".into(),
        p if p < HOUR => format!("{} min", p / MINUTE),
        p if p < DAY => format!("{} h", p / HOUR),
        p if p < 14 * DAY => format!("{} d", p / DAY),
        _ => day_month(at),
    }
}

/// `ago` as a sentence fragment: "5 min ago".
#[must_use]
pub fn ago_long(now: Timestamp, at: Timestamp) -> String {
    match now - at {
        p if p < MINUTE => "just now".into(),
        p if p < 14 * DAY => format!("{} ago", ago(now, at)),
        _ => format!("on {}", day_month(at)),
    }
}

/// "Dec 12", from the civil calendar in UTC.
fn day_month(at: Timestamp) -> String {
    const MONTHS: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // Howard Hinnant's days-to-civil algorithm, without the year.
    let days = at.div_euclid(DAY) + 719_468;
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = (shifted + 2) % 12;
    format!("{} {day}", MONTHS[usize::try_from(month).unwrap_or(0)])
}

/// "1.4 GB", "820 MB".
#[must_use]
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    #[allow(clippy::cast_precision_loss)]
    let mut value = n as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1000.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let digits = usize::from(value < 10.0 && unit > 0);
    format!("{value:.digits$} {}", UNITS[unit])
}

/// "1 file", "3 files".
#[must_use]
pub fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_naturally() {
        let now = 1_798_639_200_000; // 2026-12-30 14:00 UTC
        assert_eq!(ago(now, now - 20_000), "now");
        assert_eq!(ago_long(now, now - 5 * MINUTE), "5 min ago");
        assert_eq!(ago(now, now - 3 * HOUR), "3 h");
        assert_eq!(ago(now, now - 18 * DAY), "Dec 12");
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(bytes(1_503_238_553), "1.4 GB");
        assert_eq!(bytes(860_000_000), "820 MB");
    }
}
