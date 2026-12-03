use laravel::view::Html;

use crate::Component;
use crate::html::Content;

/// Rendered child markup, like PHP's `NodeCollection::toHtml()`: components write their own
/// HTML, plain text is escaped. Children render when they're added, so a container stays `Clone`
/// without knowing its children's types.
#[derive(Clone, Debug, Default)]
pub struct Children {
    markup: String,
    count: usize,
}

impl Children {
    /// Replaces the children with `children` (PHP `components([...])`). Mixed types go in as
    /// `Box<dyn Component>`.
    pub fn replace<C: Component>(&mut self, children: impl IntoIterator<Item = C>) {
        *self = Self::default();
        for child in children {
            self.push(&child);
        }
    }

    pub fn push(&mut self, child: &impl Component) {
        child.write_html(&mut self.markup);
        self.count += 1;
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.markup
    }
}

impl Component for Html {
    fn write_markup(&self, html: &mut String) {
        html.push_str(self.as_str());
    }
}

impl Component for Content {
    fn write_markup(&self, html: &mut String) {
        html.push_str(&self.to_markup());
    }
}

impl Component for Children {
    fn write_markup(&self, html: &mut String) {
        html.push_str(&self.markup);
    }
}

impl<T: Component + ?Sized> Component for Box<T> {
    fn write_markup(&self, html: &mut String) {
        (**self).write_markup(html);
    }

    fn is_visible(&self) -> bool {
        (**self).is_visible()
    }
}

impl<T: Component + ?Sized> Component for &T {
    fn write_markup(&self, html: &mut String) {
        (**self).write_markup(html);
    }

    fn is_visible(&self) -> bool {
        (**self).is_visible()
    }
}
