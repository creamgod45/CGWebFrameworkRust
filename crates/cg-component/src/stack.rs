use crate::Component;
use crate::children::Children;
use crate::node::{NodeParts, node_builders};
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
    node: NodeParts,
}

node_builders!(Stack, node);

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
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, child: impl Component) -> Self {
        self.children.push(&child);
        self
    }

    /// Replaces the children (PHP `components([...])`). Mixed types go in as
    /// `Box<dyn Component>`.
    #[must_use]
    pub fn components<C: Component>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.children.replace(components);
        self
    }

    #[must_use]
    pub const fn get_components(&self) -> &Children {
        &self.children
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
}

impl Component for Stack {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let direction = format!("cg-stack--{}", self.direction);
        let gap = format!("cg-stack--gap-{}", self.gap);
        let align = format!("cg-stack--align-{}", self.align);
        let justify = format!("cg-stack--justify-{}", self.justify);
        let wrap = if self.wrap { "cg-stack--wrap" } else { "" };

        html.push_str("<div");
        html.push_str(
            &self
                .node
                .render(&["cg-stack", &direction, &gap, &align, &justify, wrap]),
        );
        html.push_str(" data-component=\"stack\">");
        html.push_str(self.children.as_str());
        html.push_str("</div>");
    }
}
