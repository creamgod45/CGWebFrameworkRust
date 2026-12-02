use std::borrow::Cow;

use laravel::view::Html;

/// Escapes text the way PHP's `e()` does (`htmlspecialchars` with `ENT_QUOTES`), so attribute
/// values and labels come out byte-for-byte like the Blade templates...
#[must_use]
pub fn escape(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"', '\'']) {
        return Cow::Borrowed(text);
    }

    let mut escaped = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            other => escaped.push(other),
        }
    }

    Cow::Owned(escaped)
}

/// A component's text content: plain text is escaped, `Html` is trusted markup written as is.
#[derive(Clone, Debug)]
pub enum Content {
    Text(String),
    Html(Html),
}

impl Content {
    #[must_use]
    pub fn to_markup(&self) -> Cow<'_, str> {
        match self {
            Self::Text(text) => escape(text),
            Self::Html(html) => Cow::Borrowed(html.as_str()),
        }
    }

    /// What PHP's `(string) $content` gives: the text itself, or the markup.
    #[must_use]
    pub fn as_source(&self) -> &str {
        match self {
            Self::Text(text) => text,
            Self::Html(html) => html.as_str(),
        }
    }

    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Html(_) => None,
        }
    }
}

impl From<&str> for Content {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Content {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Html> for Content {
    fn from(html: Html) -> Self {
        Self::Html(html)
    }
}

/// PHP's `hash('xxh128', $seed)`: lowercase hex, used to derive stable state scopes.
pub(crate) fn xxh128(seed: &str) -> String {
    format!("{:032x}", xxhash_rust::xxh3::xxh3_128(seed.as_bytes()))
}

/// A process-wide sequence standing in for PHP's `spl_object_id()`: a seed that differs per
/// component instance when the caller gave no key.
pub(crate) fn next_instance() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Laravel's `Str::slug()` for ASCII input: `_` becomes `-`, other punctuation is dropped, runs
/// of `-` and whitespace collapse to one `-`.
pub(crate) fn laravel_slug(text: &str) -> String {
    let mut slug = String::with_capacity(text.len());
    for character in text.chars() {
        let character = if character == '_' { '-' } else { character };
        if character.is_alphanumeric() {
            slug.extend(character.to_lowercase());
        } else if (character == '-' || character.is_whitespace()) && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn xxh128_matches_php() {
        assert_eq!(super::xxh128("card-test"), "c17632309ecc09d1b812c1a4478bce78");
    }
}
