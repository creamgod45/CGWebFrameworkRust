//! PHP `AuthController` (register, email verification), `ProfileController`, `NotifyController`
//! and the `demo-email-invite` preview route.

use cg_component::runtime::render::RenderInput;
use laravel::auth::{Auth, Authenticated, EmailVerification, VerificationEmail};
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::validation::invalid;
use laravel::view::{Html, View};
use serde_json::{Value, json};

use crate::lang;
use crate::models::User;
use crate::notify::{Notify, NotifyAction};

pub fn register() {
    cg_component::runtime::render::register("profile", render_profile);
    cg_component::runtime::render::register("App\\Http\\Controllers\\ProfileController", render_profile);
    cg_component::runtime::render::register("notify", render_notify);
    cg_component::runtime::render::register("App\\Http\\Controllers\\NotifyController", render_notify);
}

/// Where a login or registration lands (PHP `config('app.auth_route_name')`: `customer.index`).
pub const HOME: &str = "/customer/index";

/// The "please verify" callout with a resend action (PHP `verify-email` and the profile page).
fn verification_notice(locale: &str, email: &str) -> Value {
    Notify::callout(lang::trans(
        locale,
        "auth.verification.notice",
        &[("email", email.to_owned())],
    ))
    .warning()
    .title(lang::trans(locale, "auth.verification.title", &[]))
    .stay(false)
    .action(
        NotifyAction::new("resend")
            .label(lang::trans(locale, "auth.registered.resend", &[]))
            .url("/verification/send", "POST"),
    )
    .to_json(locale)
}

// ---------------------------------------------------------------- register

pub async fn show_register() -> View {
    view("pages.register", data! {})
}

#[laravel::input]
#[validate(anyone)]
pub struct RegisterForm {
    #[validate(required, min_length(3), max_length(32))]
    username: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(254))]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    password_confirmation: Option<Password>,
}

/// POST /register: creates the user, queues the verification link and logs them in.
pub async fn store_register(
    auth: Auth<User>,
    session: Session,
    verification: EmailVerification<User>,
    Valid(form): Valid<RegisterForm>,
) -> laravel::Result<Redirect> {
    let locale = lang::locale(&session);
    let mut form = form;
    form.username = form.username.trim().to_owned();
    form.email = form.email.trim().to_owned();
    let attribute = |key: &str| lang::trans(&locale, &format!("view.components.{key}"), &[]);
    if !form
        .username
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    {
        invalid!(username => lang::trans(&locale, "validation.regex", &[("attribute", attribute("username"))]));
    }
    if User::query()
        .filter(User::username.eq(form.username.as_str()))
        .exists()
        .await?
    {
        invalid!(username => lang::trans(&locale, "validation.unique", &[("attribute", attribute("username"))]));
    }
    if User::query()
        .filter(User::email.eq(form.email.as_str()))
        .exists()
        .await?
    {
        invalid!(email => lang::trans(&locale, "validation.unique", &[("attribute", attribute("email"))]));
    }
    if form.password_confirmation.as_ref().map(AsRef::as_ref) != Some(form.password.as_ref()) {
        invalid!(password => lang::trans(&locale, "validation.confirmed", &[("attribute", attribute("password"))]));
    }
    // Password::defaults()：至少 8 個字元
    if form.password.as_ref().chars().count() < 8 {
        invalid!(password => lang::trans(&locale, "validation.min.string", &[("attribute", attribute("password")), ("min", "8".to_owned())]));
    }

    let user = create!(User {
        name: form.username.clone(),
        username: Some(form.username.clone()),
        email: form.email.clone(),
        email_verified_at: None::<laravel::time::Timestamp>,
        password: laravel::hash::make(form.password.as_ref()).await?,
    })
    .await?;
    // PHP Registered 事件的 listener：寄出（排入 queue）驗證信
    verification.send_link(&user).await?;
    auth.login(&user).await?;

    // 帶動作的 callout：不自動關、也不給關閉鈕，使用者只能從動作離開
    Notify::callout(lang::trans(
        &locale,
        "auth.registered.message",
        &[("email", user.email.clone())],
    ))
    .success()
    .title(lang::trans(&locale, "auth.registered.title", &[]))
    .delay(600)
    .stay(false)
    .action(NotifyAction::new("confirm").label(lang::trans(&locale, "auth.registered.start", &[])))
    .action(
        NotifyAction::new("resend")
            .label(lang::trans(&locale, "auth.registered.resend", &[]))
            .url("/verification/send", "POST")
            .params(json!({ "email": user.email })),
    )
    .flash(&session);
    Ok(Redirect::to(HOME))
}

// ---------------------------------------------------------------- email verification

/// GET /email/verify: the notice for users who haven't verified yet.
#[laravel::auth::page(verification_notice)]
pub async fn verify_notice(user: Authenticated<User>, session: Session) -> laravel::Result<Response> {
    use laravel::auth::MustVerifyEmail;
    if user.has_verified_email() {
        return Ok(Redirect::to(HOME).into_response());
    }
    let locale = lang::locale(&session);
    Ok(view(
        "pages.verify-email",
        data! { notice => verification_notice(&locale, &user.email) },
    )
    .into_response())
}

/// GET /email/verify/{id}/{hash}: the link in the email; the signature is checked by `verify`.
#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>, session: Session) -> laravel::Result<Redirect> {
    verification.verify().await?;
    Notify::toast(lang::trans(&lang::locale(&session), "auth.verification.done", &[]))
        .success()
        .flash(&session);
    Ok(Redirect::to(HOME))
}

/// POST /verification/send: the callout action that resends the link, reported with a toast.
pub async fn resend(
    user: Authenticated<User>,
    session: Session,
    verification: EmailVerification<User>,
) -> laravel::Result<Redirect> {
    use laravel::auth::MustVerifyEmail;
    let locale = lang::locale(&session);
    if user.has_verified_email() {
        Notify::toast(lang::trans(&locale, "auth.verification.already", &[])).flash(&session);
        return Ok(Redirect::back());
    }
    verification.send_link(&user).await?;
    Notify::toast(lang::trans(
        &locale,
        "auth.verification.sent",
        &[("email", user.email.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::back())
}

/// GET /demo-email-invite: renders the real verification email (with a working link) without
/// sending it. Only outside production, because the link works.
pub async fn demo_email(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Html> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;
    let url = verification.url(&user)?;
    let email = VerificationEmail { url: url.clone() };
    let _ = email;
    view("laravel::auth.verify-email", data! { url => url, minutes => 60 }).render()
}

// ---------------------------------------------------------------- profile

async fn profile_data(locale: &str, user: &User) -> Value {
    use laravel::auth::MustVerifyEmail;
    json!({
        "name": user.name,
        "username": user.username,
        "email": user.email,
        "avatar": user.avatar_url(),
        "avatar_name": user.avatar.as_deref().and_then(|a| a.rsplit('/').next()),
        "initial": user.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
        "notice": (!user.has_verified_email()).then(|| verification_notice(locale, &user.email)),
    })
}

/// GET /profile
pub async fn show_profile(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    Ok(view(
        "pages.profile",
        data! { profile => profile_data(&locale, &user).await },
    ))
}

/// The render fragment (page mode only). No `id` param: a profile is always the logged-in
/// user's own, so a browser-chosen id would be an open door.
pub async fn render_profile(input: RenderInput) -> laravel::Result<Html> {
    let user = super::fragment_user(&input).await?;
    laravel::abort_unless(input.param("mode").unwrap_or("page") == "page", 404)?;
    let locale = lang::default_locale_for(&input);
    view(
        "partials.profile.page",
        data! { profile => profile_data(&locale, &user).await, standalone => true, current_path => "/profile" },
    )
    .render()
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileForm {
    #[validate(required, max_length(64))]
    name: String,
    #[serde(default)]
    avatar: Option<laravel::http::UploadedFile>,
    #[serde(default)]
    avatar_file: Option<i64>,
    #[serde(default)]
    remove_avatar: bool,
}

/// POST /profile
pub async fn update_profile(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<ProfileForm>,
) -> laravel::Result<Redirect> {
    let mut user = User::find(user.id).await?.or_abort(404)?;
    let mut avatar = user.avatar.clone();
    if form.remove_avatar {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        avatar = None;
    }
    // FileDrop 上傳完成後送來的檔案 id：搬進 avatars/，讓 File 記錄退場
    if let Some(file) = form.avatar_file {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        avatar = Some(super::claim_uploaded_file(file, "avatars", user.id, "image/").await?);
    }
    if let Some(upload) = &form.avatar {
        let extension = upload.extension().unwrap_or("bin").to_ascii_lowercase();
        if !["jpg", "jpeg", "png", "webp"].contains(&extension.as_str()) {
            invalid!(avatar => lang::trans(&lang::locale(&session), "validation.mimes", &[("attribute", "avatar".to_owned()), ("values", "jpg, jpeg, png, webp".to_owned())]));
        }
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        let name = format!("avatars/{}.{extension}", laravel::str::random(40));
        tokio::fs::create_dir_all(crate::storage::public_path("avatars"))
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        tokio::fs::copy(upload.path(), crate::storage::public_path(&name))
            .await
            .map_err(|error| laravel::Error::msg(format!("Failed to write avatar to the public disk: {error}")))?;
        avatar = Some(name);
    }
    let name = form.name.trim().to_owned();
    if name.is_empty() {
        invalid!(name => lang::trans(&lang::locale(&session), "validation.required", &[("attribute", "name".to_owned())]));
    }
    laravel::model::update!(user { name, avatar }).await?;
    Notify::toast(lang::trans(&lang::locale(&session), "profile.saved", &[]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/profile"))
}

// ---------------------------------------------------------------- remote notify

/// Toasts and callouts rendered by the server (PHP `NotifyController`): the same markup as the
/// inline ones. The browser sends the options; `actions` is a JSON string because render params
/// are scalars.
pub async fn render_notify(input: RenderInput) -> laravel::Result<Html> {
    let locale = lang::default_locale_for(&input);
    let kind = if input.param("kind") == Some("callout") {
        "callout"
    } else {
        "toast"
    };
    let actions: Vec<Value> = serde_json::from_str(input.param("actions").unwrap_or("[]")).unwrap_or_default();
    let text = |key: &str| input.param(key).unwrap_or_default().to_owned();
    let number = |key: &str| input.param(key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let r#type = input
        .param("type")
        .filter(|t| matches!(*t, "success" | "warning" | "danger" | "info"))
        .unwrap_or("info");
    let actions: Vec<Value> = actions
        .into_iter()
        .filter_map(|action| {
            let object = action.as_object()?;
            let key = object.get("key").and_then(Value::as_str).unwrap_or("custom");
            let mut built = NotifyAction::new(key);
            if let Some(label) = object.get("label").and_then(Value::as_str) {
                built = built.label(label);
            }
            if let Some(style) = object.get("style").and_then(Value::as_str) {
                built = built.style(style);
            }
            if let Some(url) = object.get("url").and_then(Value::as_str) {
                built = built.url(url, object.get("method").and_then(Value::as_str).unwrap_or("POST"));
            }
            if let Some(event) = object.get("event").and_then(Value::as_str) {
                built = built.event(event);
            }
            if let Some(params) = object.get("params").filter(|p| !p.is_null()) {
                built = built.params(params.clone());
            }
            if let Some(destructive) = object.get("destructive").and_then(Value::as_bool) {
                built = built.destructive(destructive);
            }
            Some(built.to_json_public(&locale))
        })
        .collect();
    let payload = json!({
        // 沿用前端傳來的 id，前端才對得上自己的 pending map
        "id": input.param("id").map_or_else(|| format!("ntf-{}", laravel::str::random(8)), str::to_owned),
        "kind": kind,
        "type": r#type,
        "title": input.param("title").filter(|t| !t.is_empty()),
        "message": text("message"),
        "timeout": number("timeout"),
        "delay": number("delay"),
        "dismissible": !matches!(input.param("dismissible"), Some("0" | "false" | "")),
        "actions": actions,
    });
    view("partials.notify.notification", data! { payload => payload }).render()
}
