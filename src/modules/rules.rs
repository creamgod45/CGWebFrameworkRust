//! Laravel's validation rules for Linker arguments (PHP `#[Validate([...])]`), with the messages
//! from the PHP app's `lang/<locale>/validation.php`.

use serde_json::{Map, Value};

use crate::lang;

/// Collects the first error per field, like Laravel's validator.
pub struct Rules<'a> {
    args: &'a Map<String, Value>,
    locale: String,
    errors: Vec<(String, String)>,
}

impl<'a> Rules<'a> {
    #[must_use]
    pub fn new(args: &'a Map<String, Value>, locale: &str) -> Self {
        Self {
            args,
            locale: locale.to_owned(),
            errors: Vec::new(),
        }
    }

    #[must_use]
    pub fn passes(&self) -> bool {
        self.errors.is_empty()
    }

    /// The errors as `(field, message)`.
    #[must_use]
    pub fn errors(&self) -> Vec<(&str, &str)> {
        self.errors.iter().map(|(f, m)| (f.as_str(), m.as_str())).collect()
    }

    /// The `validation` failure response.
    #[must_use]
    pub fn failed(&self) -> cg_component::runtime::linker::LinkerResponse {
        cg_component::runtime::linker::LinkerResponse::validation(self.errors())
    }

    /// `validation.attributes.<field>`, else the field with `_` as spaces.
    fn attribute(&self, field: &str) -> String {
        let key = format!("validation.attributes.{field}");
        let translated = lang::trans(&self.locale, &key, &[]);
        if translated == key {
            field.replace('_', " ")
        } else {
            translated
        }
    }

    /// Adds an error message (`validation.<rule>`) unless the field already has one.
    pub fn fail(&mut self, field: &str, rule: &str, extra: &[(&str, String)]) {
        if self.errors.iter().any(|(f, _)| f == field) {
            return;
        }
        let mut replace = vec![("attribute", self.attribute(field))];
        replace.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
        let message = lang::trans(&self.locale, &format!("validation.{rule}"), &replace);
        self.errors.push((field.to_owned(), message));
    }

    /// Adds a message as written.
    pub fn fail_with(&mut self, field: &str, message: impl Into<String>) {
        if !self.errors.iter().any(|(f, _)| f == field) {
            self.errors.push((field.to_owned(), message.into()));
        }
    }

    /// The value unless missing, null or an empty string (Laravel's "present and filled").
    #[must_use]
    pub fn value(&self, field: &str) -> Option<&'a Value> {
        self.args
            .get(field)
            .filter(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
    }

    /// `required|string|max:…` (`required` false = `nullable`). Trims like Laravel's middleware.
    pub fn string(&mut self, field: &str, required: bool, max: usize) -> Option<String> {
        let Some(value) = self.value(field) else {
            if required {
                self.fail(field, "required", &[]);
            }
            return None;
        };
        let Value::String(text) = value else {
            self.fail(field, "string", &[]);
            return None;
        };
        let text = text.trim().to_owned();
        if text.chars().count() > max {
            self.fail(field, "max.string", &[("max", max.to_string())]);
            return None;
        }
        Some(text)
    }

    /// `required|string|email|max:…`.
    pub fn email(&mut self, field: &str, required: bool, max: usize) -> Option<String> {
        let text = self.string(field, required, max)?;
        let valid = text.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.starts_with('.') && !text.contains(char::is_whitespace)
        });
        if !valid {
            self.fail(field, "email", &[]);
            return None;
        }
        Some(text)
    }

    /// `required|integer` (`required` false = `nullable`).
    pub fn integer(&mut self, field: &str, required: bool) -> Option<i64> {
        let Some(value) = self.value(field) else {
            if required {
                self.fail(field, "required", &[]);
            }
            return None;
        };
        let parsed = match value {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        };
        if parsed.is_none() {
            self.fail(field, "integer", &[]);
        }
        parsed
    }

    /// `integer|min:…|max:…`.
    pub fn integer_between(&mut self, field: &str, required: bool, min: i64, max: i64) -> Option<i64> {
        let value = self.integer(field, required)?;
        if value < min {
            self.fail(field, "min.numeric", &[("min", min.to_string())]);
            return None;
        }
        if value > max {
            self.fail(field, "max.numeric", &[("max", max.to_string())]);
            return None;
        }
        Some(value)
    }

    /// `nullable|boolean`: Laravel accepts `true/false/1/0/"1"/"0"`.
    pub fn boolean(&mut self, field: &str) -> bool {
        let Some(value) = self.value(field) else { return false };
        match value {
            Value::Bool(b) => *b,
            Value::Number(n) if n.as_i64() == Some(1) => true,
            Value::Number(n) if n.as_i64() == Some(0) => false,
            Value::String(s) if s == "1" || s == "true" || s == "on" => true,
            Value::String(s) if s == "0" || s == "false" || s == "off" => false,
            _ => {
                self.fail(field, "boolean", &[]);
                false
            }
        }
    }

    /// `in:…`.
    pub fn one_of(&mut self, field: &str, required: bool, allowed: &[&str]) -> Option<String> {
        let value = self.string(field, required, usize::MAX)?;
        if allowed.contains(&value.as_str()) {
            Some(value)
        } else {
            self.fail(field, "in", &[]);
            None
        }
    }

    /// A list of integers (`array` of `integer`).
    pub fn integers(&mut self, field: &str) -> Vec<i64> {
        match self.value(field) {
            None => Vec::new(),
            Some(Value::Array(items)) => {
                let parsed: Option<Vec<i64>> = items
                    .iter()
                    .map(|item| match item {
                        Value::Number(n) => n.as_i64(),
                        Value::String(s) => s.trim().parse().ok(),
                        _ => None,
                    })
                    .collect();
                parsed.unwrap_or_else(|| {
                    self.fail(field, "integer", &[]);
                    Vec::new()
                })
            }
            Some(_) => {
                self.fail(field, "array", &[]);
                Vec::new()
            }
        }
    }
}
