use std::fmt::Write;

use crate::Component;
use crate::actions::{ActionComponent, Actions};
use crate::button::Button;
use crate::children::Children;
use crate::field::filled;
use crate::html::{Content, escape, laravel_slug};
use crate::node::{NodeParts, node_builders};
use crate::options::{Color, ModalVariant, Size, Variant};

/// A dialog opened and closed through client state, rendering like `Modal/ModalView.blade.php`
/// (with PHP `ModalAttributes::modal`). Open it with [`Modal::open_button`] or any action's
/// `opens_modal(name)`.
///
/// ```
/// use cg_component::{Component, Modal};
///
/// let modal = Modal::new("confirm").title("Delete project?").push(cg_component::Content::from("This cannot be undone."));
/// let opener = modal.open_button("Delete");
/// assert!(modal.render().as_str().contains(r#"data-modal="confirm""#));
/// assert!(opener.render().as_str().contains(r#"data-state-set="confirm=true""#));
/// ```
#[derive(Clone, Debug)]
pub struct Modal {
    name: String,
    title: Option<Content>,
    description: Option<String>,
    accessible_label: Option<String>,
    variant: ModalVariant,
    is_static: bool,
    focus: Option<String>,
    close_button: bool,
    body: Children,
    footer: Actions,
    node: NodeParts,
}

node_builders!(Modal, node);

impl Modal {
    /// `name` is the client state key that opens the modal.
    ///
    /// # Panics
    ///
    /// Panics when the name isn't `^[A-Za-z][A-Za-z0-9_.-]*$`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        let valid = name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        assert!(valid, "Modal name 不合法 [{name}]。");

        Self {
            name: name.to_owned(),
            title: None,
            description: None,
            accessible_label: None,
            variant: ModalVariant::Center,
            is_static: false,
            focus: None,
            close_button: true,
            body: Children::default(),
            footer: Actions::default(),
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<Content>) -> Self {
        self.title = Some(title.into());
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The accessible name when there is no title.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    #[must_use]
    pub const fn variant(mut self, variant: ModalVariant) -> Self {
        self.variant = variant;
        self
    }

    /// The backdrop and Escape don't close it (for submissions in progress, required steps).
    #[must_use]
    pub const fn is_static(mut self, is_static: bool) -> Self {
        self.is_static = is_static;
        self
    }

    /// A selector to focus on open; defaults to the first focusable element.
    #[must_use]
    pub fn autofocus(mut self, selector: impl Into<String>) -> Self {
        self.focus = Some(selector.into());
        self
    }

    #[must_use]
    pub const fn close_button(mut self, show: bool) -> Self {
        self.close_button = show;
        self
    }

    #[must_use]
    pub fn push(mut self, child: impl Component) -> Self {
        self.body.push(&child);
        self
    }

    /// Replaces the body with one piece of content (PHP `body($content)`).
    #[must_use]
    pub fn body(mut self, content: impl Component) -> Self {
        self.body = Children::default();
        self.body.push(&content);
        self
    }

    /// Replaces the body with several components (PHP `body([...])`). Mixed types go in as
    /// `Box<dyn Component>`.
    #[must_use]
    pub fn components<C: Component>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.body.replace(components);
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl ActionComponent) -> Self {
        self.footer = self.footer.push(action);
        self
    }

    #[must_use]
    pub fn footer(mut self, actions: Actions) -> Self {
        self.footer = actions;
        self
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// A button that opens this modal.
    #[must_use]
    pub fn open_button(&self, label: impl Into<Content>) -> Button {
        Button::new(label).opens_modal(&self.name)
    }

    #[must_use]
    pub fn body_id(&self) -> String {
        format!("cg-modal-body-{}", laravel_slug(&self.name))
    }

    /// # Errors
    ///
    /// Fails without a title or an accessible label, as PHP throws.
    pub fn validate(&self) -> Result<(), String> {
        if self.title_id().is_none() && !filled(self.accessible_label.as_deref()) {
            return Err("Modal 必須提供 title 或 accessible label。".to_owned());
        }
        Ok(())
    }

    fn title_id(&self) -> Option<String> {
        self.title
            .as_ref()
            .filter(|title| title.as_text().is_none_or(|text| !text.trim().is_empty()))
            .map(|_| format!("cg-modal-title-{}", laravel_slug(&self.name)))
    }
}

impl Component for Modal {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics when [`validate`](Modal::validate) fails.
    fn write_markup(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }

        let slug = laravel_slug(&self.name);
        let title_id = self.title_id();
        let description_id = filled(self.description.as_deref()).then(|| format!("cg-modal-description-{slug}"));

        let variant = format!("cg-modal--{}", self.variant);
        html.push_str("<div");
        html.push_str(&self.node.render(&["cg-modal", &variant]));
        let _ = write!(
            html,
            " data-component=\"modal\" data-modal=\"{}\" data-modal-variant=\"{}\"",
            escape(&self.name),
            self.variant
        );
        if self.is_static {
            html.push_str(" data-modal-static=\"\"");
        }
        if let Some(focus) = self.focus.as_deref().filter(|focus| !focus.is_empty()) {
            let _ = write!(html, " data-modal-focus=\"{}\"", escape(focus));
        }
        html.push_str(" role=\"dialog\" aria-modal=\"true\"");
        if let Some(id) = &title_id {
            let _ = write!(html, " aria-labelledby=\"{id}\"");
        }
        if let Some(id) = &description_id {
            let _ = write!(html, " aria-describedby=\"{id}\"");
        }
        html.push_str(" tabindex=\"-1\" hidden=\"\"");
        if title_id.is_none() {
            let label = self.accessible_label.as_deref().unwrap_or_default();
            let _ = write!(html, " aria-label=\"{}\"", escape(label));
        }
        html.push_str(
            "><div class=\"cg-modal-backdrop\" data-modal-dismiss></div><div class=\"cg-modal-panel\" tabindex=\"-1\"><header class=\"cg-modal-head\"><div class=\"cg-modal-heading\">",
        );

        if let (Some(id), Some(title)) = (&title_id, &self.title) {
            let _ = write!(
                html,
                "<h2 class=\"cg-modal-title\" id=\"{id}\">{}</h2>",
                title.to_markup()
            );
        }
        if let (Some(id), Some(description)) = (&description_id, &self.description) {
            let _ = write!(
                html,
                "<p class=\"cg-modal-description\" id=\"{id}\">{}</p>",
                escape(description)
            );
        }
        html.push_str("</div>");

        if self.close_button {
            Button::new("關閉")
                .icon("x")
                .icon_only(None)
                .size(Size::Sm)
                .color(Color::Neutral)
                .variant(Variant::Ghost)
                .class("cg-modal-close")
                .closes_modal(&self.name)
                .write_html(html);
        }

        let _ = write!(
            html,
            "</header><div class=\"cg-modal-body\" id=\"{}\">",
            escape(&self.body_id())
        );
        html.push_str(self.body.as_str());
        html.push_str("</div>");

        if !self.footer.is_empty() {
            // PHP renders the footer's components without the Actions wrapper.
            html.push_str("<footer class=\"cg-modal-foot\">");
            html.push_str(self.footer.children_markup());
            html.push_str("</footer>");
        }

        html.push_str("</div></div>");
    }
}
