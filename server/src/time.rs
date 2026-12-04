//! RFC 3339 timestamps to and from epoch milliseconds, without a date library.

#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(not(target_arch = "wasm32"))]
pub fn now_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

// In the browser demo, the standard clocks do not exist: the page gives `Date.now()` and
// `performance.now()` instead. The server never builds this part.
#[cfg(target_arch = "wasm32")]
mod page {
    #[link(wasm_import_module = "env")]
    extern "C" {
        pub fn now_ms() -> f64;
        pub fn monotonic_ms() -> f64;
    }
}

#[cfg(target_arch = "wasm32")]
pub fn now_ms() -> f64 {
    unsafe { page::now_ms() }
}

/// The same as `std::time::Instant`, for as much of it as the ingest uses.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
pub struct Instant(f64);

#[cfg(target_arch = "wasm32")]
impl Instant {
    pub fn now() -> Instant {
        Instant(unsafe { page::monotonic_ms() })
    }
    pub fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f64((Instant::now().0 - self.0).max(0.0) / 1000.0)
    }
}

// Day-count conversions from Howard Hinnant's public-domain date algorithms.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (year_of_era + era * 400 + (month <= 2) as i64, month, day)
}

/// Parses `2026-11-30T13:00:01.966Z` or the same with a `+01:00` style offset.
pub fn parse_rfc3339(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b't' | b' ') || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }

    let mut at = 19;
    let mut fraction_ms = 0.0;
    if bytes[at] == b'.' {
        let start = at + 1;
        at = start;
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        fraction_ms = format!("0.{}", text.get(start..at)?).parse::<f64>().ok()? * 1000.0;
    }
    let offset_minutes = match *bytes.get(at)? {
        b'Z' | b'z' if at + 1 == bytes.len() => 0,
        sign @ (b'+' | b'-') if at + 6 == bytes.len() && bytes[at + 3] == b':' => {
            let minutes = number(at + 1..at + 3)? * 60 + number(at + 4..at + 6)?;
            if sign == b'+' { minutes } else { -minutes }
        }
        _ => return None,
    };

    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds as f64 * 1000.0 + fraction_ms)
}

/// Formats epoch milliseconds as `2026-11-30T13:00:01.966Z`.
pub fn format_rfc3339(ms: f64) -> String {
    let total_ms = ms.floor() as i64;
    let (days, ms_of_day) = (total_ms.div_euclid(86_400_000), total_ms.rem_euclid(86_400_000));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        ms_of_day / 3_600_000,
        ms_of_day / 60_000 % 60,
        ms_of_day / 1000 % 60,
        ms_of_day % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_the_same_instant() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_rfc3339("2026-11-30T00:00:00Z"), Some(1_795_996_800_000.0));
        assert_eq!(parse_rfc3339("2026-11-30T13:00:01.966Z"), Some(1_795_996_800_000.0 + 46_801_966.0));
        assert_eq!(parse_rfc3339("2026-11-30T14:00:01.966+01:00"), parse_rfc3339("2026-11-30T13:00:01.966Z"));
        assert_eq!(parse_rfc3339("2024-02-29T23:59:59.5-00:30"), parse_rfc3339("2024-03-01T00:29:59.500Z"));
        for text in ["2026-11-30T13:00:01.966Z", "2024-02-29T00:00:00.000Z", "1999-12-31T23:59:59.999Z"] {
            assert_eq!(format_rfc3339(parse_rfc3339(text).unwrap()), text);
        }
    }

    #[test]
    fn rejects_what_is_not_a_timestamp() {
        for text in ["", "yesterday", "2026-11-30", "2026-11-30T13:00:01", "2026-13-01T00:00:00Z", "2026-11-30T13:00:01+0100"] {
            assert_eq!(parse_rfc3339(text), None, "{text}");
        }
    }
}
