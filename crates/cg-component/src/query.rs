//! PHP's query-string arrays: ordered maps whose values are strings or nested arrays.
//!
//! [`QueryValue`] keeps insertion order like a PHP array, [`parse_str`] reads a raw query string
//! the way PHP's `parse_str` does, and [`build_query`] writes one like Laravel's `Arr::query`
//! (`http_build_query(..., PHP_QUERY_RFC3986)`), so table and pagination URLs match the PHP
//! package byte for byte.

use std::fmt::Write;

/// A PHP query array value: a string, or an ordered map (a list has keys `0`, `1`, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryValue {
    Text(String),
    Map(Vec<(String, Self)>),
}

impl Default for QueryValue {
    fn default() -> Self {
        Self::Map(Vec::new())
    }
}

impl From<&str> for QueryValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for QueryValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl<K: Into<String>, V: Into<Self>> FromIterator<(K, V)> for QueryValue {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut map = Self::default();
        for (key, value) in entries {
            map.insert(key.into(), value.into());
        }
        map
    }
}

impl QueryValue {
    /// A list of strings (keys `0`, `1`, …).
    #[must_use]
    pub fn list<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        Self::Map(
            items
                .into_iter()
                .enumerate()
                .map(|(index, item)| (index.to_string(), Self::Text(item.into())))
                .collect(),
        )
    }

    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Map(_) => None,
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[(String, Self)] {
        match self {
            Self::Map(entries) => entries,
            Self::Text(_) => &[],
        }
    }

    #[must_use]
    pub const fn is_map(&self) -> bool {
        matches!(self, Self::Map(_))
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.entries().iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// PHP `array_is_list`: keys are exactly `0..n` in order.
    #[must_use]
    pub fn is_list(&self) -> bool {
        match self {
            Self::Map(entries) => entries
                .iter()
                .enumerate()
                .all(|(index, (key, _))| *key == index.to_string()),
            Self::Text(_) => false,
        }
    }

    /// Sets a key, replacing an existing one in place (PHP `$array[$key] = …`).
    pub fn insert(&mut self, key: String, value: Self) {
        if !self.is_map() {
            *self = Self::default();
        }
        if let Self::Map(entries) = self {
            match entries.iter_mut().find(|(k, _)| *k == key) {
                Some((_, existing)) => *existing = value,
                None => entries.push((key, value)),
            }
        }
    }

    /// Appends with the next integer key (PHP `$array[] = …`).
    pub fn push(&mut self, value: Self) {
        let next = self
            .entries()
            .iter()
            .filter_map(|(key, _)| php_int_key(key))
            .max()
            .map_or(0, |max| max + 1);
        self.insert(next.to_string(), value);
    }

    /// The map without `keys` (Laravel `Arr::except`).
    #[must_use]
    pub fn except(&self, keys: &[&str]) -> Self {
        Self::Map(
            self.entries()
                .iter()
                .filter(|(key, _)| !keys.contains(&key.as_str()))
                .cloned()
                .collect(),
        )
    }

    /// PHP `array_merge` of two string-keyed maps: later keys replace earlier ones in place,
    /// integer keys are appended and renumbered.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let mut merged = Self::default();
        for (key, value) in self.entries().iter().chain(other.entries()) {
            if php_int_key(key).is_some() {
                merged.push(value.clone());
            } else {
                merged.insert(key.clone(), value.clone());
            }
        }
        merged
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Map(entries) => entries.is_empty(),
            Self::Text(text) => text.is_empty(),
        }
    }
}

/// Whether PHP turns this array key into an integer (`"0"`, `"12"`, `"-3"`, not `"01"`).
#[must_use]
pub fn php_int_key(key: &str) -> Option<i64> {
    let digits = key.strip_prefix('-').unwrap_or(key);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && key != "-0";
    if canonical { key.parse().ok() } else { None }
}

/// PHP `rawurlencode`.
#[must_use]
pub fn rawurlencode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(byte as char),
            _ => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

/// Laravel `Arr::query`: `http_build_query($query, '', '&', PHP_QUERY_RFC3986)`.
#[must_use]
pub fn build_query(query: &QueryValue) -> String {
    let mut pairs = Vec::new();
    for (key, value) in query.entries() {
        append_pairs(&rawurlencode(key), value, &mut pairs);
    }
    pairs.join("&")
}

fn append_pairs(prefix: &str, value: &QueryValue, pairs: &mut Vec<String>) {
    match value {
        QueryValue::Text(text) => pairs.push(format!("{prefix}={}", rawurlencode(text))),
        QueryValue::Map(entries) => {
            for (key, value) in entries {
                append_pairs(&format!("{prefix}%5B{}%5D", rawurlencode(key)), value, pairs);
            }
        }
    }
}

/// PHP `urldecode`: `+` is a space, `%XX` a byte.
#[must_use]
pub fn urldecode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// PHP `parse_str`: `a[]=1&a[]=2&b[c]=3` → `{a: [1, 2], b: {c: 3}}`. A top-level name's `.` and
/// spaces become `_`, as PHP mangles variable names.
#[must_use]
pub fn parse_str(query: &str) -> QueryValue {
    let mut result = QueryValue::default();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = urldecode(raw_key);
        let value = urldecode(raw_value);
        let (base, segments) = split_key(&key);
        if base.is_empty() {
            continue;
        }
        assign(&mut result, base, &segments, QueryValue::Text(value));
    }
    result
}

/// `a.b[c][]` → (`a_b`, [`c`, ``]).
fn split_key(key: &str) -> (String, Vec<String>) {
    let Some(open) = key.find('[') else {
        return (mangle(key), Vec::new());
    };
    let mut segments = Vec::new();
    let mut rest = &key[open..];
    while let Some(stripped) = rest.strip_prefix('[') {
        let Some(close) = stripped.find(']') else { break };
        segments.push(stripped[..close].to_owned());
        rest = &stripped[close + 1..];
    }
    if segments.is_empty() {
        // An unmatched `[` stays part of the name, mangled to `_`.
        return (mangle(key), Vec::new());
    }
    (mangle(&key[..open]), segments)
}

fn mangle(name: &str) -> String {
    name.trim_start_matches(' ').replace(['.', ' ', '['], "_")
}

fn assign(target: &mut QueryValue, key: String, segments: &[String], value: QueryValue) {
    let normalized = php_int_key(&key).map_or(key, |n| n.to_string());
    match segments.split_first() {
        None => target.insert(normalized, value),
        Some((next, rest)) => {
            let mut child = match target.get(&normalized) {
                Some(existing @ QueryValue::Map(_)) => existing.clone(),
                _ => QueryValue::default(),
            };
            if next.is_empty() {
                let mut slot = QueryValue::default();
                if rest.is_empty() {
                    child.push(value);
                } else {
                    let index = child
                        .entries()
                        .iter()
                        .filter_map(|(key, _)| php_int_key(key))
                        .max()
                        .map_or(0, |max| max + 1)
                        .to_string();
                    assign(&mut slot, index.clone(), rest, value);
                    if let Some(inner) = slot.get(&index) {
                        child.insert(index, inner.clone());
                    }
                }
            } else {
                assign(&mut child, next.clone(), rest, value);
            }
            target.insert(normalized, child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_like_http_build_query() {
        let query: QueryValue = [
            (
                "orders",
                [
                    ("search", QueryValue::from("a b")),
                    ("columns", QueryValue::list(["", "x"])),
                    ("filters", [("s", QueryValue::list(["p", "q"]))].into_iter().collect()),
                ]
                .into_iter()
                .collect::<QueryValue>(),
            ),
            ("orders_page", QueryValue::from("2")),
            ("e", QueryValue::default()),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            build_query(&query),
            "orders%5Bsearch%5D=a%20b&orders%5Bcolumns%5D%5B0%5D=&orders%5Bcolumns%5D%5B1%5D=x&orders%5Bfilters%5D%5Bs%5D%5B0%5D=p&orders%5Bfilters%5D%5Bs%5D%5B1%5D=q&orders_page=2"
        );
    }

    #[test]
    fn parses_like_parse_str() {
        let parsed = parse_str("a.b=1&c[]=x&c[]=y&d[k][]=1&0=z&f[0]=n&g=1&g=2&s=a+b%21");
        assert_eq!(parsed.get("a_b"), Some(&QueryValue::from("1")));
        assert_eq!(parsed.get("c"), Some(&QueryValue::list(["x", "y"])));
        assert_eq!(parsed.get("d").and_then(|d| d.get("k")), Some(&QueryValue::list(["1"])));
        assert_eq!(parsed.get("0"), Some(&QueryValue::from("z")));
        assert_eq!(parsed.get("g"), Some(&QueryValue::from("2")));
        assert_eq!(parsed.get("s"), Some(&QueryValue::from("a b!")));
        assert_eq!(
            parsed.entries().iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            ["a_b", "c", "d", "0", "f", "g", "s"]
        );
    }
}
