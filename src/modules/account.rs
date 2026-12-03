//! PHP `AuthController` (register, email verification), `ProfileController`, `NotifyController`
//! and the `demo-email-invite` preview route.

use cg_component::runtime::render::RenderInput;
use laravel::prelude::*;
use laravel::view::Html;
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
pub(crate) fn verification_notice(locale: &str, email: &str) -> Value {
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

// ---------------------------------------------------------------- profile

pub(crate) async fn profile_data(locale: &str, user: &User) -> Value {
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

/// The render fragment (page mode only). No `id` param: a profile is always the logged-in
/// user's own, so a browser-chosen id would be an open door.
pub async fn render_profile(input: RenderInput) -> laravel::Result<Html> {
    let user = crate::cg::render::fragment_user(&input).await?;
    laravel::abort_unless(input.param("mode").unwrap_or("page") == "page", 404)?;
    let locale = lang::default_locale_for(&input);
    view(
        "partials.profile.page",
        data! { profile => profile_data(&locale, &user).await, standalone => true, current_path => "/profile" },
    )
    .render()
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
