use crate::Component;
use crate::button::Button;
use crate::children::Children;
use crate::node::{NodeParts, node_builders};

/// A component that may sit in an [`Actions`] group (PHP's `ActionComponent` contract).
pub trait ActionComponent: Component {}

impl ActionComponent for Button {}
impl ActionComponent for crate::link::Link {}

/// A row of actions, rendering like the PHP `Actions` schema
/// (`<div class="cg-schema cg-schema--actions" role="group" data-schema="actions">`).
#[derive(Clone, Debug, Default)]
pub struct Actions {
    children: Children,
    node: NodeParts,
}

node_builders!(Actions, node);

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
}

impl Component for Actions {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        html.push_str("<div");
        html.push_str(&self.node.render(&["cg-schema", "cg-schema--actions"]));
        html.push_str(" role=\"group\" data-schema=\"actions\">");
        html.push_str(self.children.as_str());
        html.push_str("</div>");
    }
}

/// Attached buttons in one group (PHP `ButtonGroup`, itself an action component).
#[derive(Clone, Debug)]
pub struct ButtonGroup {
    children: Children,
    vertical: bool,
    attached: bool,
    label: Option<String>,
    node: NodeParts,
}

node_builders!(ButtonGroup, node);

impl ActionComponent for ButtonGroup {}

impl Default for ButtonGroup {
    fn default() -> Self {
        Self {
            children: Children::default(),
            vertical: false,
            attached: true,
            label: None,
            node: NodeParts::default(),
        }
    }
}

impl ButtonGroup {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn push(mut self, action: impl ActionComponent) -> Self {
        self.children.push(&action);
        self
    }

    /// # Panics
    ///
    /// Panics unless `horizontal` or `vertical`.
    #[must_use]
    pub fn orientation(mut self, orientation: &str) -> Self {
        self.vertical = match orientation {
            "horizontal" => false,
            "vertical" => true,
            _ => panic!("ButtonGroup orientation 只接受 horizontal 或 vertical。"),
        };
        self
    }

    #[must_use]
    pub const fn attached(mut self, attached: bool) -> Self {
        self.attached = attached;
        self
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Component for ButtonGroup {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let orientation = if self.vertical {
            "cg-button-group--vertical"
        } else {
            "cg-button-group--horizontal"
        };
        let mut classes = vec!["cg-button-group", orientation];
        if self.attached {
            classes.push("cg-button-group--attached");
        }
        html.push_str("<div");
        html.push_str(&self.node.attributes.render(&classes));
        html.push_str(" data-component=\"button-group\" role=\"group\"");
        if let Some(label) = &self.label {
            html.push_str(" aria-label=\"");
            html.push_str(&crate::html::escape(label));
            html.push('"');
        }
        html.push_str(&self.node.interaction_html());
        html.push('>');
        html.push_str(self.children.as_str());
        html.push_str("</div>");
    }
}
