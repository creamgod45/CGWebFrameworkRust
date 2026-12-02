use std::fmt::Write;

use crate::Component;
use crate::action::{ActionParts, action_builders};
use crate::html::{Content, escape};
use crate::options::ButtonType;

/// A `<button>` action, rendering like `Button/ButtonView.blade.php` (which builds on `Action`).
///
/// ```
/// use cg_component::{Button, ButtonType, Component};
///
/// let html = Button::new("Save").icon("check").button_type(ButtonType::Submit).render();
/// assert!(html.as_str().starts_with("<button class=\"cg-action cg-button"));
/// ```
#[derive(Clone, Debug)]
pub struct Button {
    parts: ActionParts,
    button_type: ButtonType,
    name: Option<String>,
    value: Option<ButtonValue>,
}

action_builders!(Button);

impl Button {
    #[must_use]
    pub fn new(label: impl Into<Content>) -> Self {
        Self {
            parts: ActionParts::new(label.into()),
            button_type: ButtonType::Button,
            name: None,
            value: None,
        }
    }

    #[must_use]
    pub const fn button_type(mut self, button_type: ButtonType) -> Self {
        self.button_type = button_type;
        self
    }

    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    #[must_use]
    pub fn value(mut self, value: impl Into<ButtonValue>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Calls a method on the nearest Linker host when clicked (PHP `linkerCall`).
    #[must_use]
    pub fn linker_call(self, method: &str) -> Self {
        self.attribute(
            "data-linker-bind",
            crate::field::linker_binding(method, "click", None, None, true),
        )
    }

    /// Checks the rules PHP enforces when rendering: an icon-only button needs an icon and a
    /// plain-text accessible label.
    ///
    /// # Errors
    ///
    /// Returns the PHP version's message for the broken rule.
    pub fn validate(&self) -> Result<(), String> {
        self.parts.validate()
    }
}

impl Component for Button {
    /// # Panics
    ///
    /// Panics when [`validate`](Button::validate) fails, as the PHP view throws.
    fn write_html(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }

        let classes = self.parts.classes("cg-button");
        let classes: Vec<&str> = classes.iter().map(String::as_str).collect();

        html.push_str("<button");
        html.push_str(&self.parts.attributes.render(&classes));
        let _ = write!(html, " data-component=\"button\" type=\"{}\"", self.button_type);

        if let Some(name) = &self.name {
            let _ = write!(html, " name=\"{}\"", escape(name));
        }
        if let Some(value) = &self.value {
            let _ = write!(html, " value=\"{}\"", escape(&value.0));
        }
        if self.parts.disabled {
            html.push_str(" disabled aria-disabled=\"true\"");
        }
        self.parts.write_accessible_label(html);
        html.push('>');
        self.parts.write_content(html);
        html.push_str("</button>");
    }
}

/// A button's submitted `value`. Booleans become `1` / `0`, as in the PHP template.
#[derive(Clone, Debug)]
pub struct ButtonValue(pub(crate) String);

impl From<&str> for ButtonValue {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ButtonValue {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<bool> for ButtonValue {
    fn from(value: bool) -> Self {
        Self(if value { "1" } else { "0" }.to_owned())
    }
}

impl From<i64> for ButtonValue {
    fn from(value: i64) -> Self {
        Self(value.to_string())
    }
}

impl From<f64> for ButtonValue {
    fn from(value: f64) -> Self {
        Self(value.to_string())
    }
}

pub(crate) fn assert_state_key(key: &str) {
    if let Err(message) = validate_state_key(key) {
        panic!("{message}");
    }
}

/// Accepts PHP's state keys: `^@?[A-Za-z][A-Za-z0-9_.-]*$`.
pub(crate) fn validate_state_key(key: &str) -> Result<(), String> {
    let body = key.strip_prefix('@').unwrap_or(key);
    let mut characters = body.chars();

    let valid = characters.next().is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));

    if valid {
        Ok(())
    } else {
        Err(format!("不合法的 state key [{key}]。"))
    }
}
