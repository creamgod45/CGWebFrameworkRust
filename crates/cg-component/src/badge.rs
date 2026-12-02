use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::html::Content;
use crate::icon::{Icon, IconInput};
use crate::options::{Color, Size};

/// A short status label, rendering like `Badge/BadgeView.blade.php`.
///
/// ```
/// use cg_component::{Badge, Color, Component};
///
/// let html = Badge::new("Paid").color(Color::Success).render();
/// assert!(html.as_str().contains("cg-badge--success"));
/// ```
#[derive(Clone, Debug)]
pub struct Badge {
    label: Content,
    color: Color,
    size: Size,
    icon: Option<Icon>,
    rounded: bool,
    attributes: Attributes,
}

impl Badge {
    #[must_use]
    pub fn new(label: impl Into<Content>) -> Self {
        Self {
            label: label.into(),
            color: Color::Neutral,
            size: Size::Md,
            icon: None,
            rounded: true,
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

    /// A registered icon name (rendered small, as in PHP) or a configured [`Icon`].
    #[must_use]
    pub fn icon(mut self, icon: impl Into<IconInput>) -> Self {
        self.icon = Some(icon.into().into_icon());
        self
    }

    #[must_use]
    pub const fn rounded(mut self, rounded: bool) -> Self {
        self.rounded = rounded;
        self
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
}

impl Component for Badge {
    fn write_html(&self, html: &mut String) {
        let color = format!("cg-badge--{}", self.color);
        let size = format!("cg-badge--{}", self.size);
        let rounded = if self.rounded { "cg-badge--rounded" } else { "" };

        html.push_str("<span");
        html.push_str(&self.attributes.render(&["cg-badge", &color, &size, rounded]));
        html.push_str(" data-component=\"badge\">");

        if let Some(icon) = &self.icon {
            icon.write_html(html);
        }

        html.push_str("<span class=\"cg-badge__label\">");
        html.push_str(&self.label.to_markup());
        html.push_str("</span></span>");
    }
}
