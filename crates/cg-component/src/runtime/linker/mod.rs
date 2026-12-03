//! Linker: RPC from the DOM to Rust components, ported from the PHP `App\Linker` package.
//!
//! The browser (`resources/js/linker.js`) sends "which method, with what arguments"; the server
//! answers with `data` for the client state store and a `pipeline` of named actions (see
//! [`LinkerResponse`]). There is no eval: the browser can only run the actions it registered.
//!
//! * **Stateful** components keep their state on the server ([`store`]). The page holds an
//!   instance uuid and a revision; `POST /{prefix}/linker` with
//!   `{component, instance, rev, method, args}` locks the instance, checks the revision, calls the
//!   method and saves the new state.
//! * **Stateless** components are built fresh for each call. The page holds a signed URL,
//!   `POST /{prefix}/linker/stateless/{alias}/call?user=…&absolute_expires_at=…&expires=…&signature=…`
//!   with `{method, args}`, and every reply carries a renewed URL.
//!
//! PHP finds exposed methods through `#[Computable]` and arguments through `#[Validate]`. Here a
//! component lists its methods in [`LinkerComponent::METHODS`] and `call` matches on the name:
//!
//! ```ignore
//! #[derive(Default, Serialize, Deserialize)]
//! struct Counter { count: i64 }
//!
//! impl LinkerComponent for Counter {
//!     const ALIAS: &'static str = "counter";
//!     const METHODS: &'static [&'static str] = &["increment"];
//!
//!     async fn call(&mut self, _: &LinkerContext, method: &str, _: Args) -> laravel::Result<LinkerResponse> {
//!         self.count += 1;
//!         Ok(LinkerResponse::ok().data("count", self.count))
//!     }
//! }
//! ```

mod response;
pub mod store;

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{OnceLock, RwLock};

use laravel::auth::Authenticatable;
use laravel::cache::{self, LockTimeout};
use laravel::http::{Request, Response, StatusCode};
use laravel::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

pub use response::{Action, BUILTIN_ACTIONS, FailureKind, LinkerResponse, On, messages};

use super::endpoints;
use crate::Attributes;

/// Method arguments: the JSON object the browser sent as `args`.
pub type Args = Map<String, Value>;

/// Minimum milliseconds between submissions (`data-linker-min-delay`, PHP 0.8 s).
pub const MIN_DELAY_MS: u64 = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkerMode {
    Stateful,
    Stateless,
}

/// What a component knows about the call.
#[derive(Clone, Debug)]
pub struct LinkerContext {
    /// The logged-in user's id, as text.
    pub user: String,
    pub alias: &'static str,
    /// The stateful instance uuid; `None` for stateless calls and while mounting.
    pub instance: Option<String>,
    /// The `Referer` header, when the browser sent one.
    pub referer: Option<String>,
    /// The session's `locale` (PHP `app()->getLocale()` after `SetLocale`), when one is set.
    pub locale: Option<String>,
}

/// A component the browser can call.
pub trait LinkerComponent: Serialize + DeserializeOwned + Default + Send + Sync + 'static {
    /// `data-linker` value and registry key: `^[a-z][a-zA-Z0-9]*$`.
    const ALIAS: &'static str;
    const MODE: LinkerMode = LinkerMode::Stateful;
    /// Methods the browser may call (PHP `#[Computable]`): `^[a-zA-Z][a-zA-Z0-9]*$`.
    const METHODS: &'static [&'static str];
    /// Pages calls may come from: path patterns such as `/orders/*`. Empty allows any page.
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &[];

    /// Sets up a stateful instance from the page's parameters.
    fn mount(&mut self, _context: &LinkerContext, _params: &Args) -> impl Future<Output = laravel::Result<()>> + Send {
        async { Ok(()) }
    }

    /// Runs after the state is restored, before every call.
    fn booted(&mut self, _context: &LinkerContext) {}

    /// Handles `method`, one of [`Self::METHODS`]. An `Err` becomes a failure by its HTTP status
    /// (401/403 policy, 404 not found, 409 conflict, 422 validation, otherwise fatal).
    fn call(
        &mut self,
        context: &LinkerContext,
        method: &str,
        args: Args,
    ) -> impl Future<Output = laravel::Result<LinkerResponse>> + Send;
}

// ---------------------------------------------------------------- registry

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

struct Dispatched {
    response: LinkerResponse,
    state: Value,
}

#[derive(Clone, Copy)]
struct Entry {
    mode: LinkerMode,
    dispatch: fn(Option<Value>, LinkerContext, String, Args) -> BoxFuture<Dispatched>,
}

fn registry() -> &'static RwLock<HashMap<&'static str, Entry>> {
    static REGISTRY: OnceLock<RwLock<HashMap<&'static str, Entry>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Makes `C` callable from the browser.
///
/// # Panics
///
/// Panics when the alias or a method name doesn't follow the PHP naming rules.
pub fn register<C: LinkerComponent>() {
    assert!(valid_alias(C::ALIAS), "Linker alias 不合法：{}", C::ALIAS);
    for method in C::METHODS {
        assert!(valid_method(method), "Linker 方法名稱不合法：{}::{method}", C::ALIAS);
    }
    registry().write().expect("linker registry").insert(
        C::ALIAS,
        Entry {
            mode: C::MODE,
            dispatch: |state, context, method, args| Box::pin(dispatch::<C>(state, context, method, args)),
        },
    );
}

fn entry(alias: &str) -> Option<(&'static str, Entry)> {
    registry()
        .read()
        .expect("linker registry")
        .get_key_value(alias)
        .map(|(alias, entry)| (*alias, *entry))
}

fn valid_alias(alias: &str) -> bool {
    alias.len() <= 64
        && alias.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && alias.chars().all(|c| c.is_ascii_alphanumeric())
}

fn valid_method(method: &str) -> bool {
    method.len() <= 64
        && method.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && method.chars().all(|c| c.is_ascii_alphanumeric())
}

/// PHP `LinkerComponent::dispatch`: referer, exposed method, then the call.
async fn dispatch<C: LinkerComponent>(
    state: Option<Value>,
    context: LinkerContext,
    method: String,
    args: Args,
) -> Dispatched {
    let mut component = match state {
        None => C::default(),
        Some(state) => match serde_json::from_value::<C>(state) {
            Ok(component) => component,
            Err(_) => {
                return Dispatched {
                    response: LinkerResponse::fail(FailureKind::Expired),
                    state: Value::Null,
                };
            }
        },
    };
    component.booted(&context);

    let response = if !referer_allowed(C::ALLOWS_REFERER_URLS, context.referer.as_deref()) {
        LinkerResponse::policy(messages::REFERER)
    } else if !C::METHODS.contains(&method.as_str()) {
        LinkerResponse::policy(messages::UNKNOWN_METHOD)
    } else {
        match component.call(&context, &method, args).await {
            Ok(response) => response,
            Err(error) => failure_for(&error),
        }
    };

    Dispatched {
        response,
        state: serde_json::to_value(&component).unwrap_or(Value::Null),
    }
}

fn failure_for(error: &laravel::Error) -> LinkerResponse {
    match error.status().as_u16() {
        401 => LinkerResponse::policy(messages::UNAUTHENTICATED),
        403 => LinkerResponse::fail(FailureKind::Policy),
        404 => LinkerResponse::not_found(),
        409 => LinkerResponse::fail(FailureKind::Conflict),
        422 => LinkerResponse::fail(FailureKind::Validation),
        _ => {
            tracing_error(error);
            let response = LinkerResponse::fail(FailureKind::Fatal);
            if laravel::config().app.debug {
                response.message(&error.to_string())
            } else {
                response
            }
        }
    }
}

fn tracing_error(error: &laravel::Error) {
    eprintln!("linker: {error}");
}

/// Same-origin pages matching one of the path patterns (`*` matches anything). A request without
/// a `Referer` passes, as PHP does unless `linker.require_referer` is on.
fn referer_allowed(patterns: &[&str], referer: Option<&str>) -> bool {
    if patterns.is_empty() {
        return true;
    }
    let Some(referer) = referer else {
        return true;
    };
    let path = referer
        .split_once("://")
        .map_or(referer, |(_, rest)| rest.find('/').map_or("/", |slash| &rest[slash..]));
    let path = path.split(['?', '#']).next().unwrap_or("/");
    patterns.iter().any(|pattern| wildcard(pattern, path))
}

fn wildcard(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, tail)) => {
            text.starts_with(head)
                && (0..=text.len() - head.len())
                    .any(|skip| text.is_char_boundary(head.len() + skip) && wildcard(tail, &text[head.len() + skip..]))
        }
    }
}

// ---------------------------------------------------------------- mounting

/// The attributes a mounted component's host element needs.
#[derive(Clone, Debug)]
pub struct LinkerMount {
    pub attributes: Attributes,
}

impl LinkerMount {
    /// ` data-linker="…" …`, for a template.
    #[must_use]
    pub fn html(&self) -> String {
        self.attributes.render(&[])
    }
}

fn user_id<U: Authenticatable>(user: &U) -> String {
    match serde_json::to_value(user.auth_id()) {
        Ok(Value::String(id)) => id,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

/// Mounts `C` for `user` (PHP `@linker`): creates a stateful instance, or signs a stateless URL.
///
/// # Errors
///
/// Fails when the component isn't registered, when a stateless component gets parameters, or when
/// the cache or URL signing fails.
pub async fn mount<C: LinkerComponent, U: Authenticatable>(user: &U, params: Args) -> laravel::Result<LinkerMount> {
    if entry(C::ALIAS).is_none() {
        return Err(laravel::Error::msg(format!("Linker 元件 {} 尚未註冊。", C::ALIAS)));
    }
    let user_id = user_id(user);
    let mut attributes = Attributes::default();
    attributes.set("data-linker", C::ALIAS);

    match C::MODE {
        LinkerMode::Stateful => {
            let context = LinkerContext {
                user: user_id.clone(),
                alias: C::ALIAS,
                instance: None,
                referer: None,
                locale: None,
            };
            let mut component = C::default();
            component.mount(&context, &params).await?;
            let state = serde_json::to_value(&component).map_err(|error| laravel::Error::msg(error.to_string()))?;
            let instance = store::create(&user_id, C::ALIAS, state).await?;
            attributes.set("data-linker-instance", instance);
            attributes.set("data-linker-rev", "0");
        }
        LinkerMode::Stateless => {
            if !params.is_empty() {
                return Err(laravel::Error::msg(format!(
                    "無狀態 Linker 元件 {} 不接受掛載參數。",
                    C::ALIAS
                )));
            }
            let absolute = store::now() + store::MAX_LIFETIME;
            attributes.set("data-linker-mode", "stateless");
            attributes.set("data-linker-url", stateless_url::<U>(C::ALIAS, &user_id, absolute)?);
        }
    }
    attributes.set("data-linker-min-delay", MIN_DELAY_MS.to_string());

    Ok(LinkerMount { attributes })
}

fn stateless_url<U: Authenticatable>(alias: &str, user: &str, absolute: i64) -> laravel::Result<String> {
    let remaining = (absolute - store::now()).clamp(1, store::IDLE);
    laravel::url::temporary_signed_route(
        stateless::<U>,
        remaining.seconds(),
        vec![
            ("prefix", endpoints::prefix()),
            ("alias", alias.to_owned()),
            ("user", user.to_owned()),
            ("absolute_expires_at", absolute.to_string()),
        ],
    )
}

/// `data-linker-bind`: several triggers on one element (PHP `@linkerBind`).
///
/// # Errors
///
/// Returns a message for a key PHP doesn't allow.
pub fn bind(bindings: &Value) -> Result<(String, String), String> {
    const KEYS: &[&str] = &["on", "call", "args", "value", "extra", "debounce", "prevent", "confirm"];
    const CONFIRM_KEYS: &[&str] = &["message", "title", "label", "target", "danger"];
    let list = bindings.as_array().ok_or("linkerBind 需要陣列。")?;
    for binding in list {
        let object = binding.as_object().ok_or("linkerBind 的每一項都要是物件。")?;
        for (key, value) in object {
            if !KEYS.contains(&key.as_str()) {
                return Err(format!("linkerBind 不認得 {key}。"));
            }
            if key == "confirm"
                && let Some(confirm) = value.as_object()
                && let Some(bad) = confirm.keys().find(|k| !CONFIRM_KEYS.contains(&k.as_str()))
            {
                return Err(format!("linkerBind confirm 不認得 {bad}。"));
            }
        }
    }
    Ok(("data-linker-bind".to_owned(), bindings.to_string()))
}

// ---------------------------------------------------------------- endpoints

fn reply(response: &LinkerResponse, extra: Map<String, Value>) -> Response {
    let mut body = response.to_json();
    body.extend(extra);
    (response.status(), Json(Value::Object(body))).into_response()
}

fn reply_with_status(status: StatusCode, response: &LinkerResponse) -> Response {
    (status, Json(Value::Object(response.to_json()))).into_response()
}

fn invalid(errors: Map<String, Value>) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "message": messages::VALIDATION, "errors": errors })),
    )
        .into_response()
}

/// The session's `locale` value, which the application's locale switch writes.
pub(crate) fn session_locale(request: &Request) -> Option<String> {
    request.session().ok()?.get::<String>("locale")
}

fn referer(request: &Request) -> Option<String> {
    request.header("referer").map(str::to_owned)
}

pub(crate) async fn current_user<U: Authenticatable>(request: &Request) -> laravel::Result<Option<String>> {
    Ok(request.user::<U>().await?.map(|user| user_id(&user)))
}

fn text<'a>(body: &'a Args, field: &str) -> Option<&'a str> {
    body.get(field).and_then(Value::as_str)
}

fn args_of(body: &Args, errors: &mut Map<String, Value>) -> Args {
    match body.get("args") {
        None | Some(Value::Null) => Args::new(),
        Some(Value::Object(args)) => args.clone(),
        Some(Value::Array(list)) if list.is_empty() => Args::new(),
        Some(_) => {
            errors.insert("args".into(), json!(["The args field must be an array."]));
            Args::new()
        }
    }
}

fn check_method(body: &Args, errors: &mut Map<String, Value>) -> String {
    let method = text(body, "method").unwrap_or_default().to_owned();
    if !valid_method(&method) {
        errors.insert("method".into(), json!(["The method field format is invalid."]));
    }
    method
}

/// `POST /{prefix}/linker` — a call on a stateful instance.
pub async fn stateful<U: Authenticatable>(
    Params(prefix): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    if prefix != endpoints::prefix() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let Some(user) = current_user::<U>(&request).await? else {
        return Ok(reply_with_status(
            StatusCode::UNAUTHORIZED,
            &LinkerResponse::policy(messages::UNAUTHENTICATED),
        ));
    };
    let body = request.parse::<Args>()?;

    let mut errors = Map::new();
    let alias = text(&body, "component").unwrap_or_default().to_owned();
    if !valid_alias(&alias) {
        errors.insert("component".into(), json!(["The component field format is invalid."]));
    }
    let instance = text(&body, "instance").unwrap_or_default().to_owned();
    if instance.is_empty() || instance.len() > 64 {
        errors.insert("instance".into(), json!(["The instance field is required."]));
    }
    let rev = body.get("rev").and_then(Value::as_u64);
    if rev.is_none() {
        errors.insert("rev".into(), json!(["The rev field must be an integer of at least 0."]));
    }
    let method = check_method(&body, &mut errors);
    let args = args_of(&body, &mut errors);
    if !errors.is_empty() {
        return Ok(invalid(errors));
    }
    let rev = rev.unwrap_or_default();

    let Some((static_alias, entry)) = entry(&alias).filter(|(_, entry)| entry.mode == LinkerMode::Stateful) else {
        return Ok(reply_with_status(
            StatusCode::NOT_FOUND,
            &LinkerResponse::fail(FailureKind::Policy),
        ));
    };

    let context = LinkerContext {
        user: user.clone(),
        alias: static_alias,
        instance: Some(instance.clone()),
        referer: referer(&request),
        locale: session_locale(&request),
    };

    let lock = cache::lock(&format!("linker:dispatch:{user}:{instance}"), 60.seconds())?;
    let outcome = lock
        .block(3.seconds())
        .get(async || run_stateful(entry, context, &user, &instance, &alias, rev, method, args).await)
        .await;

    match outcome {
        Ok(response) => Ok(response),
        Err(error) if error.is::<LockTimeout>() => Ok(reply(&LinkerResponse::fail(FailureKind::Service), Map::new())),
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_stateful(
    entry: Entry,
    context: LinkerContext,
    user: &str,
    instance: &str,
    alias: &str,
    rev: u64,
    method: String,
    args: Args,
) -> laravel::Result<Response> {
    let position = |rev: u64| {
        let mut extra = Map::new();
        extra.insert("instance".into(), instance.into());
        extra.insert("rev".into(), rev.into());
        extra
    };

    let Some(mut record) = store::find(user, instance)
        .await?
        .filter(|record| record.alias == alias)
    else {
        return Ok(reply(&LinkerResponse::fail(FailureKind::Expired), position(rev)));
    };
    if record.rev != rev {
        return Ok(reply(
            &LinkerResponse::fail(FailureKind::Conflict),
            position(record.rev),
        ));
    }

    let Dispatched { response, state } = (entry.dispatch)(Some(record.state.clone()), context, method, args).await;

    if response.is_ok() {
        record.rev += 1;
        record.state = state;
        let next = record.rev;
        if !store::update(user, instance, record).await? {
            return Ok(reply(&LinkerResponse::fail(FailureKind::Expired), position(rev)));
        }
        return Ok(reply(&response, position(next)));
    }

    if response.kind() == Some(FailureKind::Validation) {
        store::renew(user, instance, record.clone()).await?;
    }
    Ok(reply(&response, position(record.rev)))
}

#[laravel::query]
pub struct StatelessQuery {
    user: Option<String>,
    absolute_expires_at: Option<i64>,
}

/// `POST /{prefix}/linker/stateless/{alias}/call` — a call on a stateless component, through
/// the signed URL [`mount`] made.
pub async fn stateless<U: Authenticatable>(
    Params((prefix, alias)): Params<(String, String)>,
    Query(query): Query<StatelessQuery>,
    request: Request,
) -> laravel::Result<Response> {
    if prefix != endpoints::prefix() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    match request.validate_signature(&[]) {
        Ok(()) => {}
        Err(laravel::url::InvalidSignature::Expired) => {
            return Ok(reply(&LinkerResponse::fail(FailureKind::Expired), Map::new()));
        }
        Err(_) => {
            return Ok(reply_with_status(
                StatusCode::FORBIDDEN,
                &LinkerResponse::fail(FailureKind::Policy),
            ));
        }
    }
    let Some(user) = current_user::<U>(&request).await? else {
        return Ok(reply_with_status(
            StatusCode::UNAUTHORIZED,
            &LinkerResponse::policy(messages::UNAUTHENTICATED),
        ));
    };
    if query.user.as_deref() != Some(user.as_str()) {
        return Ok(reply_with_status(
            StatusCode::FORBIDDEN,
            &LinkerResponse::fail(FailureKind::Policy),
        ));
    }
    let absolute = query.absolute_expires_at.unwrap_or_default();
    if absolute <= store::now() {
        return Ok(reply(&LinkerResponse::fail(FailureKind::Expired), Map::new()));
    }
    let Some((alias, entry)) = entry(&alias).filter(|(_, entry)| entry.mode == LinkerMode::Stateless) else {
        return Ok(reply_with_status(
            StatusCode::NOT_FOUND,
            &LinkerResponse::fail(FailureKind::Policy),
        ));
    };

    let body = request.parse::<Args>()?;
    let mut errors = Map::new();
    let method = check_method(&body, &mut errors);
    let args = args_of(&body, &mut errors);
    if !errors.is_empty() {
        return Ok(invalid(errors));
    }

    let context = LinkerContext {
        user: user.clone(),
        alias,
        instance: None,
        referer: referer(&request),
        locale: session_locale(&request),
    };
    let Dispatched { response, .. } = (entry.dispatch)(None, context, method, args).await;

    let mut extra = Map::new();
    if response.is_ok() || response.kind() == Some(FailureKind::Validation) {
        extra.insert("url".into(), stateless_url::<U>(alias, &user, absolute)?.into());
    }
    Ok(reply(&response, extra))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn referer_patterns_are_path_wildcards() {
        assert!(referer_allowed(&[], Some("https://x.test/anything")));
        assert!(referer_allowed(&["/orders/*"], None));
        assert!(referer_allowed(&["/orders/*"], Some("https://x.test/orders/3?tab=1")));
        assert!(!referer_allowed(&["/orders/*"], Some("https://x.test/users/3")));
        assert!(referer_allowed(&["/orders"], Some("http://x.test/orders")));
    }

    #[test]
    fn names_follow_the_php_rules() {
        assert!(valid_alias("customerList"));
        assert!(!valid_alias("Customer"));
        assert!(!valid_alias("customer-list"));
        assert!(valid_method("increment"));
        assert!(!valid_method("1x"));
    }

    #[test]
    fn bind_rejects_unknown_keys() {
        assert!(bind(&json!([{"on": "input", "call": "preview", "debounce": 300}])).is_ok());
        assert!(bind(&json!([{"onn": "input"}])).is_err());
        assert!(bind(&json!([{"confirm": {"msg": "x"}}])).is_err());
    }
}
