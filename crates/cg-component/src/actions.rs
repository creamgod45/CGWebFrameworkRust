use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::button::Button;
use crate::children::Children;

/// A component that may sit in an [`Actions`] group (PHP's `ActionComponent` contract).
pub trait ActionComponent: Component {}

impl ActionComponent for Button {}
impl ActionComponent for crate::link::Link {}

/// A row of actions, rendering like the PHP `Actions` schema
/// (`<div class="cg-schema cg-schema--actions" role="group" data-schema="actions">`).
#[derive(Clone, Debug, Default)]
pub struct Actions {
    children: Children,
    attributes: Attributes,
}

impl Actions {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn push(mut self, action: impl ActionComponent) -> Self {
        self.children.push(&action);
        self
    }

    pub(crate) fn children_markup(&self) -> &str {
        self.children.as_str()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.children.is_empty()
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

impl Component for Actions {
    fn write_html(&self, html: &mut String) {
        html.push_str("<div");
        html.push_str(&self.attributes.render(&["cg-schema", "cg-schema--actions"]));
        html.push_str(" role=\"group\" data-schema=\"actions\">");
        html.push_str(self.children.as_str());
        html.push_str("</div>");
    }
}
