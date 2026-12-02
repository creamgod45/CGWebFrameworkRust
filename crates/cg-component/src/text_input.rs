use crate::Component;
use crate::attributes::AttributeValue;
use crate::button::ButtonValue;
use crate::field::{FieldParts, field_builders};
use crate::html::escape;
use crate::options::InputType;

/// A single-line `<input>`, rendering like `TextInput/TextInputView.blade.php`.
///
/// ```
/// use cg_component::{Component, InputType, TextInput};
///
/// let html = TextInput::new("email").label("Email").input_type(InputType::Email).required(true).render();
/// assert!(html.as_str().contains(r#"id="cg-field-email""#));
/// ```
#[derive(Clone, Debug)]
pub struct TextInput {
    field: FieldParts,
    input_type: InputType,
    value: Option<String>,
    placeholder: Option<String>,
    autocomplete: Option<String>,
    min: Option<String>,
    max: Option<String>,
    step: Option<String>,
    min_length: Option<u32>,
    max_length: Option<u32>,
    input_mode: Option<String>,
}

field_builders!(TextInput, "input");

impl TextInput {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            field: FieldParts::new(name, None),
            input_type: InputType::Text,
            value: None,
            placeholder: None,
            autocomplete: None,
            min: None,
            max: None,
            step: None,
            min_length: None,
            max_length: None,
            input_mode: None,
        }
    }

    #[must_use]
    pub const fn input_type(mut self, input_type: InputType) -> Self {
        self.input_type = input_type;
        self
    }

    /// The value; pass the old input here after a failed submission. Booleans become `1` / `0`.
    #[must_use]
    pub fn value(mut self, value: impl Into<ButtonValue>) -> Self {
        self.value = Some(value.into().0);
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    #[must_use]
    pub fn autocomplete(mut self, autocomplete: impl Into<String>) -> Self {
        self.autocomplete = Some(autocomplete.into());
        self
    }

    #[must_use]
    pub fn min(mut self, min: impl ToString) -> Self {
        self.min = Some(min.to_string());
        self
    }

    #[must_use]
    pub fn max(mut self, max: impl ToString) -> Self {
        self.max = Some(max.to_string());
        self
    }

    #[must_use]
    pub fn step(mut self, step: impl ToString) -> Self {
        self.step = Some(step.to_string());
        self
    }

    #[must_use]
    pub const fn min_length(mut self, length: u32) -> Self {
        self.min_length = Some(length);
        self
    }

    #[must_use]
    pub const fn max_length(mut self, length: u32) -> Self {
        self.max_length = Some(length);
        self
    }

    #[must_use]
    pub fn input_mode(mut self, mode: impl Into<String>) -> Self {
        self.input_mode = Some(mode.into());
        self
    }
}

impl Component for TextInput {
    fn is_visible(&self) -> bool {
        self.field.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let ids = self.field.ids();
        let field = &self.field;

        let mut own = vec![
            ("type", AttributeValue::from(self.input_type.as_str())),
            ("id", ids.id.clone().into()),
            ("name", field.name.clone().into()),
        ];
        let optional = [
            ("value", self.value.clone()),
            ("placeholder", self.placeholder.clone()),
            ("autocomplete", self.autocomplete.clone()),
            ("min", self.min.clone()),
            ("max", self.max.clone()),
            ("step", self.step.clone()),
            ("minlength", self.min_length.map(|n| n.to_string())),
            ("maxlength", self.max_length.map(|n| n.to_string())),
            ("inputmode", self.input_mode.clone()),
        ];
        own.extend(
            optional
                .into_iter()
                .filter_map(|(name, value)| Some((name, value?.into()))),
        );
        own.extend(state_attributes(field, &ids, true));

        let attributes = field.control_attributes(
            own,
            &[
                "type",
                "id",
                "name",
                "value",
                "required",
                "disabled",
                "readonly",
                "aria-invalid",
                "aria-describedby",
            ],
        );

        open_wrapper(html, field, &[]);
        field.write_label(html, &ids);
        html.push_str("<input");
        html.push_str(
            &field
                .node
                .render_with(&attributes, &["cg-field__control", "cg-text-input"]),
        );
        html.push_str(" data-component=\"text-input\">");
        field.write_messages(html, &ids);
        html.push_str("</div>");
    }
}

/// A multi-line `<textarea>`, rendering like `TextArea/TextAreaView.blade.php`.
#[derive(Clone, Debug)]
pub struct TextArea {
    field: FieldParts,
    value: Option<String>,
    placeholder: Option<String>,
    rows: u32,
    min_length: Option<u32>,
    max_length: Option<u32>,
}

field_builders!(TextArea, "input");

impl TextArea {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            field: FieldParts::new(name, None),
            value: None,
            placeholder: None,
            rows: 4,
            min_length: None,
            max_length: None,
        }
    }

    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// # Panics
    ///
    /// Panics when `rows` is 0.
    #[must_use]
    pub fn rows(mut self, rows: u32) -> Self {
        assert!(rows >= 1, "TextArea rows 必須是正整數。");
        self.rows = rows;
        self
    }

    #[must_use]
    pub const fn min_length(mut self, length: u32) -> Self {
        self.min_length = Some(length);
        self
    }

    #[must_use]
    pub const fn max_length(mut self, length: u32) -> Self {
        self.max_length = Some(length);
        self
    }
}

impl Component for TextArea {
    fn is_visible(&self) -> bool {
        self.field.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let ids = self.field.ids();
        let field = &self.field;

        let mut own = vec![
            ("id", AttributeValue::from(ids.id.clone())),
            ("name", field.name.clone().into()),
        ];
        let optional = [
            ("placeholder", self.placeholder.clone()),
            ("rows", Some(self.rows.to_string())),
            ("minlength", self.min_length.map(|n| n.to_string())),
            ("maxlength", self.max_length.map(|n| n.to_string())),
        ];
        own.extend(
            optional
                .into_iter()
                .filter_map(|(name, value)| Some((name, value?.into()))),
        );
        own.extend(state_attributes(field, &ids, true));

        let attributes = field.control_attributes(
            own,
            &[
                "id",
                "name",
                "required",
                "disabled",
                "readonly",
                "aria-invalid",
                "aria-describedby",
            ],
        );

        open_wrapper(html, field, &[]);
        field.write_label(html, &ids);
        html.push_str("<textarea");
        html.push_str(
            &field
                .node
                .render_with(&attributes, &["cg-field__control", "cg-text-area"]),
        );
        html.push_str(" data-component=\"text-area\">");
        html.push_str(&escape(self.value.as_deref().unwrap_or_default()));
        html.push_str("</textarea>");
        field.write_messages(html, &ids);
        html.push_str("</div>");
    }
}

/// `required`, `disabled`, `readonly` (when the control has it), `aria-invalid` and
/// `aria-describedby`, in the templates' order.
pub(crate) fn state_attributes(
    field: &FieldParts,
    ids: &crate::field::FieldIds,
    read_only: bool,
) -> Vec<(&'static str, AttributeValue)> {
    let mut attributes = vec![
        ("required", AttributeValue::Flag(field.required)),
        ("disabled", AttributeValue::Flag(field.disabled)),
    ];
    if read_only {
        attributes.push(("readonly", AttributeValue::Flag(field.read_only)));
    }
    if field.has_error() {
        attributes.push(("aria-invalid", "true".into()));
    }
    if let Some(described_by) = ids.described_by() {
        attributes.push(("aria-describedby", described_by.into()));
    }
    attributes
}

/// `<div class="cg-field … [has-error]" data-field="name">`
pub(crate) fn open_wrapper(html: &mut String, field: &FieldParts, classes: &[&str]) {
    html.push_str("<div class=\"");
    html.push_str(&field.wrapper_classes(classes));
    html.push_str("\" data-field=\"");
    html.push_str(&escape(&field.name));
    html.push_str("\">");
}
