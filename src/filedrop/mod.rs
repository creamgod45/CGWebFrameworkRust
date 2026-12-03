//! FileDrop, the chunked upload control (PHP `FileDropBuilder`, `components/forms/file-drop`,
//! `HandlesFileDropUploads`, `FileDropToken`). Templates render it with `file_drop(name, …)`,
//! the keyword arguments named like the PHP builder's methods.

pub mod endpoints;
mod token;

use std::fmt::Write;

use cg_component::escape;
use laravel::view::Html;
use serde_json::{Map, Value, json};

use crate::lang;

/// `'20MB'` / `'512KB'` / `1048576` → bytes (PHP `FileDropBuilder::bytes`).
#[must_use]
pub fn bytes(size: &str) -> u64 {
    let size = size.trim();
    let split = size
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(size.len());
    let (number, unit) = size.split_at(split);
    let factor: f64 = match unit.trim().to_uppercase().as_str() {
        "" | "B" => 1.0,
        "K" | "KB" => 1024.0,
        "M" | "MB" => 1_048_576.0,
        "G" | "GB" => 1_073_741_824.0,
        "T" | "TB" => 1_099_511_627_776.0,
        _ => return 0,
    };
    (number.parse::<f64>().unwrap_or(0.0) * factor).round() as u64
}

/// The FileDrop settings (PHP `FileDropBuilder::toArray`).
#[derive(Clone, Debug)]
pub struct FileDrop {
    settings: Map<String, Value>,
    rename_explicit: bool,
}

impl FileDrop {
    #[must_use]
    pub fn new(name: &str) -> Self {
        let settings = json!({
            "id": format!("fd-{}", laravel::str::random(8)),
            "name": name,
            "layout": "filepond",
            "behavior": "auto",
            "multiple": false,
            "maxFiles": 1,
            "maxSize": 10_485_760,
            "chunkSize": 1_048_576,
            "concurrency": 1,
            "accept": [],
            "preview": { "image": true, "video": true, "audio": true },
            "thumbnail": { "width": 160, "height": 160, "fit": "cover" },
            "animate": true,
            "dropzone": true,
            "rename": true,
            "probe": true,
            "guard": "strict",
            "retry": { "times": 3, "backoff": 600 },
            "existing": [],
            "removedField": null,
            "template": null,
            "hooks": [],
            "extra": [],
        });
        Self {
            settings: settings.as_object().cloned().unwrap_or_default(),
            rename_explicit: false,
        }
    }

    fn set(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.settings.insert(key.to_owned(), value.into());
        self
    }

    #[must_use]
    pub fn multiple(self, max: u64) -> Self {
        self.set("multiple", true).set("maxFiles", max.max(1))
    }

    #[must_use]
    pub fn single(self) -> Self {
        self.set("multiple", false).set("maxFiles", 1)
    }

    /// `filepond`, `grid`, `flex`, `table`, `card`, `tag` or `custom`.
    #[must_use]
    pub fn layout(self, layout: &str) -> Self {
        let layout = if ["filepond", "grid", "flex", "table", "card", "tag", "custom"].contains(&layout) {
            layout
        } else {
            "filepond"
        };
        self.set("layout", layout)
    }

    #[must_use]
    pub fn auto(self) -> Self {
        self.set("behavior", "auto")
    }

    #[must_use]
    pub fn manual(self) -> Self {
        self.set("behavior", "manual")
    }

    #[must_use]
    pub fn accept(mut self, patterns: &[&str]) -> Self {
        let mut accept: Vec<Value> = self
            .settings
            .get("accept")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for pattern in patterns {
            if !accept.iter().any(|a| a == *pattern) {
                accept.push(Value::from(*pattern));
            }
        }
        self.settings.insert("accept".into(), Value::Array(accept));
        self
    }

    #[must_use]
    pub fn max_size(self, size: &str) -> Self {
        self.set("maxSize", bytes(size))
    }

    /// 太小會讓請求數爆炸：至少 64KB。
    #[must_use]
    pub fn chunk(self, size: &str) -> Self {
        self.set("chunkSize", bytes(size).max(65_536))
    }

    #[must_use]
    pub fn concurrency(self, count: u64) -> Self {
        self.set("concurrency", count.clamp(1, 6))
    }

    #[must_use]
    pub fn preview(self, image: bool, video: bool, audio: bool) -> Self {
        self.set("preview", json!({ "image": image, "video": video, "audio": audio }))
    }

    #[must_use]
    pub fn thumbnail(self, width: u64, height: u64, fit: &str) -> Self {
        let fit = if fit == "contain" { "contain" } else { "cover" };
        self.set(
            "thumbnail",
            json!({ "width": width.max(16), "height": height.max(16), "fit": fit }),
        )
    }

    #[must_use]
    pub fn animate(self, animate: bool) -> Self {
        self.set("animate", animate)
    }

    /// `true`, `false` or `"auto"`.
    #[must_use]
    pub fn dropzone(self, mode: Value) -> Self {
        let mode = if mode.as_str() == Some("auto") {
            Value::from("auto")
        } else {
            Value::from(column_truthy(&mode))
        };
        self.set("dropzone", mode)
    }

    #[must_use]
    pub fn rename(mut self, enabled: bool) -> Self {
        self.rename_explicit = true;
        self.set("rename", enabled)
    }

    #[must_use]
    pub fn probe(self, probe: bool) -> Self {
        self.set("probe", probe)
    }

    /// `strict`, `pending`, or `false`.
    #[must_use]
    pub fn guard(self, mode: Value) -> Self {
        let mode = match mode.as_str() {
            Some("pending") => Value::from("pending"),
            _ if mode == Value::Bool(false) => Value::Bool(false),
            _ => Value::from("strict"),
        };
        self.set("guard", mode)
    }

    #[must_use]
    pub fn retry(self, times: u64, backoff: u64) -> Self {
        self.set("retry", json!({ "times": times, "backoff": backoff }))
    }

    /// Files already attached: `{id, name, size, mime, url}`.
    #[must_use]
    pub fn existing(mut self, files: Vec<Value>) -> Self {
        let mut existing: Vec<Value> = self
            .settings
            .get("existing")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        existing.extend(files);
        self.settings.insert("existing".into(), Value::Array(existing));
        self
    }

    #[must_use]
    pub fn removed_field(self, field: &str) -> Self {
        self.set("removedField", field)
    }

    /// A JavaScript hook expression (`allDone`, …). Developer-written only.
    #[must_use]
    pub fn on(mut self, event: &str, expression: &str) -> Self {
        let mut hooks = match self.settings.remove("hooks") {
            Some(Value::Object(hooks)) => hooks,
            _ => Map::new(),
        };
        hooks.insert(event.to_owned(), Value::from(expression));
        self.settings.insert("hooks".into(), Value::Object(hooks));
        self
    }

    /// The settings JSON, with endpoints and the `filedrop` translations.
    #[must_use]
    pub fn to_json(&self, locale: &str) -> Value {
        let mut settings = self.settings.clone();
        if settings.get("layout").and_then(Value::as_str) == Some("tag") && !self.rename_explicit {
            // tag 版型預設關掉改名，chip 塞不下輸入框
            settings.insert("rename".into(), Value::Bool(false));
        }
        settings.insert(
            "endpoints".into(),
            json!({
                "init": "/file-drop/init",
                "chunk": "/file-drop/chunk",
                "complete": "/file-drop/complete",
                "abort": "/file-drop/abort",
                "remove": "/file-drop/remove",
                "status": "/file-drop/status",
            }),
        );
        settings.insert(
            "lang".into(),
            lang::export(locale, &["filedrop"])
                .get("filedrop")
                .cloned()
                .unwrap_or(Value::Null),
        );
        Value::Object(settings)
    }

    /// The markup (PHP `components/forms/file-drop.blade.php`).
    pub fn render(&self, locale: &str) -> Html {
        let settings = self.to_json(locale);
        let t = |key: &str| escape(&lang::trans(locale, key, &[])).into_owned();
        let id = escape(settings["id"].as_str().unwrap_or_default()).into_owned();
        let layout = settings["layout"].as_str().unwrap_or("filepond");
        // JSON_HEX_TAG | JSON_HEX_AMP | JSON_HEX_APOS | JSON_HEX_QUOT
        let config = settings
            .to_string()
            .replace('<', "\\u003C")
            .replace('>', "\\u003E")
            .replace('&', "\\u0026")
            .replace('\'', "\\u0027");

        let mut html = format!(
            "<div class=\"cg-filedrop cg-filedrop--{layout}{}\" id=\"{id}\" data-filedrop><script type=\"application/json\" data-filedrop-config>{config}</script><div data-filedrop-inputs hidden></div>",
            if settings["animate"] == Value::Bool(false) {
                " cg-filedrop--static"
            } else {
                ""
            }
        );
        let accept: Vec<&str> = settings["accept"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let _ = write!(
            html,
            "<input type=\"file\" class=\"cg-filedrop-input\" data-filedrop-file{}{} hidden>",
            if settings["multiple"] == Value::Bool(true) {
                " multiple"
            } else {
                ""
            },
            if accept.is_empty() {
                String::new()
            } else {
                format!(" accept=\"{}\"", escape(&accept.join(",")))
            }
        );
        if settings["dropzone"] != Value::Bool(false) {
            let _ = write!(
                html,
                "<div class=\"cg-filedrop-zone\" data-filedrop-zone tabindex=\"0\" role=\"button\" aria-describedby=\"{id}-hint\"><svg class=\"cg-filedrop-icon\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.5\" aria-hidden=\"true\"><path stroke-linecap=\"round\" stroke-linejoin=\"round\" d=\"M12 16V4m0 0L8 8m4-4 4 4M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2\"/></svg><p class=\"cg-filedrop-hint\" id=\"{id}-hint\">{} <button type=\"button\" class=\"cg-filedrop-browse\" data-filedrop-browse>{}</button></p></div>",
                t("filedrop.drop"),
                t("filedrop.browse")
            );
        }
        if layout == "table" {
            let _ = write!(
                html,
                "<div class=\"cg-filedrop-head\" aria-hidden=\"true\"><span>{}</span><span>{}</span><span>{}</span><span>{}</span></div>",
                t("filedrop.columns.name"),
                t("filedrop.columns.size"),
                t("filedrop.columns.status"),
                t("filedrop.columns.actions")
            );
        }
        let _ = write!(
            html,
            "<p class=\"cg-filedrop-notice\" data-filedrop-notice role=\"status\" aria-live=\"polite\" hidden></p><div class=\"cg-filedrop-list\" data-filedrop-list role=\"list\"><p class=\"cg-filedrop-empty\" data-filedrop-empty>{}</p></div><div class=\"cg-filedrop-foot\"><span class=\"cg-filedrop-queue\" data-filedrop-queue aria-live=\"polite\"></span><button type=\"button\" class=\"form-input-button fit\" data-filedrop-browse data-filedrop-browse-fallback hidden>{}</button>",
            t("filedrop.empty"),
            t("filedrop.browse")
        );
        if settings["behavior"] == "manual" {
            let _ = write!(
                html,
                "<button type=\"button\" class=\"form-input-button fit\" data-filedrop-start hidden>{}</button>",
                t("filedrop.upload")
            );
        }
        html.push_str("</div>");
        if let Some(template) = settings["template"].as_str() {
            let _ = write!(html, "<template data-filedrop-template>{template}</template>");
        }
        html.push_str("</div>");
        Html::raw(html)
    }
}

fn column_truthy(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false)) && value.as_str() != Some("") && value.as_i64() != Some(0)
}

/// `file_drop("avatar_file", single=true, accept=["image/png"], max_size="10MB", …)` in templates:
/// the keyword arguments are the builder's methods (`behavior="manual"` for `manual()`,
/// `multiple=5`, `thumbnail=[160, 160, "cover"]`, `preview=[true, false, false]`,
/// `existing=[…]`, `on={"allDone": "…"}`).
pub fn register(views: &mut laravel::view::ViewConfig) {
    use laravel::view::minijinja::value::Kwargs;
    use laravel::view::minijinja::{Error, State, Value as JinjaValue};

    views.minijinja(|environment| {
        environment.add_function(
            "file_drop",
            |state: &State, name: &str, kwargs: Kwargs| -> Result<JinjaValue, Error> {
                let locale = state
                    .lookup("locale")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_else(lang::default_locale);
                let mut drop = FileDrop::new(name);
                for key in kwargs.args() {
                    let value: JinjaValue = kwargs.get(key)?;
                    let json: Value = serde_json::to_value(&value).unwrap_or(Value::Null);
                    let text = json.as_str().unwrap_or_default().to_owned();
                    let uint = json.as_u64().unwrap_or(0);
                    let list = json.as_array().cloned().unwrap_or_default();
                    drop = match key {
                        "id" => drop.set("id", text),
                        "single" => drop.single(),
                        "multiple" => drop.multiple(uint.max(1)),
                        "layout" => drop.layout(&text),
                        "behavior" if text == "manual" => drop.manual(),
                        "behavior" => drop.auto(),
                        "accept" => drop.accept(&list.iter().filter_map(Value::as_str).collect::<Vec<_>>()),
                        "max_size" => drop.max_size(&text),
                        "chunk" => drop.chunk(&text),
                        "concurrency" => drop.concurrency(uint),
                        "preview" => drop.preview(
                            list.first().is_none_or(column_truthy),
                            list.get(1).is_none_or(column_truthy),
                            list.get(2).is_none_or(column_truthy),
                        ),
                        "thumbnail" => drop.thumbnail(
                            list.first().and_then(Value::as_u64).unwrap_or(160),
                            list.get(1).and_then(Value::as_u64).unwrap_or(160),
                            list.get(2).and_then(Value::as_str).unwrap_or("cover"),
                        ),
                        "animate" => drop.animate(column_truthy(&json)),
                        "dropzone" => drop.dropzone(json),
                        "rename" => drop.rename(column_truthy(&json)),
                        "probe" => drop.probe(column_truthy(&json)),
                        "guard" => drop.guard(json),
                        "existing" => drop.existing(list),
                        "removed_field" => drop.removed_field(&text),
                        "on" => json
                            .as_object()
                            .cloned()
                            .unwrap_or_default()
                            .iter()
                            .fold(drop, |drop, (event, expression)| {
                                drop.on(event, expression.as_str().unwrap_or_default())
                            }),
                        other => {
                            return Err(Error::new(
                                laravel::view::minijinja::ErrorKind::InvalidOperation,
                                format!("file_drop 不認得的設定：{other}"),
                            ));
                        }
                    };
                }
                Ok(JinjaValue::from_safe_string(drop.render(&locale).as_str().to_owned()))
            },
        );
    });
}
