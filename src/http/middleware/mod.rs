mod handle_inertia_requests;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;

use crate::models::User;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}

/// Shares what the ported pages' layout (`layouts/base-ui.html`) reads: the locale (PHP
/// `SetLocale`), the logged-in user and whether they're an admin (for the menu), the current
/// path, `APP_DEBUG`, and the toasts flashed for this page (PHP `partials.notifications`).
#[middleware]
pub async fn share_layout(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;
    let is_admin = match &user {
        Some(user) => crate::policies::is_admin(user).await?,
        None => false,
    };
    // fetch() 送出的表單會跟著 redirect 取一次頁面（帶 X-Requested-With），接著 JS 才
    // location.assign 到同一頁。那一趟不能把 flash 的通知用掉：重新 flash 留給真正載入的頁面。
    let followed_by_script = request
        .headers()
        .get("x-requested-with")
        .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"XMLHttpRequest"));
    let (locale, notifications) = match request.session() {
        Ok(session) => {
            let queue = session
                .get::<Vec<serde_json::Value>>(crate::notify::SESSION_KEY)
                .unwrap_or_default();
            if followed_by_script && !queue.is_empty() {
                session.flash(crate::notify::SESSION_KEY, &queue);
                (crate::lang::locale(session), Vec::new())
            } else {
                (crate::lang::locale(session), queue)
            }
        }
        Err(_) => (crate::lang::default_locale(), Vec::new()),
    };

    laravel::view::share("locale", locale);
    laravel::view::share("auth_user", user);
    laravel::view::share("menu_is_admin", is_admin);
    laravel::view::share("current_path", request.uri().path().to_owned());
    laravel::view::share("app_debug", laravel::config().app.debug);
    laravel::view::share("notifications", notifications);

    Ok(next.run(request).await)
}
