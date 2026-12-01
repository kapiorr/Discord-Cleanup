//! Parsing and formatting of durations like `30s`, `5m`, `1h`, `7d`, `2w`, `1mo`.

use crate::i18n::t;

/// About 10 years - protects date arithmetic from absurd values.
pub const MAX_DURATION_SECONDS: i64 = 3650 * 86_400;

fn unit_seconds(unit: &str) -> Option<i64> {
    match unit.to_ascii_lowercase().as_str() {
        "s" => Some(1),
        "m" => Some(60),
        "h" => Some(3_600),
        "d" => Some(86_400),
        "w" => Some(7 * 86_400),
        // A month is counted as 30 days.
        "mo" => Some(30 * 86_400),
        _ => None,
    }
}

/// Parses `<number><unit>`. The error value is a ready-to-send, translated message.
pub fn parse_duration(value: &str, lang: &str) -> Result<i64, String> {
    let value = value.trim();
    let digits_end = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let (digits, unit) = value.split_at(digits_end);
    if digits.is_empty() {
        return Err(t(lang, "bad_duration", &[]));
    }
    let Some(multiplier) = unit_seconds(unit) else {
        return Err(t(lang, "bad_duration", &[]));
    };
    // A number too big even for u64 is simply "too long".
    let Ok(amount) = digits.parse::<u64>() else {
        return Err(t(lang, "duration_too_long", &[]));
    };
    let seconds = i64::try_from(amount)
        .ok()
        .and_then(|a| a.checked_mul(multiplier))
        .filter(|s| *s <= MAX_DURATION_SECONDS);
    seconds.ok_or_else(|| t(lang, "duration_too_long", &[]))
}

/// `1h0m0s`, or `30d0h0m0s` once the duration reaches a day.
pub fn format_duration(seconds: i64) -> String {
    let days = seconds / 86_400;
    let rem = seconds % 86_400;
    let hours = rem / 3_600;
    let rem = rem % 3_600;
    let minutes = rem / 60;
    let secs = rem % 60;
    if days > 0 {
        format!("{days}d{hours}h{minutes}m{secs}s")
    } else {
        format!("{hours}h{minutes}m{secs}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_units() {
        assert_eq!(parse_duration("30s", "en"), Ok(30));
        assert_eq!(parse_duration("5m", "en"), Ok(300));
        assert_eq!(parse_duration("1h", "en"), Ok(3_600));
        assert_eq!(parse_duration("7d", "en"), Ok(604_800));
        assert_eq!(parse_duration("2w", "en"), Ok(1_209_600));
        assert_eq!(parse_duration("1mo", "en"), Ok(2_592_000));
        assert_eq!(parse_duration("3mo", "en"), Ok(7_776_000));
        assert_eq!(parse_duration("0m", "en"), Ok(0));
        assert!(parse_duration("0", "en").is_err());
    }

    #[test]
    fn is_case_insensitive_and_m_is_minutes() {
        assert_eq!(parse_duration("1MO", "en"), Ok(2_592_000));
        assert_eq!(parse_duration("5M", "en"), Ok(300));
        assert_eq!(parse_duration("  5m ", "en"), Ok(300));
    }

    #[test]
    fn rejects_bad_formats() {
        for bad in [
            "", "mo", "m", "1x", "1.5mo", "-5m", "5 m", "m5", "1mon", "１m",
        ] {
            assert_eq!(
                parse_duration(bad, "en"),
                Err(t("en", "bad_duration", &[])),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_too_long() {
        let too_long = Err(t("en", "duration_too_long", &[]));
        assert_eq!(parse_duration("99999mo", "en"), too_long);
        assert_eq!(
            parse_duration("99999999999999999999999999h", "en"),
            too_long
        );
        assert_eq!(parse_duration("3651d", "en"), too_long);
        assert_eq!(parse_duration("3650d", "en"), Ok(MAX_DURATION_SECONDS));
    }

    #[test]
    fn error_is_translated() {
        assert_eq!(parse_duration("x", "pl"), Err(t("pl", "bad_duration", &[])));
    }

    #[test]
    fn formats_like_the_python_bot() {
        assert_eq!(format_duration(30), "0h0m30s");
        assert_eq!(format_duration(300), "0h5m0s");
        assert_eq!(format_duration(3_600), "1h0m0s");
        assert_eq!(format_duration(86_399), "23h59m59s");
        assert_eq!(format_duration(86_400), "1d0h0m0s");
        assert_eq!(format_duration(2_592_000), "30d0h0m0s");
    }
}
