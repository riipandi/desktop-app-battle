//! Text formats of docs/design.md: counts with thousands separators, durations, dates.

/// `100000` becomes `100,000`.
pub fn count(value: usize) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Under one second in milliseconds, otherwise seconds with one decimal: `59 ms`, `1.4 s`.
pub fn duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{} ms", ms.round() as u64)
    } else {
        format!("{:.1} s", ms / 1000.0)
    }
}

/// `2024-01-03 11:46:12` (or with a `T`) becomes `Jan 3, 2024, 11:46`. Anything else is
/// returned unchanged.
pub fn created(text: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parse = || -> Option<String> {
        let (date, time) = text.split_once([' ', 'T'])?;
        let mut parts = date.split('-');
        let year: u32 = parts.next()?.parse().ok()?;
        let month: usize = parts.next()?.parse().ok()?;
        let day: u32 = parts.next()?.parse().ok()?;
        let hours_minutes = time.get(..5)?;
        let name = MONTHS.get(month.checked_sub(1)?)?;
        Some(format!("{name} {day}, {year}, {hours_minutes}"))
    };
    parse().unwrap_or_else(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_get_thousands_separators() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1_000), "1,000");
        assert_eq!(count(100_000), "100,000");
        assert_eq!(count(1_234_567), "1,234,567");
    }

    #[test]
    fn durations_switch_to_seconds_at_one_second() {
        assert_eq!(duration(58.6), "59 ms");
        assert_eq!(duration(999.4), "999 ms");
        assert_eq!(duration(1_400.0), "1.4 s");
    }

    #[test]
    fn dates_use_the_en_us_format() {
        assert_eq!(created("2024-01-01 02:11:09"), "Jan 1, 2024, 02:11");
        assert_eq!(created("2024-12-31T23:59:00Z"), "Dec 31, 2024, 23:59");
        assert_eq!(created("not a date"), "not a date");
    }
}
