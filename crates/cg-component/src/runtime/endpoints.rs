//! Site-specific endpoint URLs, ported from PHP `App\Support\SiteEndpoints`.
//!
//! The render and Linker endpoints live under a prefix derived from `APP_KEY`, so every site gets
//! its own URLs. The browser finds them through `<html data-cg-endpoints="m-…">` and a meta tag of
//! that name whose content is `{"r": render, "t": render token, "l": linker}`
//! (`resources/js/endpoints.js`).

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::html::escape;

pub const PURPOSE_PREFIX: &str = "cg:endpoint-prefix:v1";
pub const PURPOSE_META: &str = "cg:endpoint-meta:v1";

/// The first 16 hex characters of `HMAC-SHA256(purpose, key)`, as PHP `derive()`. An empty key
/// gives sixteen zeros (PHP does this in the console; here it keeps tests without a key working).
#[must_use]
pub fn derive(purpose: &str, key: &str) -> String {
    if key.is_empty() {
        return "0".repeat(16);
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC accepts any key length");
    mac.update(purpose.as_bytes());
    hex::encode(mac.finalize().into_bytes())[..16].to_owned()
}

/// `APP_KEY` exactly as configured (PHP hashes the string, `base64:` prefix included).
#[must_use]
pub fn app_key() -> String {
    laravel::config().app.key.clone().unwrap_or_default()
}

/// The URL prefix segment for this site's endpoints.
#[must_use]
pub fn prefix() -> String {
    derive(PURPOSE_PREFIX, &app_key())
}

/// The name of the meta tag that carries the endpoint URLs.
#[must_use]
pub fn meta_name() -> String {
    format!("m-{}", derive(PURPOSE_META, &app_key()))
}

#[must_use]
pub fn render_url() -> String {
    format!("/{}/render", prefix())
}

#[must_use]
pub fn render_token_url() -> String {
    format!("/{}/render/token", prefix())
}

#[must_use]
pub fn linker_url() -> String {
    format!("/{}/linker", prefix())
}

/// The meta tag's JSON payload.
#[must_use]
pub fn meta_payload() -> String {
    serde_json::json!({ "r": render_url(), "t": render_token_url(), "l": linker_url() }).to_string()
}

/// ` data-cg-endpoints="m-…"`, for the `<html>` element.
#[must_use]
pub fn html_attribute() -> String {
    format!(" data-cg-endpoints=\"{}\"", escape(&meta_name()))
}

/// The head tags the JavaScript runtime reads: CSRF token, render token and endpoints.
#[must_use]
pub fn head_tags(csrf_token: &str, render_token: &str) -> String {
    format!(
        "<meta name=\"csrf-token\" content=\"{}\">\n<meta name=\"render-token\" content=\"{}\">\n<meta name=\"{}\" content=\"{}\">",
        escape(csrf_token),
        escape(render_token),
        escape(&meta_name()),
        escape(&meta_payload()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derive_matches_php_hash_hmac() {
        // php -r 'echo substr(hash_hmac("sha256", "cg:endpoint-prefix:v1", "base64:test"), 0, 16);'
        assert_eq!(derive(PURPOSE_PREFIX, "base64:test"), "b9e1c0a81cd3626f");
        assert_eq!(derive(PURPOSE_META, "base64:test"), "a83624ab02b1bade");
        assert_eq!(derive(PURPOSE_PREFIX, ""), "0000000000000000");
    }
}
