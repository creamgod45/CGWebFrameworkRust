//! PHP formatting functions the table and pagination output depends on, ported so the Rust
//! markup matches the PHP package: `number_format`, `(string) $float`, `Str::limit`, `date()`
//! formats, `Number::currency` (ICU `en`), and `json_encode` for attributes.

use std::fmt::Write;
use std::sync::RwLock;

use laravel::time::civil::DateTime;
use laravel::time::{Timestamp, ZonedDateTime};

/// PHP `round($value, $places)`: half away from zero, after PHP's pre-rounding to 15
/// significant digits (so `1.005` rounds to `1.01`).
#[must_use]
pub fn round(value: f64, places: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let factor = 10f64.powi(places);
    let scaled = value * factor;
    let pre_rounded: f64 = format!("{scaled:.14e}").parse().unwrap_or(scaled);
    let rounded = pre_rounded.round();
    let result = rounded / factor;
    if result.is_finite() { result } else { value }
}

/// PHP `number_format($value, $decimals, $point, $thousands)`. Never prints `-0`.
#[must_use]
pub fn number_format(value: f64, decimals: usize, point: &str, thousands: &str) -> String {
    let rounded = round(value, i32::try_from(decimals).unwrap_or(0));
    let fixed = format!("{:.decimals$}", rounded.abs());
    let (whole, fraction) = fixed
        .split_once('.')
        .map_or((fixed.as_str(), None), |(w, f)| (w, Some(f)));

    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push_str(thousands);
        }
        grouped.push(digit);
    }
    let is_zero = fixed.bytes().all(|b| b == b'0' || b == b'.');
    let sign = if rounded < 0.0 && !is_zero { "-" } else { "" };
    match fraction {
        Some(fraction) if decimals > 0 => format!("{sign}{grouped}{point}{fraction}"),
        _ => format!("{sign}{grouped}"),
    }
}

/// PHP `(string) $float` with `precision = 14`: `33.333333333333`, `1234`, `1.0E+20`.
#[must_use]
pub fn float_string(value: f64) -> String {
    if value.is_nan() {
        return "NAN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "INF" } else { "-INF" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }

    // %.14G: 14 significant digits, scientific when the exponent is < -4 or >= 14.
    let scientific = format!("{value:.13e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);

    if !(-4..14).contains(&exponent) {
        let mantissa = trim_fraction(mantissa);
        let mantissa = if mantissa.contains('.') {
            mantissa
        } else {
            format!("{mantissa}.0")
        };
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}E{sign}{}", exponent.abs());
    }

    let decimals = usize::try_from(13 - exponent).unwrap_or(0);
    trim_fraction(&format!("{value:.decimals$}"))
}

fn trim_fraction(number: &str) -> String {
    if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        number.to_owned()
    }
}

/// PHP `mb_strwidth`: East Asian wide and fullwidth characters count as 2.
#[must_use]
pub fn str_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

const fn char_width(character: char) -> usize {
    let code = character as u32;
    let wide = matches!(code,
        0x1100..=0x115F | 0x2E80..=0x303E | 0x3041..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6 | 0x20000..=0x2FFFD | 0x30000..=0x3FFFD);
    if wide { 2 } else { 1 }
}

/// Laravel `Str::limit($value, $limit, $end)`, measured in display width.
#[must_use]
pub fn str_limit(text: &str, limit: usize, end: &str) -> String {
    if str_width(text) <= limit {
        return text.to_owned();
    }
    let mut width = 0;
    let mut cut = String::new();
    for character in text.chars() {
        width += char_width(character);
        if width > limit {
            break;
        }
        cut.push(character);
    }
    format!("{}{end}", cut.trim_end())
}

/// PHP `json_encode($value, JSON_UNESCAPED_UNICODE)`: like `serde_json`, but `/` becomes `\/`.
#[must_use]
pub fn json_encode(value: &serde_json::Value) -> String {
    value.to_string().replace('/', "\\/")
}

/// Laravel `Number::currency($amount, $currency, null, $decimals)` as ICU formats it for `en`:
/// `NT$1,234`, `-$5.00`, `€1.50`. Rounds half to even, as ICU does.
#[must_use]
pub fn currency(amount: f64, code: &str, decimals: usize) -> String {
    let symbol = match code {
        "USD" => "$",
        "TWD" => "NT$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "CNY" => "CN¥",
        "HKD" => "HK$",
        "KRW" => "₩",
        "INR" => "₹",
        "AUD" => "A$",
        "CAD" => "CA$",
        _ => "",
    };
    let factor = 10f64.powi(i32::try_from(decimals).unwrap_or(0));
    let scaled = amount.abs() * factor;
    let even = if (scaled - scaled.trunc() - 0.5).abs() < 1e-9 {
        let floor = scaled.trunc();
        if floor % 2.0 == 0.0 { floor } else { floor + 1.0 }
    } else {
        scaled.round()
    };
    let number = number_format(even / factor, decimals, ".", ",");
    let sign = if amount < 0.0 && even > 0.0 { "-" } else { "" };
    if symbol.is_empty() {
        format!("{sign}{code}\u{a0}{number}")
    } else {
        format!("{sign}{symbol}{number}")
    }
}

// ---------------------------------------------------------------- time

static TIMEZONE: RwLock<Option<String>> = RwLock::new(None);
static FROZEN_NOW: RwLock<Option<Timestamp>> = RwLock::new(None);

/// The timezone dates are shown and parsed in (PHP `config('app.timezone')`). Defaults to UTC.
pub fn set_timezone(name: &str) {
    *TIMEZONE.write().expect("timezone lock") = Some(name.to_owned());
}

#[must_use]
pub fn timezone() -> String {
    TIMEZONE
        .read()
        .expect("timezone lock")
        .clone()
        .unwrap_or_else(|| "UTC".to_owned())
}

/// Fixes "now" for tests (`None` returns to the real clock), like `Carbon::setTestNow`.
#[doc(hidden)]
pub fn freeze_now(now: Option<Timestamp>) {
    *FROZEN_NOW.write().expect("clock lock") = now;
}

/// Now, in [`timezone`].
#[must_use]
pub fn now() -> ZonedDateTime {
    let instant = FROZEN_NOW.read().expect("clock lock").unwrap_or_else(Timestamp::now);
    in_timezone(instant)
}

/// An instant in [`timezone`] (UTC when the name is unknown).
#[must_use]
pub fn in_timezone(instant: Timestamp) -> ZonedDateTime {
    instant
        .in_tz(&timezone())
        .unwrap_or_else(|_| instant.to_zoned_datetime(laravel::time::tz::TimeZone::UTC))
}

/// Carbon-style parsing of a state value in [`timezone`]: `2026-12-03`, `2026-12-03 08:30[:00]`,
/// `2026-12-03T08:30:00`, an RFC 3339 instant, or a Unix timestamp.
#[must_use]
pub fn parse_moment(text: &str) -> Option<ZonedDateTime> {
    let text = text.trim();
    if let Ok(seconds) = text.parse::<i64>() {
        return Timestamp::from_second(seconds).ok().map(in_timezone);
    }
    if let Ok(instant) = text.parse::<Timestamp>() {
        return Some(in_timezone(instant));
    }
    let normalized = text.replacen('T', " ", 1);
    let civil = normalized
        .parse::<DateTime>()
        .or_else(|_| normalized.replacen(' ', "T", 1).parse::<DateTime>())
        .or_else(|_| {
            normalized
                .parse::<laravel::time::civil::Date>()
                .map(|date| date.to_datetime(laravel::time::civil::Time::midnight()))
        })
        .ok()?;
    civil.in_tz(&timezone()).ok()
}

/// PHP `date($format)` letters: `d D j l N w z F m M n t L Y y a A g G h H i s v e T P O U`,
/// `\` escapes the next character.
#[must_use]
pub fn date_format(moment: &ZonedDateTime, format: &str) -> String {
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];

    let date = moment.date();
    let time = moment.time();
    let weekday = usize::try_from(date.weekday().to_monday_zero_offset()).unwrap_or(0);
    let month = usize::try_from(date.month() - 1).unwrap_or(0);
    let hour = time.hour();
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };

    let mut out = String::new();
    let mut characters = format.chars();
    while let Some(letter) = characters.next() {
        let _ = match letter {
            '\\' => {
                if let Some(next) = characters.next() {
                    out.push(next);
                }
                Ok(())
            }
            'd' => write!(out, "{:02}", date.day()),
            'D' => write!(out, "{}", &DAYS[weekday][..3]),
            'j' => write!(out, "{}", date.day()),
            'l' => write!(out, "{}", DAYS[weekday]),
            'N' => write!(out, "{}", weekday + 1),
            'w' => write!(out, "{}", (weekday + 1) % 7),
            'z' => write!(out, "{}", date.day_of_year() - 1),
            'F' => write!(out, "{}", MONTHS[month]),
            'm' => write!(out, "{:02}", date.month()),
            'M' => write!(out, "{}", &MONTHS[month][..3]),
            'n' => write!(out, "{}", date.month()),
            't' => write!(out, "{}", date.days_in_month()),
            'L' => write!(out, "{}", u8::from(date.in_leap_year())),
            'Y' => write!(out, "{}", date.year()),
            'y' => write!(out, "{:02}", date.year().rem_euclid(100)),
            'a' => write!(out, "{}", if hour < 12 { "am" } else { "pm" }),
            'A' => write!(out, "{}", if hour < 12 { "AM" } else { "PM" }),
            'g' => write!(out, "{hour12}"),
            'G' => write!(out, "{hour}"),
            'h' => write!(out, "{hour12:02}"),
            'H' => write!(out, "{hour:02}"),
            'i' => write!(out, "{:02}", time.minute()),
            's' => write!(out, "{:02}", time.second()),
            'v' => write!(out, "{:03}", time.millisecond()),
            'e' => write!(out, "{}", moment.time_zone().iana_name().unwrap_or("UTC")),
            'T' | 'P' | 'O' => {
                let seconds = moment.offset().seconds();
                let sign = if seconds < 0 { '-' } else { '+' };
                let (hours, minutes) = (seconds.abs() / 3600, seconds.abs() % 3600 / 60);
                match letter {
                    'O' => write!(out, "{sign}{hours:02}{minutes:02}"),
                    _ => write!(out, "{sign}{hours:02}:{minutes:02}"),
                }
            }
            'U' => write!(out, "{}", moment.timestamp().as_second()),
            other => {
                out.push(other);
                Ok(())
            }
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_like_php() {
        assert_eq!(number_format(1234.5, 0, ".", ","), "1,235");
        assert_eq!(number_format(2.5, 0, ".", ","), "3");
        assert_eq!(number_format(-0.4, 0, ".", ","), "0");
        assert_eq!(number_format(1.005, 2, ".", ","), "1.01");
        assert_eq!(number_format(1_234_567.891, 2, ",", " "), "1 234 567,89");
        assert_eq!(float_string(99.0 / 3.0), "33");
        assert_eq!(float_string(100.0 / 3.0), "33.333333333333");
        assert_eq!(float_string(0.1 + 0.2), "0.3");
        assert_eq!(float_string(1e20), "1.0E+20");
        assert_eq!(float_string(1.5e-7), "1.5E-7");
        assert_eq!(float_string(1234.0), "1234");
    }

    #[test]
    fn formats_currency_like_icu_en() {
        assert_eq!(currency(290.0, "TWD", 0), "NT$290");
        assert_eq!(currency(2090.0, "TWD", 0), "NT$2,090");
        assert_eq!(currency(1234.5, "USD", 2), "$1,234.50");
        assert_eq!(currency(-5.0, "TWD", 0), "-NT$5");
        assert_eq!(currency(99.5, "TWD", 0), "NT$100");
        assert_eq!(currency(1234.567, "JPY", 0), "¥1,235");
    }

    #[test]
    fn limits_by_width() {
        assert_eq!(str_limit("這是一段很長的中文備註內容", 10, "..."), "這是一段很...");
        assert_eq!(str_limit("hello world foo", 7, "..."), "hello w...");
        assert_eq!(str_limit("abc", 3, "..."), "abc");
        assert_eq!(
            json_encode(&serde_json::json!({"a/b": "中", "x": [1]})),
            r#"{"a\/b":"中","x":[1]}"#
        );
    }
}
