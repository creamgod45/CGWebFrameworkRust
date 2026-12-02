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

mod attributes;
mod badge;
mod button;
mod html;
mod icon;
pub mod jinja;
mod options;
pub mod runtime;

use laravel::view::Html;

pub use attributes::{AttributeValue, Attributes};
pub use badge::Badge;
pub use button::{Button, ButtonValue};
pub use html::{Content, escape};
pub use icon::{Icon, IconDefinition, IconInput};
pub use jinja::register;
pub use options::{ButtonType, Color, IconPosition, IconSize, Size, Variant};

/// A component that writes its own markup.
pub trait Component {
    /// Appends the component's HTML to `html`.
    fn write_html(&self, html: &mut String);

    /// The component's HTML, ready for a response, `View::with_html`, or another component.
    fn render(&self) -> Html {
        let mut html = String::new();
        self.write_html(&mut html);
        Html::raw(html)
    }
}
