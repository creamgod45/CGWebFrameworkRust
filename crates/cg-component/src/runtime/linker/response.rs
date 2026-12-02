//! The Linker wire format, ported from PHP `LinkerResponse` and `LinkerAction`.
//!
//! ```json
//! {"ok": true, "data": {...}, "pipeline": [{"fn": "ui.toast", "args": {...}, "on": "then"}]}
//! {"ok": false, "kind": "validation", "message": "…", "errors": {...}, "data": {}, "pipeline": []}
//! ```
//!
//! The server sends data, never code: the browser runs only the actions `resources/js/linker/
//! actions.js` registers, and [`Action`] knows the same table, so a typo fails here instead of in
//! the browser.

use laravel::http::StatusCode;
use serde::Serialize;
use serde_json::{Map, Value, json};

/// Why a call failed (`kind`), with the HTTP status and default message PHP uses
/// (`lang/zh_TW/linker.php`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FailureKind {
    Validation,
    Policy,
    Expired,
    Conflict,
    Service,
    Fatal,
}

impl FailureKind {
    #[must_use]
    pub const fn default_message(self) -> &'static str {
        match self {
            Self::Validation => messages::VALIDATION,
            Self::Policy => messages::POLICY,
            Self::Expired => messages::EXPIRED,
            Self::Conflict => messages::CONFLICT,
            Self::Service => messages::BUSY,
            Self::Fatal => messages::FATAL,
        }
    }

    #[must_use]
    pub const fn status(self) -> StatusCode {
        match self {
            Self::Expired | Self::Conflict => StatusCode::CONFLICT,
            _ => StatusCode::OK,
        }
    }
}

/// The zh_TW messages from PHP `lang/zh_TW/linker.php`.
pub mod messages {
    pub const VALIDATION: &str = "有欄位需要修正。";
    pub const POLICY: &str = "沒有權限執行這個動作。";
    pub const EXPIRED: &str = "這個畫面閒置太久了，請重新整理後再試一次。";
    pub const CONFLICT: &str = "資料在別的地方被改過了，請重新整理。";
    pub const BUSY: &str = "操作忙碌中，請稍後再試。";
    pub const NOT_FOUND: &str = "找不到這筆資料。";
    pub const FATAL: &str = "系統發生錯誤，已記錄。";
    pub const UNKNOWN_METHOD: &str = "不支援的操作。";
    pub const REFERER: &str = "這個請求不是從允許的頁面發出的。";
    pub const UNAUTHENTICATED: &str = "請先登入。";
    pub const UNVERIFIED: &str = "請先完成 Email 驗證。";
}

/// When a pipeline step runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum On {
    Then,
    Catch,
    Always,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Step {
    #[serde(rename = "fn")]
    name: String,
    args: Map<String, Value>,
    on: On,
}

/// A browser action from the built-in table.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    name: String,
    args: Map<String, Value>,
}

/// `(name, [(arg, type)])`; a type ending in `?` is optional. Mirrors PHP `LinkerAction`.
pub const BUILTIN_ACTIONS: &[(&str, &[(&str, &str)])] = &[
    ("dom.scrollTo", &[("target", "string")]),
    (
        "dom.class",
        &[("target", "string"), ("class", "string"), ("on", "bool?")],
    ),
    ("form.focus", &[("target", "string")]),
    ("form.reset", &[("target", "string?")]),
    (
        "state.set",
        &[("scope", "string"), ("key", "string"), ("value", "mixed")],
    ),
    ("state.clear", &[("scope", "string")]),
    (
        "render.fragment",
        &[
            ("target", "string"),
            ("name", "string"),
            ("params", "array?"),
            ("fresh", "bool?"),
        ],
    ),
    (
        "render.page",
        &[("name", "string"), ("params", "array?"), ("url", "string?")],
    ),
    (
        "dom.repeat",
        &[("items", "array"), ("ref", "string?"), ("mode", "string?")],
    ),
    ("ui.toast", &[("level", "string"), ("message", "string")]),
    ("ui.test", &[("level", "string"), ("message", "string")]),
    (
        "ui.confirm",
        &[
            ("message", "string"),
            ("title", "string?"),
            ("label", "string?"),
            ("target", "string?"),
            ("level", "string?"),
            ("destructive", "bool?"),
        ],
    ),
];

impl Action {
    /// An action by name. Built-in names have their arguments checked against the table; other
    /// names must look like `scope.name` (an action the application registered in JavaScript).
    ///
    /// # Errors
    ///
    /// Returns a message for a malformed name, a missing or unknown argument, or a wrong type.
    pub fn new(name: &str, args: Value) -> Result<Self, String> {
        if !valid_name(name) {
            return Err(format!("Linker 動作名稱不合法：{name}"));
        }
        let Value::Object(args) = args else {
            return Err(format!("Linker 動作 {name} 的參數必須是物件。"));
        };

        if let Some((_, spec)) = BUILTIN_ACTIONS.iter().find(|(builtin, _)| *builtin == name) {
            for key in args.keys() {
                if !spec.iter().any(|(arg, _)| arg == key) {
                    return Err(format!("Linker 動作 {name} 不認得參數 {key}。"));
                }
            }
            for (arg, kind) in *spec {
                let optional = kind.ends_with('?');
                match args.get(*arg) {
                    None | Some(Value::Null) if optional => {}
                    None => return Err(format!("Linker 動作 {name} 缺少參數 {arg}。")),
                    Some(value) if !matches_type(value, kind.trim_end_matches('?')) => {
                        return Err(format!("Linker 動作 {name} 的參數 {arg} 必須是 {kind}。"));
                    }
                    Some(_) => {}
                }
            }
        }

        Ok(Self {
            name: name.to_owned(),
            args,
        })
    }

    fn builtin(name: &str, args: Value) -> Self {
        Self::new(name, args).expect("built-in action arguments match the table")
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn scroll_to(target: &str) -> Self {
        Self::builtin("dom.scrollTo", json!({ "target": target }))
    }

    pub fn class(target: &str, class: &str, on: Option<bool>) -> Self {
        let mut args = json!({ "target": target, "class": class });
        if let Some(on) = on {
            args["on"] = on.into();
        }
        Self::builtin("dom.class", args)
    }

    pub fn focus(target: &str) -> Self {
        Self::builtin("form.focus", json!({ "target": target }))
    }

    pub fn reset(target: Option<&str>) -> Self {
        Self::builtin(
            "form.reset",
            target.map_or_else(|| json!({}), |t| json!({ "target": t })),
        )
    }

    pub fn state_set(scope: &str, key: &str, value: impl Serialize) -> Self {
        let value = serde_json::to_value(value).unwrap_or(Value::Null);
        Self::builtin("state.set", json!({ "scope": scope, "key": key, "value": value }))
    }

    pub fn state_clear(scope: &str) -> Self {
        Self::builtin("state.clear", json!({ "scope": scope }))
    }

    /// Re-renders a registered fragment into `target` (see [`crate::runtime::render`]).
    pub fn render_fragment(target: &str, name: &str, params: Value) -> Self {
        Self::builtin(
            "render.fragment",
            json!({ "target": target, "name": name, "params": params }),
        )
    }

    pub fn render_page(name: &str, params: Value, url: Option<&str>) -> Self {
        let mut args = json!({ "name": name, "params": params });
        if let Some(url) = url {
            args["url"] = url.into();
        }
        Self::builtin("render.page", args)
    }

    pub fn toast(level: &str, message: &str) -> Self {
        Self::builtin("ui.toast", json!({ "level": level, "message": message }))
    }

    pub fn confirm(message: &str) -> Self {
        Self::builtin("ui.confirm", json!({ "message": message }))
    }
}

fn valid_name(name: &str) -> bool {
    // ^[a-z][a-z0-9]*\.[a-z][a-zA-Z0-9]*$
    let Some((scope, action)) = name.split_once('.') else {
        return false;
    };
    let lower_start = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    lower_start(scope)
        && scope.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && lower_start(action)
        && action.chars().all(|c| c.is_ascii_alphanumeric())
}

fn matches_type(value: &Value, kind: &str) -> bool {
    match kind {
        "string" => value.is_string(),
        "int" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "bool" => value.is_boolean(),
        "array" => value.is_array() || value.is_object(),
        _ => true,
    }
}

/// What a Linker method returns.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkerResponse {
    pub(crate) failure: Option<FailureKind>,
    message: Option<String>,
    errors: Map<String, Value>,
    data: Map<String, Value>,
    pipeline: Vec<Step>,
}

impl LinkerResponse {
    /// A successful call.
    #[must_use]
    pub fn ok() -> Self {
        Self {
            failure: None,
            message: None,
            errors: Map::new(),
            data: Map::new(),
            pipeline: Vec::new(),
        }
    }

    /// A failed call of `kind`, with its default message.
    #[must_use]
    pub fn fail(kind: FailureKind) -> Self {
        Self {
            failure: Some(kind),
            ..Self::ok()
        }
    }

    /// Field errors: `[("email", "Email 格式不正確。")]`.
    pub fn validation<'a>(errors: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut response = Self::fail(FailureKind::Validation);
        for (field, message) in errors {
            response.errors.insert(field.to_owned(), json!([message]));
        }
        response
    }

    #[must_use]
    pub fn policy(message: &str) -> Self {
        Self::fail(FailureKind::Policy).message(message)
    }

    #[must_use]
    pub fn not_found() -> Self {
        Self::fail(FailureKind::Service).message(messages::NOT_FOUND)
    }

    /// Replaces the kind's default message.
    #[must_use]
    pub fn message(mut self, message: &str) -> Self {
        self.message = Some(message.to_owned());
        self
    }

    /// Adds a key to `data`, which the browser writes into the client state store.
    #[must_use]
    pub fn data(mut self, key: &str, value: impl Serialize) -> Self {
        self.data
            .insert(key.to_owned(), serde_json::to_value(value).unwrap_or(Value::Null));
        self
    }

    /// Runs `action` when the call succeeded.
    #[must_use]
    pub fn then(self, action: Action) -> Self {
        self.step(action, On::Then)
    }

    /// Runs `action` when the call failed.
    #[must_use]
    pub fn catch(self, action: Action) -> Self {
        self.step(action, On::Catch)
    }

    /// Runs `action` either way.
    #[must_use]
    pub fn always(self, action: Action) -> Self {
        self.step(action, On::Always)
    }

    fn step(mut self, action: Action, on: On) -> Self {
        self.pipeline.push(Step {
            name: action.name,
            args: action.args,
            on,
        });
        self
    }

    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.failure.is_none()
    }

    #[must_use]
    pub const fn kind(&self) -> Option<FailureKind> {
        self.failure
    }

    /// The JSON body (without the transport's `instance`/`rev`/`url`).
    #[must_use]
    pub fn to_json(&self) -> Map<String, Value> {
        let mut body = Map::new();
        body.insert("ok".into(), self.is_ok().into());
        body.insert("data".into(), Value::Object(self.data.clone()));
        body.insert(
            "pipeline".into(),
            serde_json::to_value(&self.pipeline).unwrap_or_default(),
        );
        if let Some(kind) = self.failure {
            body.insert("kind".into(), serde_json::to_value(kind).unwrap_or_default());
            body.insert(
                "message".into(),
                self.message
                    .clone()
                    .unwrap_or_else(|| kind.default_message().to_owned())
                    .into(),
            );
            body.insert("errors".into(), Value::Object(self.errors.clone()));
        }
        body
    }

    /// The HTTP status: 409 for expired and conflict, 200 otherwise.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        self.failure.map_or(StatusCode::OK, FailureKind::status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_response_matches_the_wire_format() {
        let body = LinkerResponse::ok()
            .data("count", 3)
            .then(Action::toast("success", "好了"))
            .to_json();

        assert_eq!(
            Value::Object(body),
            json!({
                "ok": true,
                "data": {"count": 3},
                "pipeline": [{"fn": "ui.toast", "args": {"level": "success", "message": "好了"}, "on": "then"}]
            })
        );
    }

    #[test]
    fn failures_carry_kind_message_and_errors() {
        let body = LinkerResponse::validation([("name", "必填")]).to_json();

        assert_eq!(body["ok"], false);
        assert_eq!(body["kind"], "validation");
        assert_eq!(body["message"], messages::VALIDATION);
        assert_eq!(body["errors"], json!({"name": ["必填"]}));
        assert_eq!(
            LinkerResponse::fail(FailureKind::Conflict).status(),
            StatusCode::CONFLICT
        );
    }

    #[test]
    fn actions_are_checked_against_the_table() {
        assert!(Action::new("ui.toast", json!({"level": "info"})).is_err());
        assert!(Action::new("ui.toast", json!({"level": "info", "message": 1})).is_err());
        assert!(Action::new("ui.toast", json!({"level": "info", "message": "x", "x": 1})).is_err());
        assert!(Action::new("Bad.name", json!({})).is_err());
        assert!(Action::new("app.custom", json!({"anything": 1})).is_ok());
        assert!(Action::new("form.reset", json!({})).is_ok());
    }
}
