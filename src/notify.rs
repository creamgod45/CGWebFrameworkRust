//! Toasts and callouts (PHP `App\Support\Notify`, `NotifyBuilder`, `ActionBuilder`): the payload
//! `notify.js` plays, and the session queue flashed by `toast()` / `callout()` and replayed on the
//! next page.

use laravel::session::Session;
use serde_json::{Value, json};

use crate::lang;

pub const SESSION_KEY: &str = "cg_notify_queue";

/// 預設 6 秒收掉；callout 預設不自動關。
pub const DEFAULT_TIMEOUT: u32 = 6000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyType {
    Success,
    Info,
    Warning,
    Danger,
}

impl NotifyType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// A button on a callout (PHP `ActionBuilder`).
#[derive(Clone, Debug)]
pub struct NotifyAction {
    key: String,
    label: Option<String>,
    style: Option<String>,
    destructive: Option<bool>,
    url: Option<String>,
    method: String,
    event: Option<String>,
    params: Value,
}

impl NotifyAction {
    #[must_use]
    pub fn new(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            label: None,
            style: None,
            destructive: None,
            url: None,
            method: "POST".to_owned(),
            event: None,
            params: json!([]),
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn style(mut self, style: &str) -> Self {
        self.style = Some(style.to_owned());
        self
    }

    /// Only site paths and http(s) URLs; anything else is ignored.
    #[must_use]
    pub fn url(mut self, url: &str, method: &str) -> Self {
        let url = url.trim();
        let safe = if url.starts_with("//") || url.is_empty() {
            false
        } else if let Some((scheme, _)) = url.split_once(':').filter(|(s, _)| !s.contains('/')) {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        } else {
            url.starts_with('/')
        };
        if safe {
            self.url = Some(url.to_owned());
            self.method = method.to_uppercase();
        }
        self
    }

    #[must_use]
    pub fn event(mut self, event: &str) -> Self {
        self.event = Some(event.to_owned());
        self
    }

    #[must_use]
    pub fn params(mut self, params: Value) -> Self {
        self.params = params;
        self
    }

    #[must_use]
    pub const fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = Some(destructive);
        self
    }

    /// The payload `notify.js` reads for this action.
    #[must_use]
    pub fn to_json_public(&self, locale: &str) -> Value {
        self.to_json(locale)
    }

    fn to_json(&self, locale: &str) -> Value {
        let semantic = match self.key.as_str() {
            known @ ("confirm" | "cancel" | "rollback" | "abort" | "dismiss") => known,
            _ => "custom",
        };
        json!({
            "key": self.key,
            "label": self.label.clone().unwrap_or_else(|| lang::trans(locale, &format!("view.notify.actions.{semantic}"), &[])),
            "style": self.style.clone().unwrap_or_else(|| match semantic {
                "confirm" => "primary",
                "abort" | "rollback" => "danger",
                _ => "ghost",
            }.to_owned()),
            "destructive": self.destructive.unwrap_or(matches!(semantic, "abort" | "rollback")),
            "url": self.url,
            "method": self.method,
            "event": self.event,
            "params": self.params,
        })
    }
}

/// A toast or callout (PHP `NotifyBuilder`).
#[derive(Clone, Debug)]
pub struct Notify {
    kind: &'static str,
    id: String,
    kind_type: NotifyType,
    title: Option<String>,
    message: String,
    timeout: Option<u32>,
    delay: u32,
    dismissible: bool,
    target: Option<String>,
    actions: Vec<NotifyAction>,
}

impl Notify {
    fn make(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            id: format!("ntf-{}", laravel::str::random(8)),
            kind_type: NotifyType::Info,
            title: None,
            message: message.into(),
            timeout: None,
            delay: 0,
            dismissible: true,
            target: None,
            actions: Vec::new(),
        }
    }

    #[must_use]
    pub fn toast(message: impl Into<String>) -> Self {
        Self::make("toast", message)
    }

    #[must_use]
    pub fn callout(message: impl Into<String>) -> Self {
        Self::make("callout", message)
    }

    #[must_use]
    pub const fn kind(mut self, kind: NotifyType) -> Self {
        self.kind_type = kind;
        self
    }

    #[must_use]
    pub const fn success(self) -> Self {
        self.kind(NotifyType::Success)
    }

    #[must_use]
    pub const fn warning(self) -> Self {
        self.kind(NotifyType::Warning)
    }

    #[must_use]
    pub const fn danger(self) -> Self {
        self.kind(NotifyType::Danger)
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub const fn timeout(mut self, milliseconds: u32) -> Self {
        self.timeout = Some(milliseconds);
        self
    }

    #[must_use]
    pub const fn delay(mut self, milliseconds: u32) -> Self {
        self.delay = milliseconds;
        self
    }

    /// Doesn't close by itself; `closeable` keeps the close button.
    #[must_use]
    pub const fn stay(mut self, closeable: bool) -> Self {
        self.timeout = Some(0);
        self.dismissible = closeable;
        self
    }

    #[must_use]
    pub fn target(mut self, selector: &str) -> Self {
        self.target = Some(selector.to_owned());
        self
    }

    #[must_use]
    pub fn action(mut self, action: NotifyAction) -> Self {
        self.actions.push(action);
        self
    }

    /// The payload `notify.js` reads.
    #[must_use]
    pub fn to_json(&self, locale: &str) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "type": self.kind_type.as_str(),
            "title": self.title,
            "message": self.message,
            "timeout": self.timeout.unwrap_or(if self.kind == "callout" { 0 } else { DEFAULT_TIMEOUT }),
            "delay": self.delay,
            "dismissible": self.dismissible,
            "target": self.target,
            "actions": self.actions.iter().map(|action| action.to_json(locale)).collect::<Vec<_>>(),
        })
    }

    /// Queues it for the next page load (PHP `toast()` / `callout()`).
    pub fn flash(&self, session: &Session) {
        let mut queue: Vec<Value> = session.get(SESSION_KEY).unwrap_or_default();
        queue.push(self.to_json(&lang::locale(session)));
        session.flash(SESSION_KEY, queue);
    }
}

/// Takes the queued notifications (PHP `Notify::pull`).
#[must_use]
pub fn pull(session: &Session) -> Vec<Value> {
    session.pull::<Vec<Value>>(SESSION_KEY).unwrap_or_default()
}
