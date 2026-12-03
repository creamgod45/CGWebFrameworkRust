//! Adapters for authenticated cg-component render fragments.

use crate::models::User;
use cg_component::runtime::render::RenderInput;

/// The logged-in user of a render fragment (PHP `abort_unless(auth()->check(), 403)`).
///
/// # Errors
///
/// 403 for a guest.
pub async fn fragment_user(input: &RenderInput) -> laravel::Result<User> {
    let id: i64 = input.user.as_deref().and_then(|id| id.parse().ok()).unwrap_or_default();
    User::find(id).await?.ok_or_else(|| laravel::abort(403))
}

/// The page a fragment draws for (PHP `MenuContext::url()`): its path, from the URL the browser
/// sent, or `fallback`.
#[must_use]
pub fn page_path(input: &RenderInput, fallback: &str) -> String {
    input
        .url
        .as_deref()
        .and_then(|url| {
            url.split("://")
                .nth(1)
                .map_or(Some(url), |rest| rest.find('/').map(|i| &rest[i..]))
        })
        .map(|path| path.split(['?', '#']).next().unwrap_or_default().to_owned())
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}
