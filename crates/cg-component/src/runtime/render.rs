//! Server-rendered fragments, ported from PHP `RenderBladeController`.
//!
//! The browser (`resources/js/renderBlade.js`) posts a multipart form to `POST /{prefix}/render`:
//! `name`, `method`, `target`, `url`, `params[key]`, `fingerprint` and `key`, a one-time render
//! token. The response is
//!
//! ```json
//! {"method": "components", "name": "…", "target": "#x", "key": "<next token>",
//!  "fingerprint": "…", "html": "…"}
//! ```
//!
//! or `"unchanged": true` without `html` when the fingerprint the browser sent still matches.
//!
//! PHP resolves `name` to a controller class from a whitelist. Rust has no class lookup, so
//! renderers are registered by name with [`register`]: the registry *is* the whitelist.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock, RwLock};

use laravel::auth::Authenticatable;
use laravel::http::{Request, Response, StatusCode};
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::Html;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::endpoints;

/// Session key of the token pool (PHP `{session}_render_before`).
pub const SESSION_KEY: &str = "cg_render_before";
/// How many unused tokens a session keeps (PHP `RenderBladeController::POOL`).
pub const POOL: usize = 16;
const TOKEN_LENGTH: usize = 64;
const MAX_PARAM: usize = 2048;

/// How the browser inserts the fragment (`data-render-method`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderMethod {
    /// Into a shadow root.
    Isolated,
    /// As a new toast.
    Toast,
    /// Replaces the target's content; takes part in fingerprinting.
    Components,
    /// Replaces the page body and pushes history.
    Page,
}

impl RenderMethod {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Isolated => "isolated",
            Self::Toast => "toast",
            Self::Components => "components",
            Self::Page => "page",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "isolated" => Self::Isolated,
            "toast" => Self::Toast,
            "components" => Self::Components,
            "page" => Self::Page,
            _ => return None,
        })
    }
}

/// What a renderer receives.
#[derive(Clone, Debug)]
pub struct RenderInput {
    pub method: RenderMethod,
    /// `data-param-*` values (null params are dropped).
    pub params: BTreeMap<String, String>,
    pub target: Option<String>,
    /// The page the browser was on when it asked.
    pub url: Option<String>,
    /// The logged-in user's id, as text (PHP `auth()->id()`); `None` for a guest.
    pub user: Option<String>,
    /// The session's `locale`, when one is set.
    pub locale: Option<String>,
}

impl RenderInput {
    #[must_use]
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }
}

type BoxFuture = Pin<Box<dyn Future<Output = laravel::Result<Html>> + Send>>;
type Renderer = Arc<dyn Fn(RenderInput) -> BoxFuture + Send + Sync>;

fn registry() -> &'static RwLock<HashMap<String, Renderer>> {
    static REGISTRY: OnceLock<RwLock<HashMap<String, Renderer>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Registers a renderer under `name`, the value of `data-render-name`.
///
/// ```ignore
/// cg_component::runtime::render::register("clock", |input| async move {
///     Ok(Html::raw(format!("<p>{}</p>", laravel::now())))
/// });
/// ```
pub fn register<F, Fut>(name: &str, renderer: F)
where
    F: Fn(RenderInput) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Html>> + Send + 'static,
{
    let renderer: Renderer = Arc::new(move |input| Box::pin(renderer(input)));
    registry()
        .write()
        .expect("render registry")
        .insert(name.to_owned(), renderer);
}

/// Whether a renderer is registered under `name`.
#[must_use]
pub fn has(name: &str) -> bool {
    registry().read().expect("render registry").contains_key(name)
}

fn renderer(name: &str) -> Option<Renderer> {
    registry().read().expect("render registry").get(name).cloned()
}

// ---------------------------------------------------------------- token pool

fn pool(session: &Session) -> Vec<String> {
    match session.get::<Value>(SESSION_KEY) {
        Some(Value::String(token)) if !token.is_empty() => vec![token],
        Some(Value::Array(tokens)) => tokens
            .into_iter()
            .filter_map(|token| token.as_str().filter(|t| !t.is_empty()).map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// Adds a fresh one-time token to the session's pool and returns it.
pub fn issue(session: &Session) -> String {
    let token = laravel::str::random(TOKEN_LENGTH);
    let mut tokens = pool(session);
    tokens.push(token.clone());
    let excess = tokens.len().saturating_sub(POOL);
    tokens.drain(..excess);
    session.put(SESSION_KEY, &tokens);
    token
}

/// Removes `token` from the pool; `false` when it isn't there (unknown or already used).
pub fn consume(session: &Session, token: &str) -> bool {
    let mut tokens = pool(session);
    let Some(index) = tokens
        .iter()
        .position(|candidate| bool::from(candidate.as_bytes().ct_eq(token.as_bytes())))
    else {
        return false;
    };
    tokens.remove(index);
    session.put(SESSION_KEY, &tokens);
    true
}

/// The fingerprint of a `components` fragment: whether it changed, not whether it was tampered
/// with (PHP uses xxh128; the browser only compares the strings).
#[must_use]
pub fn fingerprint(html: &str) -> String {
    hex::encode(&Sha256::digest(html.as_bytes())[..16])
}

// ---------------------------------------------------------------- handlers

/// `POST /{prefix}/render/token` — a fresh token for pages restored from history.
pub async fn token(Params(prefix): Params<String>, session: Session) -> Response {
    if prefix != endpoints::prefix() {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({ "key": issue(&session) }))
        .into_response()
        .with_headers([("cache-control", "no-store, private")])
}

/// `POST /{prefix}/render`.
pub async fn render<U: Authenticatable>(Params(prefix): Params<String>, request: Request) -> laravel::Result<Response> {
    if prefix != endpoints::prefix() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let session = request.session()?.clone();
    let input = request.parse::<Map<String, Value>>()?;

    let mut validated = match validate(&input) {
        Ok(validated) => validated,
        Err(errors) => return Ok(invalid(errors)),
    };
    validated.input.user = super::linker::current_user::<U>(&request).await?;
    validated.input.locale = super::linker::session_locale(&request);

    if !consume(&session, &validated.key) {
        return Ok(json_status(
            StatusCode::from_u16(419).unwrap(),
            "render token already consumed",
        ));
    }

    let Some(renderer) = renderer(&validated.name) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    let html = renderer(validated.input.clone()).await?.as_str().to_owned();

    let mut payload = Map::new();
    payload.insert("method".into(), validated.input.method.as_str().into());
    payload.insert("name".into(), validated.name.clone().into());
    payload.insert(
        "target".into(),
        validated.input.target.clone().map_or(Value::Null, Value::String),
    );
    // A new token for the browser: this call used one, unchanged or not.
    payload.insert("key".into(), issue(&session).into());

    if validated.input.method == RenderMethod::Components {
        let fingerprint = fingerprint(&html);
        let unchanged = validated
            .fingerprint
            .as_deref()
            .is_some_and(|sent| bool::from(sent.as_bytes().ct_eq(fingerprint.as_bytes())));
        payload.insert("fingerprint".into(), fingerprint.into());
        if unchanged {
            payload.insert("unchanged".into(), true.into());
            return Ok(Json(Value::Object(payload)).into_response());
        }
    }

    payload.insert("html".into(), html.into());
    Ok(Json(Value::Object(payload)).into_response())
}

struct Validated {
    name: String,
    key: String,
    fingerprint: Option<String>,
    input: RenderInput,
}

fn validate(input: &Map<String, Value>) -> Result<Validated, Map<String, Value>> {
    let mut errors = Map::new();
    let mut fail = |field: &str, message: &str| {
        errors.insert(field.to_owned(), json!([message]));
    };

    let text = |field: &str| input.get(field).and_then(Value::as_str).filter(|v| !v.is_empty());

    let method = match text("method") {
        Some(method) => RenderMethod::parse(method).unwrap_or_else(|| {
            fail("method", "The selected method is invalid.");
            RenderMethod::Components
        }),
        None => {
            fail("method", "The method field is required.");
            RenderMethod::Components
        }
    };

    let name = text("name").unwrap_or_default().to_owned();
    if name.is_empty() {
        fail("name", "The name field is required.");
    } else if !has(&name) {
        fail("name", "The selected name is invalid.");
    }

    let key = text("key").unwrap_or_default().to_owned();
    if key.is_empty() {
        fail("key", "The key field is required.");
    }

    let mut bounded = |field: &str, max: usize| {
        let value = text(field).map(str::to_owned);
        if value.as_ref().is_some_and(|v| v.chars().count() > max) {
            fail(
                field,
                &format!("The {field} field must not be greater than {max} characters."),
            );
        }
        value
    };
    let target = bounded("target", 128);
    let url = bounded("url", 2048);
    let fingerprint = bounded("fingerprint", 64);

    let mut params = BTreeMap::new();
    match input.get("params") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (name, value) in map {
                match value {
                    Value::Null => {}
                    Value::String(text) if text.chars().count() <= MAX_PARAM => {
                        params.insert(name.clone(), text.clone());
                    }
                    Value::String(_) => fail(
                        &format!("params.{name}"),
                        &format!("The params.{name} field must not be greater than {MAX_PARAM} characters."),
                    ),
                    _ => fail(
                        &format!("params.{name}"),
                        &format!("The params.{name} field must be a string."),
                    ),
                }
            }
        }
        Some(_) => fail("params", "The params field must be an array."),
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(Validated {
        name,
        key,
        fingerprint,
        input: RenderInput {
            method,
            params,
            target,
            url,
            user: None,
            locale: None,
        },
    })
}

fn invalid(errors: Map<String, Value>) -> Response {
    let message = errors
        .values()
        .next()
        .and_then(|messages| messages.get(0))
        .and_then(Value::as_str)
        .unwrap_or("The given data was invalid.")
        .to_owned();
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "message": message, "errors": errors })),
    )
        .into_response()
}

fn json_status(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "message": message }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn validation_follows_the_php_rules() {
        register("validation.demo", |_| async { Ok(Html::raw("")) });

        let ok = validate(&form(json!({
            "name": "validation.demo", "method": "components", "key": "k",
            "params": {"page": "2", "skip": null}
        })))
        .ok()
        .unwrap();
        assert_eq!(ok.input.param("page"), Some("2"));
        assert_eq!(ok.input.param("skip"), None);

        let errors = validate(&form(json!({
            "name": "nope", "method": "eval", "target": "x".repeat(129), "params": {"a": [1]}
        })))
        .err()
        .unwrap();
        for field in ["name", "method", "key", "target", "params.a"] {
            assert!(errors.contains_key(field), "{field}: {errors:?}");
        }
    }

    #[test]
    fn fingerprints_are_stable_and_short() {
        assert_eq!(fingerprint("<p>a</p>"), fingerprint("<p>a</p>"));
        assert_ne!(fingerprint("<p>a</p>"), fingerprint("<p>b</p>"));
        assert!(fingerprint("x").len() <= 64);
    }
}
