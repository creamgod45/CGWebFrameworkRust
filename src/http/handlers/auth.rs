//! Login and logout, ported from the PHP `AuthController`: the users are the PHP app's, so its
//! accounts log in here with the same username (or email) and password.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use laravel::view::View;

use crate::models::User;

/// 同一組帳號 + IP 允許的連續失敗次數（PHP `AuthController::MAX_ATTEMPTS`）
const MAX_ATTEMPTS: u32 = 5;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[serde(default)]
    #[validate(required_without(email), max_length(32))]
    username: Option<String>,
    #[serde(default)]
    #[transform(lowercase)]
    #[validate(required_without(username), email, max_length(254))]
    email: Option<String>,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show() -> View {
    view("pages.login", data! {})
}

pub async fn login(
    auth: Auth<User>,
    session: laravel::session::Session,
    login: ValidRequest<Login>,
) -> laravel::Result<Redirect> {
    let locale = crate::lang::locale(&session);
    let username = login.username.as_deref().map(str::trim).filter(|name| !name.is_empty());
    let account = username.or(login.email.as_deref()).unwrap_or_default().to_lowercase();
    let key = format!("login:{account}|{}", login.request().ip());
    let limit = Limit::per_minute(MAX_ATTEMPTS);

    rate_limit::check(&key, limit).await??;

    // 帳號登入先換成 email，再交給 validate 比對密碼（provider 以 email 查使用者）
    let email = match username {
        Some(username) => User::query()
            .filter(User::username.eq(username))
            .first()
            .await?
            .map(|user| user.email),
        None => login.email.clone(),
    };
    let user = match email {
        Some(email) => auth.validate(&email, &login.password).await?,
        None => None,
    };

    let Some(user) = user else {
        rate_limit::hit(&key, limit).await?;
        // 帳號不存在與密碼錯誤回同一則訊息，避免被拿來枚舉帳號
        invalid!(username => crate::lang::trans(&locale, "auth.failed", &[]));
    };

    rate_limit::clear(&key).await?;
    auth.login(&user).remember(login.remember).await?;

    // 最簡單的 toast（PHP toast(__('auth.welcome'), …)）
    let name = user.username.clone().unwrap_or_else(|| user.name.clone());
    crate::notify::Notify::toast(crate::lang::trans(&locale, "auth.welcome", &[("name", name)]))
        .success()
        .timeout(4000)
        .flash(&session);

    // PHP config('app.auth_route_name')：customer.index
    Ok(Redirect::intended(crate::http::handlers::customers::index, ()))
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(redirect!(show))
}
