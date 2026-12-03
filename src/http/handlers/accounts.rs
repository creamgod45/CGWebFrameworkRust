//! HTTP handlers for registration, email verification, and profile updates.

use laravel::auth::{Auth, Authenticated, EmailVerification, VerificationEmail};
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::validation::invalid;
use laravel::view::{Html, View};
use serde_json::json;

use crate::lang;
use crate::models::User;
use crate::modules::account;
use crate::notify::{Notify, NotifyAction};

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
    Ok(Redirect::to(account::HOME))
}

// ---------------------------------------------------------------- email verification

/// GET /email/verify: the notice for users who haven't verified yet.
#[laravel::auth::page(verification_notice)]
pub async fn verify_notice(user: Authenticated<User>, session: Session) -> laravel::Result<Response> {
    use laravel::auth::MustVerifyEmail;
    if user.has_verified_email() {
        return Ok(Redirect::to(account::HOME).into_response());
    }
    let locale = lang::locale(&session);
    Ok(view(
        "pages.verify-email",
        data! { notice => account::verification_notice(&locale, &user.email) },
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
    Ok(Redirect::to(account::HOME))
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

/// GET /profile
pub async fn show_profile(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    Ok(view(
        "pages.profile",
        data! { profile => account::profile_data(&locale, &user).await },
    ))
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
        avatar = Some(crate::actions::files::claim_uploaded_file(file, "avatars", user.id, "image/").await?);
    }
    if let Some(upload) = &form.avatar {
        let extension = upload.extension().unwrap_or("bin").to_ascii_lowercase();
        if !["jpg", "jpeg", "png", "webp"].contains(&extension.as_str()) {
            invalid!(avatar => lang::trans(&lang::locale(&session), "validation.mimes", &[("attribute", "avatar".to_owned()), ("values", "jpg, jpeg, png, webp".to_owned())]));
        }
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        let name = format!("{}.{extension}", laravel::str::random(40));
        avatar = Some(upload.store_as("avatars", name).disk("public").await?);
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
