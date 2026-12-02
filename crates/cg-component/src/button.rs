use std::fmt::Write;

use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::html::{Content, escape};
use crate::icon::{Icon, IconInput};
use crate::options::{ButtonType, Color, IconPosition, Size, Variant};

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
    label: Content,
    color: Color,
    size: Size,
    variant: Variant,
    icon: Option<Icon>,
    icon_position: IconPosition,
    disabled: bool,
    icon_only: bool,
    accessible_label: Option<String>,
    button_type: ButtonType,
    name: Option<String>,
    value: Option<ButtonValue>,
    attributes: Attributes,
}

impl Button {
    #[must_use]
    pub fn new(label: impl Into<Content>) -> Self {
        Self {
            label: label.into(),
            color: Color::Primary,
            size: Size::Md,
            variant: Variant::Solid,
            icon: None,
            icon_position: IconPosition::Before,
            disabled: false,
            icon_only: false,
            accessible_label: None,
            button_type: ButtonType::Button,
            name: None,
            value: None,
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    #[must_use]
    pub const fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub const fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// A registered icon name (rendered small, as in PHP) or a configured [`Icon`].
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconInput>) -> Self {
        self.icon = Some(icon.into().into_icon());
        self
    }

    #[must_use]
    pub const fn icon_position(mut self, position: IconPosition) -> Self {
        self.icon_position = position;
        self
    }

    /// Shows only the icon and hides the label visually. The accessible label defaults to the
    /// text label; an `Html` label needs an explicit one.
    #[must_use]
    pub fn icon_only(mut self, accessible_label: Option<&str>) -> Self {
        self.icon_only = true;
        self.accessible_label = accessible_label.map(str::to_owned);
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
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

    /// Sets a client state key when clicked (`data-state-set="key=<json>"`), as PHP's `stateSet`.
    ///
    /// # Panics
    ///
    /// Panics when the key isn't a valid state key.
    #[must_use]
    pub fn state_set(self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        assert_state_key(key);
        let encoded = format!("{key}={}", value.into());
        self.attribute("data-state-set", encoded)
    }

    /// Toggles a boolean client state key when clicked.
    ///
    /// # Panics
    ///
    /// Panics when the key isn't a valid state key.
    #[must_use]
    pub fn state_toggle(self, key: &str) -> Self {
        assert_state_key(key);
        self.attribute("data-state-toggle", key)
    }

    #[must_use]
    pub fn opens_modal(self, key: &str) -> Self {
        self.state_set(key, true)
    }

    #[must_use]
    pub fn closes_modal(self, key: &str) -> Self {
        self.state_set(key, false)
    }

    /// Merges a set of extra attributes, as PHP's `attributes([...])`.
    #[must_use]
    pub fn attributes(mut self, attributes: Attributes) -> Self {
        self.attributes.merge(attributes);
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

    /// Checks the rules PHP enforces when rendering: an icon-only button needs an icon and a
    /// plain-text accessible label.
    ///
    /// # Errors
    ///
    /// Returns the PHP version's message for the broken rule.
    pub fn validate(&self) -> Result<(), String> {
        if self.icon_only && self.icon.is_none() {
            return Err("iconOnly Action 必須設定 icon。".to_owned());
        }

        if self.icon_only && self.resolved_accessible_label().is_none() {
            return Err("iconOnly Action 需要純文字 accessible label。".to_owned());
        }

        Ok(())
    }

    fn resolved_accessible_label(&self) -> Option<&str> {
        self.accessible_label
            .as_deref()
            .or_else(|| self.label.as_text())
            .filter(|label| !label.trim().is_empty())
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

        let variant = format!("cg-action--{}", self.variant);
        let color = format!("cg-action--{}", self.color);
        let size = format!("cg-action--{}", self.size);
        let icon_only = if self.icon_only { "cg-action--icon-only" } else { "" };

        html.push_str("<button");
        html.push_str(
            &self
                .attributes
                .render(&["cg-action", "cg-button", &variant, &color, &size, icon_only]),
        );
        let _ = write!(html, " data-component=\"button\" type=\"{}\"", self.button_type);

        if let Some(name) = &self.name {
            let _ = write!(html, " name=\"{}\"", escape(name));
        }
        if let Some(value) = &self.value {
            let _ = write!(html, " value=\"{}\"", escape(&value.0));
        }
        if self.disabled {
            html.push_str(" disabled aria-disabled=\"true\"");
        }
        if self.icon_only {
            let label = self.resolved_accessible_label().unwrap_or_default();
            let _ = write!(html, " aria-label=\"{}\"", escape(label));
        }
        html.push('>');

        if let Some(icon) = self
            .icon
            .as_ref()
            .filter(|_| self.icon_position == IconPosition::Before)
        {
            icon.write_html(html);
        }

        let label_class = if self.icon_only {
            "cg-action__label cg-visually-hidden"
        } else {
            "cg-action__label"
        };
        let _ = write!(html, "<span class=\"{label_class}\">{}</span>", self.label.to_markup());

        if let Some(icon) = self.icon.as_ref().filter(|_| self.icon_position == IconPosition::After) {
            icon.write_html(html);
        }

        html.push_str("</button>");
    }
}

/// A button's submitted `value`. Booleans become `1` / `0`, as in the PHP template.
#[derive(Clone, Debug)]
pub struct ButtonValue(String);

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

fn assert_state_key(key: &str) {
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
