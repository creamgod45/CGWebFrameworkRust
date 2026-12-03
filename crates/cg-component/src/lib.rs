//! CG components for Laravel for Rust.
//!
//! Each component is a builder that renders its own HTML, matching the markup of the PHP
//! `cg-component` package (`app/Component/<Name>/<Name>View.blade.php`), so the same
//! `components.css` and JavaScript work on both stacks. Use them from Rust:
//!
//! ```
//! use cg_component::{Badge, Color, Component};
//!
//! let badge = Badge::new("Draft").color(Color::Warning).render();
//! assert!(badge.as_str().contains(r#"<span class="cg-badge__label">Draft</span>"#));
//! ```
//!
//! or from templates, after [`register`]ing the template functions:
//!
//! ```jinja
//! {{ cg_badge("Draft", color="warning") }}
//! {{ cg_button("Save", icon="check", type="submit") }}
//! ```

mod action;
mod actions;
mod alert;
mod attributes;
mod badge;
mod button;
mod card;
pub mod chart;
mod children;
mod choice;
mod content;
mod field;
mod field_set;
mod html;
mod icon;
pub mod jinja;
mod link;
mod modal;
mod node;
mod options;
mod pagination;
pub mod php;
mod progress_bar;
pub mod query;
pub mod runtime;
pub mod safe_url;
mod select;
mod stack;
mod structure;
pub mod table;
mod text_input;

use laravel::view::Html;

pub use actions::{ActionComponent, Actions, ButtonGroup};
pub use alert::Alert;
pub use attributes::{AttributeValue, Attributes};
pub use badge::Badge;
pub use button::{Button, ButtonValue};
pub use card::{Card, CardLinker};
pub use chart::{Chart, ChartSeries, GanttTask};
pub use children::Children;
pub use choice::{Checkbox, Toggle};
pub use content::{
    Accordion, AccordionItem, BreadcrumbItem, Breadcrumbs, Footer, Header, Heading, Hero, Image, Navigation,
    NavigationItem, Quote,
};
pub use field::Label;
pub use field_set::FieldSet;
pub use html::{Content, escape};
pub use icon::{Icon, IconDefinition, IconInput};
pub use jinja::register;
pub use link::Link;
pub use modal::Modal;
pub use node::{LinkerCall, NodeParts};
pub use options::{
    Align, Breakpoint, ButtonType, CardColor, CellAlign, CellInputType, Color, Direction, FeedbackType, FiltersLayout,
    Gap, IconPosition, IconSize, ImageSize, InputType, Justify, LinkTarget, MaxHeight, ModalVariant, PaginationMode,
    ProgressColor, Size, ToggleColor, Variant,
};
pub use pagination::{Pagination, Paginator};
pub use progress_bar::{ProgressBar, ProgressIndicator};
pub use select::{SegmentedControl, Select};
pub use stack::Stack;
pub use structure::{Cluster, Page, Schema};
pub use text_input::{TextArea, TextInput};

/// A component that writes its own markup.
pub trait Component {
    /// Appends the component's markup to `html`, whether or not it is visible.
    fn write_markup(&self, html: &mut String);

    /// `false` after `.visible(false)` / `.hidden(true)`: the component renders nothing.
    fn is_visible(&self) -> bool {
        true
    }

    /// Appends the component's HTML to `html`, or nothing when it is hidden (PHP `toHtml()`).
    fn write_html(&self, html: &mut String) {
        if self.is_visible() {
            self.write_markup(html);
        }
    }

    /// The component's HTML, ready for a response, `View::with_html`, or another component.
    fn render(&self) -> Html {
        let mut html = String::new();
        self.write_html(&mut html);
        Html::raw(html)
    }
}
