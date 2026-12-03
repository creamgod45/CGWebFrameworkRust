//! Date pieces of the date filters (PHP `Filters\Dates`): relative periods like `-7d`, and
//! `[from, until)` segments.

use laravel::time::{Span, ZonedDateTime};

use crate::php;

/// A unit's precision: what a filter compares and shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grain {
    Second = 0,
    Minute = 1,
    Day = 2,
}

/// Fullwidth letters, digits, symbols and spaces to halfwidth (PHP `mb_convert_kana($v, 'as')`).
#[must_use]
pub fn half_width(text: &str) -> String {
    text.chars()
        .map(|c| match c as u32 {
            0xFF01..=0xFF5E => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            0x3000 => ' ',
            _ => c,
        })
        .collect()
}

/// A period with "now" at one end: `-3d` (the past 3 days), `+5h` (the next 5 hours), `1M2w`.
///
/// Units are case-sensitive where they clash: `s` second, `m` minute, `M` month, `S` quarter;
/// `h/H` hour, `d/D` day, `w/W` week and `y/Y` year aren't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelativePeriod {
    pub future: bool,
    parts: Vec<(i64, char)>,
    pub source: String,
}

impl RelativePeriod {
    /// `None` when the text isn't period syntax (a date string, for example).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = half_width(value).trim().to_owned();
        if normalized.is_empty() || normalized.len() > 64 {
            return None;
        }
        let mut rest = normalized.as_str();
        let future = rest.starts_with('+');
        if rest.starts_with(['+', '-']) {
            rest = rest[1..].trim_start();
        }

        let mut parts = Vec::new();
        let chars: Vec<char> = rest.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let digits = i - start;
            if digits == 0 || digits > 6 {
                return None;
            }
            let amount: i64 = chars[start..i].iter().collect::<String>().parse().ok()?;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            let unit = *chars.get(i)?;
            if !"smhHdDwWMSyY".contains(unit) {
                return None;
            }
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if amount == 0 {
                return None;
            }
            parts.push((amount, unit));
        }
        if parts.is_empty() {
            return None;
        }
        Some(Self {
            future,
            parts,
            source: normalized,
        })
    }

    #[must_use]
    pub fn is_period(value: &str) -> bool {
        Self::parse(value).is_some()
    }

    /// Earlier and later instants, one of them `now`.
    #[must_use]
    pub fn bounds(&self, now: &ZonedDateTime) -> (ZonedDateTime, ZonedDateTime) {
        let mut other = now.clone();
        for &(amount, unit) in &self.parts {
            let amount = if self.future { amount } else { -amount };
            // 月、年：3/31 往前 1 個月是 2/28，jiff 的日曆運算會夾在月底。
            let span = match unit {
                's' => Span::new().seconds(amount),
                'm' => Span::new().minutes(amount),
                'h' | 'H' => Span::new().hours(amount),
                'd' | 'D' => Span::new().days(amount),
                'w' | 'W' => Span::new().weeks(amount),
                'M' => Span::new().months(amount),
                'S' => Span::new().months(amount * 3),
                _ => Span::new().years(amount),
            };
            other = other.checked_add(span).unwrap_or(other);
        }
        if self.future {
            (now.clone(), other)
        } else {
            (other, now.clone())
        }
    }

    /// `過去 3 天`, `未來 1 個月 2 週`.
    #[must_use]
    pub fn describe(&self) -> String {
        let parts: Vec<String> = self
            .parts
            .iter()
            .map(|(amount, unit)| {
                let name = match unit {
                    's' => "秒",
                    'm' => "分鐘",
                    'h' | 'H' => "小時",
                    'd' | 'D' => "天",
                    'w' | 'W' => "週",
                    'M' => "個月",
                    'S' => "季",
                    _ => "年",
                };
                format!("{amount} {name}")
            })
            .collect();
        format!("{}{}", if self.future { "未來 " } else { "過去 " }, parts.join(" "))
    }
}

/// `[from, until)`: `from` included, `until` excluded, `None` unbounded. "To 2026-12-12" is
/// stored as `until = 2026-12-13 00:00` so date and date-time columns both compare with `>=`/`<`.
#[derive(Clone, Debug, PartialEq)]
pub struct DateSegment {
    pub from: Option<ZonedDateTime>,
    pub until: Option<ZonedDateTime>,
    pub label: String,
}

impl DateSegment {
    #[must_use]
    pub fn contains(&self, moment: &ZonedDateTime) -> bool {
        self.from.as_ref().is_none_or(|from| moment >= from) && self.until.as_ref().is_none_or(|until| moment < until)
    }

    /// Whether `other` lies entirely inside this segment.
    #[must_use]
    pub fn covers(&self, other: &Self) -> bool {
        let from_ok = self
            .from
            .as_ref()
            .is_none_or(|from| other.from.as_ref().is_some_and(|f| f >= from));
        let until_ok = self
            .until
            .as_ref()
            .is_none_or(|until| other.until.as_ref().is_some_and(|u| u <= until));
        from_ok && until_ok
    }

    #[must_use]
    pub fn with_bounds(&self, from: Option<ZonedDateTime>, until: Option<ZonedDateTime>) -> Self {
        Self {
            from,
            until,
            label: self.label.clone(),
        }
    }
}

pub(crate) fn floor(moment: &ZonedDateTime, grain: Grain) -> ZonedDateTime {
    let rounded = match grain {
        Grain::Day => moment.start_of_day().ok(),
        Grain::Minute => moment.with().second(0).subsec_nanosecond(0).build().ok(),
        Grain::Second => moment.with().subsec_nanosecond(0).build().ok(),
    };
    rounded.unwrap_or_else(|| moment.clone())
}

/// One unit later: an inclusive end becomes the exclusive `until`.
pub(crate) fn step(moment: &ZonedDateTime, grain: Grain, forward: bool) -> ZonedDateTime {
    let amount = if forward { 1 } else { -1 };
    let span = match grain {
        Grain::Day => Span::new().days(amount),
        Grain::Minute => Span::new().minutes(amount),
        Grain::Second => Span::new().seconds(amount),
    };
    moment.checked_add(span).unwrap_or_else(|_| moment.clone())
}

pub(crate) fn display(moment: &ZonedDateTime, grain: Grain) -> String {
    php::date_format(
        moment,
        match grain {
            Grain::Day => "Y-m-d",
            Grain::Minute => "Y-m-d H:i",
            Grain::Second => "Y-m-d H:i:s",
        },
    )
}

/// `Y-m-d [H:i[:s]]` (with `/` or `.` separators and an optional `T`), strictly: no natural
/// language, no overflowing dates. Returns the moment and its precision.
pub(crate) fn parse_bound(text: &str) -> Option<(ZonedDateTime, Grain)> {
    let normalized: String = text.replace(['/', '.'], "-");
    let chars: Vec<char> = normalized.chars().collect();
    let normalized: String = chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let digit = |j: Option<usize>| j.and_then(|j| chars.get(j)).is_some_and(char::is_ascii_digit);
            if c == 'T' && digit(i.checked_sub(1)) && digit(Some(i + 1)) {
                ' '
            } else {
                c
            }
        })
        .collect();

    let (date_part, time_part) = match normalized.split_once(char::is_whitespace) {
        Some((date, time)) => (date, Some(time.trim())),
        None => (normalized.as_str(), None),
    };
    let numbers = |part: &str, sep: char, widths: &[(usize, usize)]| -> Option<Vec<i32>> {
        let pieces: Vec<&str> = part.split(sep).collect();
        if pieces.len() != widths.len()
            || pieces
                .iter()
                .zip(widths)
                .any(|(p, (min, max))| p.len() < *min || p.len() > *max || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            return None;
        }
        pieces.iter().map(|p| p.parse().ok()).collect()
    };

    let date = numbers(date_part, '-', &[(4, 4), (1, 2), (1, 2)])?;
    let (time, precision) = match time_part {
        None => (vec![0, 0, 0], Grain::Day),
        Some(time) => match numbers(time, ':', &[(1, 2), (2, 2), (2, 2)]) {
            Some(full) => (full, Grain::Second),
            None => {
                let short = numbers(time, ':', &[(1, 2), (2, 2)])?;
                (vec![short[0], short[1], 0], Grain::Minute)
            }
        },
    };
    if time[0] > 23 || time[1] > 59 || time[2] > 59 {
        return None;
    }
    let civil = laravel::time::civil::DateTime::new(
        i16::try_from(date[0]).ok()?,
        i8::try_from(date[1]).ok()?,
        i8::try_from(date[2]).ok()?,
        i8::try_from(time[0]).ok()?,
        i8::try_from(time[1]).ok()?,
        i8::try_from(time[2]).ok()?,
        0,
    )
    .ok()?;
    Some((civil.in_tz(&php::timezone()).ok()?, precision))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_periods() {
        let period = RelativePeriod::parse("-7d").unwrap();
        assert!(!period.future);
        assert_eq!(period.describe(), "過去 7 天");
        assert_eq!(
            RelativePeriod::parse("＋１Ｍ２ｗ").unwrap().describe(),
            "未來 1 個月 2 週"
        );
        assert!(RelativePeriod::parse("2026-11-12").is_none());
        assert!(RelativePeriod::parse("0d").is_none());
        assert!(RelativePeriod::parse("3x").is_none());
    }

    #[test]
    fn parses_bounds_strictly() {
        assert_eq!(parse_bound("2026/11/12").map(|(_, g)| g), Some(Grain::Day));
        assert_eq!(parse_bound("2026-11-12T08:30").map(|(_, g)| g), Some(Grain::Minute));
        assert_eq!(parse_bound("2026-11-12 08:30:05").map(|(_, g)| g), Some(Grain::Second));
        assert!(parse_bound("2026-02-31").is_none());
        assert!(parse_bound("next monday").is_none());
        assert!(parse_bound("2026-11-12 24:00").is_none());
    }
}
