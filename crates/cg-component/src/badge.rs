use crate::Component;
use crate::html::Content;
use crate::icon::{Icon, IconInput};
use crate::node::{NodeParts, node_builders};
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
    node: NodeParts,
}

node_builders!(Badge, node);

impl Badge {
    #[must_use]
    pub fn new(label: impl Into<Content>) -> Self {
        Self {
            label: label.into(),
            color: Color::Neutral,
            size: Size::Md,
            icon: None,
            rounded: true,
            node: NodeParts::default(),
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
}

impl Component for Badge {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let color = format!("cg-badge--{}", self.color);
        let size = format!("cg-badge--{}", self.size);
        let rounded = if self.rounded { "cg-badge--rounded" } else { "" };

        html.push_str("<span");
        html.push_str(&self.node.render(&["cg-badge", &color, &size, rounded]));
        html.push_str(" data-component=\"badge\">");

        if let Some(icon) = &self.icon {
            icon.write_html(html);
        }

        html.push_str("<span class=\"cg-badge__label\">");
        html.push_str(&self.label.to_markup());
        html.push_str("</span></span>");
    }
}
