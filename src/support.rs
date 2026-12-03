//! Helpers the pages ported from the PHP app share.

use laravel::time::ZonedDateTime;

/// The PHP app's `config('app.timezone')`: `TZ`, defaulting to `Asia/Taipei`.
#[must_use]
pub fn timezone() -> String {
    std::env::var("TZ")
        .ok()
        .filter(|tz| !tz.is_empty())
        .unwrap_or_else(|| "Asia/Taipei".to_owned())
}

/// PHP `now()`: the current time in the app's timezone (UTC when the name is unknown).
#[must_use]
pub fn now() -> ZonedDateTime {
    let now = laravel::now();
    now.in_tz(&timezone()).unwrap_or(now)
}

/// PHP `number_format($value, $places)`: rounded half away from zero, `,` between thousands.
#[must_use]
pub fn number_format(value: f64, places: usize) -> String {
    let factor = 10f64.powi(i32::try_from(places).unwrap_or(0));
    let rounded = (value.abs() * factor).round() / factor;
    let fixed = format!("{rounded:.places$}");
    let (whole, fraction) = fixed
        .split_once('.')
        .map_or((fixed.as_str(), None), |(w, f)| (w, Some(f)));

    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = if value < 0.0 && rounded > 0.0 { "-" } else { "" };
    match fraction {
        Some(fraction) => format!("{sign}{grouped}.{fraction}"),
        None => format!("{sign}{grouped}"),
    }
}

/// `Number::currency($value)` as the PHP app prints it (`en` USD, and `zh_TW` TWD alike):
/// `$1,234.50`, `-$3.00`.
#[must_use]
pub fn currency(value: f64) -> String {
    let formatted = number_format(value, 2);
    match formatted.strip_prefix('-') {
        Some(positive) => format!("-${positive}"),
        None => format!("${formatted}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_like_php() {
        assert_eq!(currency(1234.5), "$1,234.50");
        assert_eq!(currency(-3.0), "-$3.00");
        assert_eq!(currency(0.0), "$0.00");
        assert_eq!(currency(1_000_000.0), "$1,000,000.00");
        assert_eq!(number_format(1.8, 2), "1.80");
        assert_eq!(number_format(1234.5, 2), "1,234.50");
        assert_eq!(number_format(-0.001, 2), "0.00");
        assert_eq!(number_format(2.5, 0), "3");
    }
}
