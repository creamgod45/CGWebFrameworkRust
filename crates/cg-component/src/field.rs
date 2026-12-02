use std::fmt::Write;

use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::html::{Content, escape};

/// A `<label>`, rendering like `Label/LabelView.blade.php`.
///
/// ```
/// use cg_component::{Component, Label};
///
/// let html = Label::new("Email").for_id("email").required(true).render();
/// assert!(html.as_str().contains(r#"<span class="cg-field__required" aria-hidden="true">*</span>"#));
/// ```
#[derive(Clone, Debug)]
pub struct Label {
    content: Content,
    for_id: Option<String>,
    required: bool,
    visually_hidden: bool,
    attributes: Attributes,
}

impl Label {
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
            for_id: None,
            required: false,
            visually_hidden: false,
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub fn for_id(mut self, id: impl Into<String>) -> Self {
        self.for_id = Some(id.into());
        self
    }

    #[must_use]
    pub const fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    #[must_use]
    pub const fn visually_hidden(mut self, hidden: bool) -> Self {
        self.visually_hidden = hidden;
        self
    }

    #[must_use]
    pub fn attribute(mut self, name: &str, value: impl Into<AttributeValue>) -> Self {
        self.attributes.set(name, value);
        self
    }

    #[must_use]
    pub fn class(mut self, classes: &str) -> Self {
        self.attributes.add_classes(classes.split_whitespace());
        self
    }
}

impl Component for Label {
    fn write_html(&self, html: &mut String) {
        let hidden = if self.visually_hidden { "cg-visually-hidden" } else { "" };
        html.push_str("<label");
        html.push_str(&self.attributes.render(&["cg-field__label", hidden]));
        if let Some(id) = &self.for_id {
            let _ = write!(html, " for=\"{}\"", escape(id));
        }
        html.push('>');
        html.push_str(&self.content.to_markup());
        if self.required {
            html.push_str("<span class=\"cg-field__required\" aria-hidden=\"true\">*</span>");
        }
        html.push_str("</label>");
    }
}

/// What every form field shares, as PHP's abstract `Field`.
///
/// PHP also reads old input and validation errors from the session. Rust builders don't reach
/// into the request: pass the old value through `value` / `selected` / `checked` and the message
/// through `error`.
#[derive(Clone, Debug)]
pub(crate) struct FieldParts {
    pub name: String,
    pub label: Option<Content>,
    pub id: Option<String>,
    pub helper_text: Option<String>,
    pub error: Option<String>,
    pub required: bool,
    pub disabled: bool,
    pub read_only: bool,
    pub attributes: Attributes,
}

/// The ids a field's markup links together.
pub(crate) struct FieldIds {
    pub id: String,
    pub helper: Option<String>,
    pub error: Option<String>,
}

impl FieldIds {
    /// `aria-describedby`: helper then error, or `None`.
    pub fn described_by(&self) -> Option<String> {
        let ids: Vec<&str> = [&self.helper, &self.error]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        (!ids.is_empty()).then(|| ids.join(" "))
    }
}

impl FieldParts {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name, as the PHP constructor throws.
    pub fn new(name: &str, label: Option<Content>) -> Self {
        assert!(valid_name(name), "Field name 不合法 [{name}]。");
        Self {
            name: name.to_owned(),
            label,
            id: None,
            helper_text: None,
            error: None,
            required: false,
            disabled: false,
            read_only: false,
            attributes: Attributes::default(),
        }
    }

    pub fn ids(&self) -> FieldIds {
        let id = self
            .id
            .clone()
            .unwrap_or_else(|| format!("cg-field-{}", slug(&self.name)));
        FieldIds {
            helper: filled(self.helper_text.as_deref()).then(|| format!("{id}-help")),
            error: filled(self.error.as_deref()).then(|| format!("{id}-error")),
            id,
        }
    }

    pub fn has_error(&self) -> bool {
        filled(self.error.as_deref())
    }

    /// `cg-field [has-error]` plus any extra classes.
    pub fn wrapper_classes(&self, extra: &[&str]) -> String {
        let mut classes = vec!["cg-field"];
        classes.extend(extra.iter().copied().filter(|class| !class.is_empty()));
        if self.has_error() {
            classes.push("has-error");
        }
        classes.join(" ")
    }

    pub fn write_label(&self, html: &mut String, ids: &FieldIds) {
        if let Some(label) = &self.label {
            Label::new(label.clone())
                .for_id(ids.id.clone())
                .required(self.required)
                .write_html(html);
        }
    }

    /// The helper and error paragraphs under the control.
    pub fn write_messages(&self, html: &mut String, ids: &FieldIds) {
        if let (Some(text), Some(id)) = (&self.helper_text, &ids.helper) {
            let _ = write!(html, "<p id=\"{id}\" class=\"cg-field__help\">{}</p>", escape(text));
        }
        if let (Some(error), Some(id)) = (&self.error, &ids.error) {
            let _ = write!(
                html,
                "<p id=\"{id}\" class=\"cg-field__error\" role=\"alert\">{}</p>",
                escape(error)
            );
        }
    }

    /// The control's own attributes, with the field's state, then the caller's extra attributes
    /// minus the ones the template owns (`$except`).
    pub fn control_attributes(&self, own: Vec<(&str, AttributeValue)>, except: &[&str]) -> Attributes {
        let mut attributes = Attributes::default();
        for (name, value) in own {
            attributes.set(name, value);
        }
        let mut extra = self.attributes.clone();
        for name in except {
            extra.remove(name);
        }
        attributes.merge(extra);
        attributes
    }
}

/// `data-linker-bind` for one trigger, in PHP `LinkerAttributes::bindingValue`'s key order.
pub(crate) fn linker_binding(
    method: &str,
    on: &str,
    args: Option<&str>,
    debounce: Option<u32>,
    prevent: bool,
) -> String {
    let mut binding = format!(r#"[{{"call":{},"on":{}"#, json(method), json(on));
    if let Some(args) = args {
        let _ = write!(binding, r#","args":{}"#, json(args));
    }
    if let Some(debounce) = debounce {
        let _ = write!(binding, r#","debounce":{debounce}"#);
    }
    let _ = write!(binding, r#","prevent":{prevent}}}]"#);
    binding
}

fn json(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Laravel's `blank()` negated, for strings.
pub(crate) fn filled(text: Option<&str>) -> bool {
    text.is_some_and(|text| !text.trim().is_empty())
}

/// `Str::slug(preg_replace('/[^A-Za-z0-9]+/', '-', $name))` for field names, which are ASCII.
pub(crate) fn slug(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// `^[A-Za-z_][A-Za-z0-9_.-]*(?:\[[A-Za-z0-9_.-]*\])*$`
pub(crate) fn valid_name(name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    let (base, mut rest) = name.split_at(name.find('[').unwrap_or(name.len()));

    let base_ok = base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && base.chars().all(word);
    if !base_ok {
        return false;
    }
    while !rest.is_empty() {
        let Some(inner) = rest.strip_prefix('[') else {
            return false;
        };
        let Some(end) = inner.find(']') else { return false };
        if !inner[..end].chars().all(word) {
            return false;
        }
        rest = &inner[end + 1..];
    }
    true
}

/// `^[A-Za-z][A-Za-z0-9_:.-]*$`
pub(crate) fn valid_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphabetic())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'))
}

/// Builder methods every field has. `$event` is the default `live()` event.
macro_rules! field_builders {
    ($type:ty, $event:literal) => {
        impl $type {
            #[must_use]
            pub fn label(mut self, label: impl Into<$crate::Content>) -> Self {
                self.field.label = Some(label.into());
                self
            }

            /// The control's id; defaults to `cg-field-<name>`.
            ///
            /// # Panics
            ///
            /// Panics on an id outside `^[A-Za-z][A-Za-z0-9_:.-]*$`.
            #[must_use]
            pub fn id(mut self, id: impl Into<String>) -> Self {
                let id = id.into();
                assert!($crate::field::valid_id(&id), "Field id 不合法 [{id}]。");
                self.field.id = Some(id);
                self
            }

            #[must_use]
            pub fn helper_text(mut self, text: impl Into<String>) -> Self {
                self.field.helper_text = Some(text.into());
                self
            }

            /// A validation message (PHP reads it from the session's error bag).
            #[must_use]
            pub fn error(mut self, message: impl Into<String>) -> Self {
                self.field.error = Some(message.into());
                self
            }

            #[must_use]
            pub const fn required(mut self, required: bool) -> Self {
                self.field.required = required;
                self
            }

            #[must_use]
            pub const fn disabled(mut self, disabled: bool) -> Self {
                self.field.disabled = disabled;
                self
            }

            #[must_use]
            pub const fn read_only(mut self, read_only: bool) -> Self {
                self.field.read_only = read_only;
                self
            }

            /// Binds the value to a client state key (`data-state-bind`).
            ///
            /// # Panics
            ///
            /// Panics when the key isn't a valid state key.
            #[must_use]
            pub fn state(self, key: &str) -> Self {
                $crate::button::assert_state_key(key);
                self.attribute("data-state-bind", key)
            }

            /// Calls `method` on the nearest Linker host as the value changes, with the field name
            /// as the argument and a 300 ms debounce (PHP `live()`).
            #[must_use]
            pub fn live(self, method: &str) -> Self {
                let name = self.field.name.clone();
                self.attribute(
                    "data-linker-bind",
                    $crate::field::linker_binding(method, $event, Some(&name), Some(300), false),
                )
            }

            #[must_use]
            pub fn attributes(mut self, attributes: $crate::Attributes) -> Self {
                self.field.attributes.merge(attributes);
                self
            }

            #[must_use]
            pub fn attribute(mut self, name: &str, value: impl Into<$crate::AttributeValue>) -> Self {
                self.field.attributes.set(name, value);
                self
            }

            #[must_use]
            pub fn class(mut self, classes: &str) -> Self {
                self.field.attributes.add_classes(classes.split_whitespace());
                self
            }
        }
    };
}

pub(crate) use field_builders;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_php() {
        for name in ["email", "_token", "user.email", "items[]", "items[0][name]"] {
            assert!(valid_name(name), "{name}");
        }
        for name in ["1st", "a b", "items[", "items[a b]", "a]"] {
            assert!(!valid_name(name), "{name}");
        }
    }

    #[test]
    fn ids_are_slugs_of_the_name() {
        assert_eq!(slug("project_name"), "project-name");
        assert_eq!(slug("items[0][Name]"), "items-0-name");
    }

    #[test]
    fn bindings_match_php() {
        assert_eq!(
            linker_binding("check", "input", Some("user.email"), Some(300), false),
            r#"[{"call":"check","on":"input","args":"user.email","debounce":300,"prevent":false}]"#
        );
        assert_eq!(
            linker_binding("toggle", "click", None, None, true),
            r#"[{"call":"toggle","on":"click","prevent":true}]"#
        );
    }
}
