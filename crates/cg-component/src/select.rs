use std::fmt::Write;

use crate::Component;
use crate::attributes::AttributeValue;
use crate::field::{FieldParts, field_builders};
use crate::html::{Content, escape};
use crate::options::Size;

#[derive(Clone, Debug)]
enum SelectOption {
    Single {
        value: String,
        label: String,
    },
    Group {
        label: String,
        options: Vec<(String, String)>,
    },
}

/// A native `<select>`, rendering like `Select/SelectView.blade.php`.
///
/// ```
/// use cg_component::{Component, Select};
///
/// let html = Select::new("locale").label("Language").option("en", "English").option("zh-TW", "繁體中文").selected("en").render();
/// assert!(html.as_str().contains(r#"<option value="en" selected>English</option>"#));
/// ```
#[derive(Clone, Debug)]
pub struct Select {
    field: FieldParts,
    options: Vec<SelectOption>,
    selected: Vec<String>,
    placeholder: Option<String>,
    multiple: bool,
}

field_builders!(Select, "change");

impl Select {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            field: FieldParts::new(name, None),
            options: Vec::new(),
            selected: Vec::new(),
            placeholder: None,
            multiple: false,
        }
    }

    #[must_use]
    pub fn option(mut self, value: impl ToString, label: impl Into<String>) -> Self {
        self.options.push(SelectOption::Single {
            value: value.to_string(),
            label: label.into(),
        });
        self
    }

    /// Adds `(value, label)` pairs in order.
    #[must_use]
    pub fn options<V: ToString, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        options
            .into_iter()
            .fold(self, |select, (value, label)| select.option(value, label))
    }

    /// An `<optgroup>`.
    #[must_use]
    pub fn group<V: ToString, L: Into<String>>(
        mut self,
        label: impl Into<String>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        self.options.push(SelectOption::Group {
            label: label.into(),
            options: options
                .into_iter()
                .map(|(value, label)| (value.to_string(), label.into()))
                .collect(),
        });
        self
    }

    /// Selects a value; a multiple select can select several.
    #[must_use]
    pub fn selected(mut self, value: impl ToString) -> Self {
        if !self.multiple {
            self.selected.clear();
        }
        self.selected.push(value.to_string());
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Allows several values; the submitted name gets `[]`.
    #[must_use]
    pub const fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    fn selected_values(&self) -> Vec<&str> {
        // PHP casts a missing single selection to `''`, which selects the placeholder.
        if !self.multiple && self.selected.is_empty() {
            return vec![""];
        }
        let values = self.selected.iter().map(String::as_str);
        if self.multiple {
            values.collect()
        } else {
            values.take(1).collect()
        }
    }
}

impl Component for Select {
    fn is_visible(&self) -> bool {
        self.field.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let ids = self.field.ids();
        let field = &self.field;
        let selected = self.selected_values();

        let name = if self.multiple && !field.name.ends_with("[]") {
            format!("{}[]", field.name)
        } else {
            field.name.clone()
        };
        let mut own = vec![
            ("id", AttributeValue::from(ids.id.clone())),
            ("name", name.into()),
            ("multiple", AttributeValue::Flag(self.multiple)),
        ];
        own.extend(crate::text_input::state_attributes(field, &ids, false));
        let attributes = field.control_attributes(
            own,
            &[
                "id",
                "name",
                "multiple",
                "required",
                "disabled",
                "readonly",
                "aria-invalid",
                "aria-describedby",
            ],
        );

        crate::text_input::open_wrapper(html, field, &[]);
        field.write_label(html, &ids);
        html.push_str("<select");
        html.push_str(&field.node.render_with(&attributes, &["cg-field__control", "cg-select"]));
        html.push_str(" data-component=\"select\">");

        let option = |html: &mut String, value: &str, label: &str, disabled: bool| {
            let _ = write!(
                html,
                "<option value=\"{}\"{}{}>{}</option>",
                escape(value),
                if selected.contains(&value) { " selected" } else { "" },
                if disabled { " disabled" } else { "" },
                escape(label)
            );
        };

        if let Some(placeholder) = self.placeholder.as_deref().filter(|_| !self.multiple) {
            option(html, "", placeholder, field.required);
        }
        for entry in &self.options {
            match entry {
                SelectOption::Single { value, label } => option(html, value, label, false),
                SelectOption::Group { label, options } => {
                    let _ = write!(html, "<optgroup label=\"{}\">", escape(label));
                    for (value, label) in options {
                        option(html, value, label, false);
                    }
                    html.push_str("</optgroup>");
                }
            }
        }

        html.push_str("</select>");
        field.write_messages(html, &ids);
        html.push_str("</div>");
    }
}

/// A row of radio buttons styled as segments, rendering like
/// `SegmentedControl/SegmentedControlView.blade.php`.
#[derive(Clone, Debug)]
pub struct SegmentedControl {
    field: FieldParts,
    options: Vec<(String, Content)>,
    selected: Option<String>,
    disabled_options: Vec<String>,
    size: Size,
    block: bool,
}

field_builders!(SegmentedControl, "change");

impl SegmentedControl {
    /// # Panics
    ///
    /// Panics when the name isn't a valid field name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            field: FieldParts::new(name, None),
            options: Vec::new(),
            selected: None,
            disabled_options: Vec::new(),
            size: Size::Md,
            block: false,
        }
    }

    /// # Panics
    ///
    /// Panics when the value is empty.
    #[must_use]
    pub fn option(mut self, value: impl ToString, label: impl Into<Content>) -> Self {
        let value = value.to_string();
        assert!(!value.is_empty(), "SegmentedControl option value 必須是非空 scalar。");
        self.options.push((value, label.into()));
        self
    }

    /// Adds `(value, label)` pairs in order (PHP `options([...])`).
    ///
    /// # Panics
    ///
    /// Panics when a value is empty.
    #[must_use]
    pub fn options<V: ToString, L: Into<Content>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        options
            .into_iter()
            .fold(self, |control, (value, label)| control.option(value, label))
    }

    #[must_use]
    pub fn selected(mut self, value: impl ToString) -> Self {
        self.selected = Some(value.to_string());
        self
    }

    #[must_use]
    pub fn disable_options<V: ToString>(mut self, values: impl IntoIterator<Item = V>) -> Self {
        self.disabled_options.clear();
        for value in values {
            let value = value.to_string();
            if !self.disabled_options.contains(&value) {
                self.disabled_options.push(value);
            }
        }
        self
    }

    #[must_use]
    pub const fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Stretches to the container's width.
    #[must_use]
    pub const fn block(mut self, block: bool) -> Self {
        self.block = block;
        self
    }
}

impl Component for SegmentedControl {
    fn is_visible(&self) -> bool {
        self.field.node.visible
    }

    /// # Panics
    ///
    /// Panics without options, as the PHP view throws.
    fn write_markup(&self, html: &mut String) {
        assert!(!self.options.is_empty(), "SegmentedControl 至少需要一個 option。");
        let ids = self.field.ids();
        let field = &self.field;

        let block = if self.block { "cg-segmented-control--block" } else { "" };
        let _ = write!(
            html,
            "<fieldset class=\"{}\" data-field=\"{}\" data-component=\"segmented-control\"",
            field.wrapper_classes(&["cg-segmented-control", block]),
            escape(&field.name)
        );
        if field.disabled {
            html.push_str(" disabled");
        }
        if let Some(described_by) = ids.described_by() {
            let _ = write!(html, " aria-describedby=\"{}\"", escape(&described_by));
        }
        html.push_str("><legend class=\"cg-segmented-control__legend\">");
        match &field.label {
            Some(label) => html.push_str(&label.to_markup()),
            None => html.push_str(&escape(&field.name)),
        }
        if field.required {
            html.push_str("<span aria-hidden=\"true\"> *</span>");
        }
        let _ = write!(
            html,
            "</legend><div class=\"cg-segmented-control__group cg-segmented-control__group--{}\">",
            self.size
        );

        for (index, (value, label)) in self.options.iter().enumerate() {
            let option_id = format!("{}-{index}", ids.id);
            let mut own = vec![
                ("type", AttributeValue::from("radio")),
                ("id", option_id.clone().into()),
                ("name", field.name.clone().into()),
                ("value", value.clone().into()),
                ("checked", AttributeValue::Flag(self.selected.as_ref() == Some(value))),
                ("required", AttributeValue::Flag(field.required)),
                (
                    "disabled",
                    AttributeValue::Flag(field.disabled || self.disabled_options.contains(value)),
                ),
            ];
            if field.has_error() {
                own.push(("aria-invalid", "true".into()));
            }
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
                    "aria-invalid",
                ],
            );

            html.push_str("<div class=\"cg-segmented-control__option\"><input");
            html.push_str(&field.node.render_with(&attributes, &["cg-segmented-control__input"]));
            let _ = write!(
                html,
                " data-segmented-option><label for=\"{}\" class=\"cg-segmented-control__label\">{}</label></div>",
                escape(&option_id),
                label.to_markup()
            );
        }

        html.push_str("</div>");
        field.write_messages(html, &ids);
        html.push_str("</fieldset>");
    }
}
