use std::fmt::Write;

use crate::Component;
use crate::attributes::AttributeValue;
use crate::button::ButtonValue;
use crate::field::{FieldParts, field_builders};
use crate::html::escape;
use crate::options::{Size, ToggleColor};
use crate::text_input::state_attributes;

/// A checkbox with a hidden fallback value, rendering like `Checkbox/CheckboxView.blade.php`.
///
/// ```
/// use cg_component::{Checkbox, Component};
///
/// let html = Checkbox::new("terms").label("I agree").checked(true).render();
/// assert!(html.as_str().contains(r#"<input type="hidden" name="terms" value="0">"#));
/// ```
#[derive(Clone, Debug)]
pub struct Checkbox {
    field: FieldParts,
    value: String,
    unchecked_value: Option<String>,
    checked: bool,
}

field_builders!(Checkbox, "change");

impl Checkbox {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            field: FieldParts::new(name, None),
            value: "1".to_owned(),
            unchecked_value: Some("0".to_owned()),
            checked: false,
        }
    }

    /// The submitted value when checked (default `1`).
    #[must_use]
    pub fn value(mut self, value: impl Into<ButtonValue>) -> Self {
        self.value = value.into().0;
        self
    }

    /// The hidden input's value when unchecked (default `0`); `None` drops the hidden input.
    #[must_use]
    pub fn unchecked_value(mut self, value: Option<ButtonValue>) -> Self {
        self.unchecked_value = value.map(|value| value.0);
        self
    }

    /// Checked state; after a failed submission pass `old == value`.
    #[must_use]
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    fn write_hidden(&self, html: &mut String) {
        if let Some(unchecked) = &self.unchecked_value {
            let _ = write!(
                html,
                "<input type=\"hidden\" name=\"{}\" value=\"{}\"{}>",
                escape(&self.field.name),
                escape(unchecked),
                if self.field.disabled { " disabled" } else { "" }
            );
        }
    }

    fn input_attributes(
        &self,
        ids: &crate::field::FieldIds,
        classes: &[&str],
        extra: Vec<(&'static str, AttributeValue)>,
    ) -> String {
        let field = &self.field;
        let mut own = vec![
            ("type", AttributeValue::from("checkbox")),
            ("id", ids.id.clone().into()),
            ("name", field.name.clone().into()),
            ("value", self.value.clone().into()),
            ("checked", AttributeValue::Flag(self.checked)),
        ];
        own.extend(extra);
        let attributes = field.control_attributes(
            own,
            &[
                "type",
                "id",
                "name",
                "value",
                "checked",
                "required",
                "disabled",
                "readonly",
                "role",
                "aria-readonly",
                "aria-invalid",
                "aria-describedby",
            ],
        );
        field.node.render_with(&attributes, classes)
    }
}

impl Component for Checkbox {
    fn is_visible(&self) -> bool {
        self.field.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let ids = self.field.ids();

        crate::text_input::open_wrapper(html, &self.field, &["cg-choice-field"]);
        self.write_hidden(html);
        html.push_str("<div class=\"cg-choice-field__row\"><input");
        html.push_str(&self.input_attributes(
            &ids,
            &["cg-choice-field__control", "cg-checkbox"],
            state_attributes(&self.field, &ids, false),
        ));
        html.push_str(" data-component=\"checkbox\">");
        self.field.write_label(html, &ids);
        html.push_str("</div>");
        self.field.write_messages(html, &ids);
        html.push_str("</div>");
    }
}

/// A switch: a checkbox with `role="switch"` and a styled track, rendering like
/// `Toggle/ToggleView.blade.php`.
#[derive(Clone, Debug)]
pub struct Toggle {
    checkbox: Checkbox,
    color: ToggleColor,
    size: Size,
    inline: bool,
}

field_builders!(Toggle, "change", checkbox.field);

impl Toggle {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            checkbox: Checkbox::new(name),
            color: ToggleColor::Primary,
            size: Size::Md,
            inline: false,
        }
    }

    #[must_use]
    pub const fn color(mut self, color: ToggleColor) -> Self {
        self.color = color;
        self
    }

    #[must_use]
    pub const fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    #[must_use]
    pub const fn inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    /// The submitted value when on (default `1`).
    #[must_use]
    pub fn value(mut self, value: impl Into<ButtonValue>) -> Self {
        self.checkbox = self.checkbox.value(value);
        self
    }

    /// The hidden input's value when off (default `0`); `None` drops the hidden input.
    #[must_use]
    pub fn unchecked_value(mut self, value: Option<ButtonValue>) -> Self {
        self.checkbox = self.checkbox.unchecked_value(value);
        self
    }

    #[must_use]
    pub fn checked(mut self, checked: bool) -> Self {
        self.checkbox = self.checkbox.checked(checked);
        self
    }
}

impl Component for Toggle {
    fn is_visible(&self) -> bool {
        self.checkbox.field.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let checkbox = &self.checkbox;
        let field = &checkbox.field;
        let ids = field.ids();

        let inline = if self.inline { "cg-toggle-field--inline" } else { "" };
        html.push_str("<div class=\"");
        html.push_str(&field.wrapper_classes(&["cg-toggle-field", inline]));
        let _ = write!(html, "\" data-field=\"{}\" data-toggle>", escape(&field.name));
        checkbox.write_hidden(html);

        let mut extra = vec![
            ("required", AttributeValue::Flag(field.required)),
            ("disabled", AttributeValue::Flag(field.disabled)),
            ("role", "switch".into()),
        ];
        if field.read_only {
            extra.push(("aria-readonly", "true".into()));
        }
        if field.has_error() {
            extra.push(("aria-invalid", "true".into()));
        }
        if let Some(described_by) = ids.described_by() {
            extra.push(("aria-describedby", described_by.into()));
        }

        html.push_str("<div class=\"cg-toggle__row\"><input");
        html.push_str(&checkbox.input_attributes(&ids, &["cg-toggle__input"], extra));
        html.push_str(" data-component=\"toggle\"");
        if field.read_only {
            html.push_str(" data-toggle-readonly");
        }
        let _ = write!(
            html,
            "><label class=\"cg-toggle__track cg-toggle__track--{} cg-toggle__track--{}\" for=\"{}\" aria-hidden=\"true\"><span class=\"cg-toggle__thumb\"></span></label>",
            self.color,
            self.size,
            escape(&ids.id)
        );
        field.write_label(html, &ids);
        html.push_str("</div>");
        field.write_messages(html, &ids);
        html.push_str("</div>");
    }
}
