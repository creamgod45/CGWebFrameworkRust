//! SQL search helpers shared by domain queries.

/// PHP's LIKE escaping (`\`, `%`, `_`) before wrapping in `%…%`.
#[must_use]
pub fn like_pattern(keyword: &str) -> String {
    format!(
        "%{}%",
        keyword.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
    )
}
