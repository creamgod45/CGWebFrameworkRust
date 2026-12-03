//! Translations from the PHP app's `lang/` (exported to `resources/lang/<locale>.json` by
//! `scripts/sync-php-assets.py`), looked up like Laravel's translator: the locale's JSON strings,
//! then `group.item` in the locale and the fallback locale, else the key itself.

use std::collections::HashMap;
use std::sync::OnceLock;

use laravel::session::Session;
use serde_json::{Map, Value};

/// The session key the locale switch writes (PHP `LocaleController`).
pub const SESSION_KEY: &str = "locale";

const FALLBACK: &str = "en";

fn catalogs() -> &'static HashMap<&'static str, Value> {
    static CATALOGS: OnceLock<HashMap<&'static str, Value>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        [
            ("en", include_str!("../resources/lang/en.json")),
            ("zh-HK", include_str!("../resources/lang/zh-HK.json")),
            ("zh_TW", include_str!("../resources/lang/zh_TW.json")),
        ]
        .into_iter()
        .map(|(locale, json)| {
            (
                locale,
                serde_json::from_str(json).expect("resources/lang 不是合法 JSON"),
            )
        })
        .collect()
    })
}

/// The locales the switch accepts (PHP: the `lang/` directories).
#[must_use]
pub fn locales() -> Vec<&'static str> {
    let mut locales: Vec<&'static str> = catalogs().keys().copied().collect();
    locales.sort_unstable();
    locales
}

/// `APP_LOCALE`, default `en`.
#[must_use]
pub fn default_locale() -> String {
    let locale = laravel::config().section::<crate::config::AppSettings>().locale.clone();
    if catalogs().contains_key(locale.as_str()) {
        locale
    } else {
        FALLBACK.to_owned()
    }
}

/// The request's locale: the session's choice, else the default (PHP `SetLocale`).
#[must_use]
pub fn locale(session: &Session) -> String {
    session
        .get::<String>(SESSION_KEY)
        .filter(|locale| catalogs().contains_key(locale.as_str()))
        .unwrap_or_else(default_locale)
}

fn line(locale: &str, group: &str, item: &str) -> Option<String> {
    let mut current = catalogs().get(locale)?.get(group)?;
    if !item.is_empty() {
        if let Some(direct) = current.get(item) {
            return direct.as_str().map(str::to_owned);
        }
        for segment in item.split('.') {
            current = current.get(segment)?;
        }
    }
    current.as_str().map(str::to_owned)
}

/// A render fragment's locale: the session's, else the default.
#[must_use]
pub fn default_locale_for(input: &cg_component::runtime::render::RenderInput) -> String {
    valid(input.locale.as_deref())
}

/// A Linker call's locale: the session's, else the default.
#[must_use]
pub fn linker_locale(context: &cg_component::runtime::linker::LinkerContext) -> String {
    valid(context.locale.as_deref())
}

fn valid(locale: Option<&str>) -> String {
    locale
        .filter(|l| catalogs().contains_key(l))
        .map_or_else(default_locale, str::to_owned)
}

/// Laravel `__($key, $replace)` in `locale`.
#[must_use]
pub fn trans(locale: &str, key: &str, replace: &[(&str, String)]) -> String {
    let json = |locale: &str| catalogs().get(locale)?.get("*")?.get(key)?.as_str().map(str::to_owned);
    let grouped = |locale: &str| {
        let (group, item) = key.split_once('.')?;
        line(locale, group, item)
    };
    let found = json(locale)
        .or_else(|| json(FALLBACK))
        .or_else(|| grouped(locale))
        .or_else(|| grouped(FALLBACK));
    match found {
        Some(line) => replace_placeholders(&line, replace),
        None => key.to_owned(),
    }
}

/// `:name` → value, `:Name` → capitalised, `:NAME` → upper case; longer names first.
fn replace_placeholders(line: &str, replace: &[(&str, String)]) -> String {
    let mut pairs: Vec<&(&str, String)> = replace.iter().collect();
    pairs.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let mut out = line.to_owned();
    for (name, value) in pairs {
        let mut capital = name.chars();
        let capitalised: String = capital
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + capital.as_str())
            .unwrap_or_default();
        let mut value_chars = value.chars();
        let value_capitalised: String = value_chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + value_chars.as_str())
            .unwrap_or_default();
        out = out
            .replace(&format!(":{}", name.to_uppercase()), &value.to_uppercase())
            .replace(&format!(":{capitalised}"), &value_capitalised)
            .replace(&format!(":{name}"), value);
    }
    out
}

/// The groups the browser's `window.__()` reads (PHP `TranslationExporter::export`).
#[must_use]
pub fn export(locale: &str, groups: &[&str]) -> Value {
    let Some(Value::Object(catalog)) = catalogs().get(locale).or_else(|| catalogs().get(FALLBACK)) else {
        return Value::Object(Map::new());
    };
    Value::Object(
        catalog
            .iter()
            .filter(|(group, _)| *group != "*" && (groups.contains(&"*") || groups.contains(&group.as_str())))
            .map(|(group, lines)| (group.clone(), lines.clone()))
            .collect(),
    )
}

/// Template functions: `__("customer.created", name=…)`, `trans_export(["view"])`, `locales()`.
pub fn register(views: &mut laravel::view::ViewConfig) {
    use laravel::view::minijinja::value::Kwargs;
    use laravel::view::minijinja::{State, Value as JinjaValue};

    fn current(state: &State) -> String {
        state
            .lookup("locale")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(default_locale)
    }

    views.minijinja(|environment| {
        environment.add_function(
            "__",
            |state: &State, key: &str, kwargs: Kwargs| -> Result<String, laravel::view::minijinja::Error> {
                let mut replace = Vec::new();
                for name in kwargs.args() {
                    let value: JinjaValue = kwargs.get(name)?;
                    replace.push((name, value.to_string()));
                }
                kwargs.assert_all_used()?;
                Ok(trans(&current(state), key, &replace))
            },
        );
        environment.add_function("trans_export", |state: &State, groups: Vec<String>| {
            let groups: Vec<&str> = groups.iter().map(String::as_str).collect();
            JinjaValue::from_serialize(export(&current(state), &groups))
        });
        environment.add_function("locales", || JinjaValue::from_serialize(locales()));
    });
}

/// The `nl2br` filter: PHP `nl2br(e($text))`. Escapes first, so the `<br />` tags it adds are the
/// only markup in the output.
pub fn register_filters(views: &mut laravel::view::ViewConfig) {
    use laravel::view::minijinja::Value;

    views.minijinja(|environment| {
        environment.add_filter("nl2br", |text: Option<String>| {
            let escaped = cg_component::escape(text.as_deref().unwrap_or_default());
            let mut html = String::with_capacity(escaped.len());
            let mut chars = escaped.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\r' if chars.peek() == Some(&'\n') => {
                        chars.next();
                        html.push_str("<br />\r\n");
                    }
                    '\r' | '\n' => {
                        html.push_str("<br />");
                        html.push(c);
                    }
                    _ => html.push(c),
                }
            }
            Value::from_safe_string(html)
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_like_laravel() {
        assert_eq!(trans("zh_TW", "auth.failed", &[]), "這些憑證與我們的記錄不符。");
        assert_eq!(
            trans("zh_TW", "auth.welcome", &[("name", "小明".to_owned())]),
            "歡迎回來，小明"
        );
        assert_eq!(trans("zh_TW", "nope.missing", &[]), "nope.missing");
        assert!(locales().contains(&"zh-HK"));
    }
}
