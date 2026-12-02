//! PHP `Support/SafeUrl`: which URLs a component may put in `href` / `src`.

/// Navigation links: relative URLs plus `http`, `https`, `mailto` and `tel`.
#[must_use]
pub fn link(url: &str) -> bool {
    matches(url, &["http", "https", "mailto", "tel"])
}

/// Media sources and other in-site endpoints: relative URLs plus `http` and `https`.
#[must_use]
pub fn http(url: &str) -> bool {
    matches(url, &["http", "https"])
}

fn matches(url: &str, schemes: &[&str]) -> bool {
    if url.is_empty() {
        return true;
    }

    // Browsers strip leading whitespace and read `\` as `/`, so a value that looks relative
    // here could become another scheme or a protocol-relative URL there.
    if url.chars().any(|c| c <= ' ' || c == '\x7f' || c == '\\') {
        return false;
    }

    if url.starts_with(['/', '#', '?']) {
        return true;
    }

    match scheme(url) {
        None => true,
        Some(scheme) => schemes.iter().any(|allowed| scheme.eq_ignore_ascii_case(allowed)),
    }
}

/// The scheme `parse_url` would find: letters, digits, `+ - .` before the first `:`, which must
/// come before any `/ ? #`. `host:8080` is a port, not a scheme, as in PHP.
fn scheme(url: &str) -> Option<&str> {
    let (candidate, rest) = url.split_once(':')?;

    let valid = candidate.starts_with(|c: char| c.is_ascii_alphabetic())
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let is_port = !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());

    (valid && !is_port).then_some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_and_allowed_schemes() {
        for url in [
            "",
            "/docs",
            "#top",
            "?page=2",
            "file.html",
            "//cdn.example.com/a.png",
            "HTTPS://x.test",
            "mailto:a@b.test",
        ] {
            assert!(link(url), "{url}");
        }
    }

    #[test]
    fn rejects_dangerous_urls() {
        for url in [
            "javascript:alert(1)",
            " javascript:x",
            "java\nscript:x",
            "\\\\evil.test",
            "data:text/html,x",
        ] {
            assert!(!link(url), "{url:?}");
        }
        assert!(!http("mailto:a@b.test"));
    }
}
