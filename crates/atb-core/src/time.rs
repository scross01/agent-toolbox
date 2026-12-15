//! Calendar math: ISO timestamps and trailing date windows, without a date
//! dependency.

/// ISO-8601 UTC, computed without a date dependency.
pub fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant's days_from_civil, the inverse of `civil_from_days`.
pub(crate) fn days_from_civil(y0: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y0 - 1 } else { y0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DD` to days since the epoch. `None` for anything else: a malformed
/// date must not read as 1970 and silently widen a window.
fn days_of(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let (y, m, d) = (
        parts.next()?.parse::<i64>().ok()?,
        parts.next()?.parse::<u32>().ok()?,
        parts.next()?.parse::<u32>().ok()?,
    );
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// The ISO date `days` before `date` (`YYYY-MM-DD`), the cutoff a trailing
/// window sums from, inclusive. `None` when the date is malformed.
pub(crate) fn date_minus_days(date: &str, days: i64) -> Option<String> {
    let (y, m, d) = civil_from_days(days_of(date)? - days);
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Howard Hinnant's civil_from_days.
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A malformed date is `None`, never 1970: the window must not widen.
    #[test]
    fn date_minus_days_is_strict() {
        assert_eq!(
            date_minus_days("2026-01-01", 1).as_deref(),
            Some("2025-12-31")
        );
        assert_eq!(
            date_minus_days("2026-03-01", 1).as_deref(),
            Some("2026-02-28")
        );
        assert_eq!(date_minus_days("not-a-date", 1), None);
        assert_eq!(date_minus_days("2026-13-01", 1), None);
        assert_eq!(date_minus_days("2026-12-01-extra", 1), None);
    }
}
