use std::fmt::Write;

use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::children::Children;
use crate::html::{Content, escape, next_instance, xxh128};

/// A `<fieldset>` grouping fields in one to four columns, rendering like
/// `FieldSet/FieldSetView.blade.php`.
///
/// ```
/// use cg_component::{Component, FieldSet, TextInput};
///
/// let html = FieldSet::new("Profile").columns(2).push(TextInput::new("name").label("Name")).render();
/// assert!(html.as_str().contains("cg-fieldset--columns-2"));
/// ```
#[derive(Clone, Debug)]
pub struct FieldSet {
    legend: Content,
    description: Option<Content>,
    children: Children,
    disabled: bool,
    legend_hidden: bool,
    columns: u8,
    key: String,
    attributes: Attributes,
}

impl FieldSet {
    /// # Panics
    ///
    /// Panics when the legend is blank text.
    #[must_use]
    pub fn new(legend: impl Into<Content>) -> Self {
        let legend = legend.into();
        assert!(
            legend.as_text().is_none_or(|text| !text.trim().is_empty()),
            "FieldSet legend 不可為空。"
        );
        Self {
            legend,
            description: None,
            children: Children::default(),
            disabled: false,
            legend_hidden: false,
            columns: 1,
            key: format!("instance-{}", next_instance()),
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, child: impl Component) -> Self {
        self.children.push(&child);
        self
    }

    /// # Panics
    ///
    /// Panics when the description is blank text.
    #[must_use]
    pub fn description(mut self, description: impl Into<Content>) -> Self {
        let description = description.into();
        assert!(
            description.as_text().is_none_or(|text| !text.trim().is_empty()),
            "FieldSet description 不可為空。"
        );
        self.description = Some(description);
        self
    }

    /// Disables every control inside (native `<fieldset disabled>`).
    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn hide_legend(mut self, hidden: bool) -> Self {
        self.legend_hidden = hidden;
        self
    }

    /// # Panics
    ///
    /// Panics unless `columns` is between 1 and 4.
    #[must_use]
    pub fn columns(mut self, columns: u8) -> Self {
        assert!((1..=4).contains(&columns), "FieldSet columns 必須介於 1 到 4。");
        self.columns = columns;
        self
    }

    /// Seeds the description's id, so it stays the same across renders.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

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
}

impl Component for FieldSet {
    /// # Panics
    ///
    /// Panics without children, as the PHP view throws.
    fn write_html(&self, html: &mut String) {
        assert!(!self.children.is_empty(), "FieldSet 至少需要一個 Component。");

        let description_id = self
            .description
            .as_ref()
            .map(|_| format!("cg-fieldset-{}-description", &xxh128(&self.key)[..12]));

        let mut attributes = self.attributes.clone();
        for owned in ["data-component", "disabled", "aria-describedby"] {
            attributes.remove(owned);
        }
        let columns = format!("cg-fieldset--columns-{}", self.columns);

        html.push_str("<fieldset");
        html.push_str(&attributes.render(&["cg-fieldset", &columns]));
        html.push_str(" data-component=\"field-set\"");
        if self.disabled {
            html.push_str(" disabled");
        }
        if let Some(id) = &description_id {
            let _ = write!(html, " aria-describedby=\"{id}\"");
        }
        let legend_class = if self.legend_hidden {
            "cg-fieldset__legend cg-visually-hidden"
        } else {
            "cg-fieldset__legend"
        };
        let _ = write!(
            html,
            "><legend class=\"{legend_class}\">{}</legend>",
            self.legend.to_markup()
        );
        if let (Some(description), Some(id)) = (&self.description, &description_id) {
            let _ = write!(
                html,
                "<div id=\"{}\" class=\"cg-fieldset__description\">{}</div>",
                escape(id),
                description.to_markup()
            );
        }
        html.push_str("<div class=\"cg-fieldset__content\">");
        html.push_str(self.children.as_str());
        html.push_str("</div></fieldset>");
    }
}
