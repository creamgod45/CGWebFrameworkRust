use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::children::Children;
use crate::options::{Align, Direction, Gap, Justify};

/// A flex layout of components, rendering like `Stack/StackView.blade.php`.
///
/// ```
/// use cg_component::{Badge, Component, Direction, Stack};
///
/// let html = Stack::new().direction(Direction::Row).wrap(true).push(Badge::new("A")).render();
/// assert!(html.as_str().contains("cg-stack--row"));
/// ```
#[derive(Clone, Debug)]
pub struct Stack {
    children: Children,
    direction: Direction,
    gap: Gap,
    align: Align,
    justify: Justify,
    wrap: bool,
    attributes: Attributes,
}

impl Default for Stack {
    fn default() -> Self {
        Self::new()
    }
}

impl Stack {
    #[must_use]
    pub fn new() -> Self {
        Self {
            children: Children::default(),
            direction: Direction::Column,
            gap: Gap::Md,
            align: Align::Stretch,
            justify: Justify::Start,
            wrap: false,
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, child: impl Component) -> Self {
        self.children.push(&child);
        self
    }

    #[must_use]
    pub const fn direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    #[must_use]
    pub const fn gap(mut self, gap: Gap) -> Self {
        self.gap = gap;
        self
    }

    #[must_use]
    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn justify(mut self, justify: Justify) -> Self {
        self.justify = justify;
        self
    }

    #[must_use]
    pub const fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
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

impl Component for Stack {
    fn write_html(&self, html: &mut String) {
        let direction = format!("cg-stack--{}", self.direction);
        let gap = format!("cg-stack--gap-{}", self.gap);
        let align = format!("cg-stack--align-{}", self.align);
        let justify = format!("cg-stack--justify-{}", self.justify);
        let wrap = if self.wrap { "cg-stack--wrap" } else { "" };

        html.push_str("<div");
        html.push_str(
            &self
                .attributes
                .render(&["cg-stack", &direction, &gap, &align, &justify, wrap]),
        );
        html.push_str(" data-component=\"stack\">");
        html.push_str(self.children.as_str());
        html.push_str("</div>");
    }
}
