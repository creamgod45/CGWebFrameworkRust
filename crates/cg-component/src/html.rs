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
