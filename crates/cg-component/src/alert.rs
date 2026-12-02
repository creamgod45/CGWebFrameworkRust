use std::fmt::Write;

use crate::Component;
use crate::actions::{ActionComponent, Actions};
use crate::attributes::{AttributeValue, Attributes};
use crate::button::validate_state_key;
use crate::card::present;
use crate::html::{Content, escape, xxh128};
use crate::icon::Icon;
use crate::options::FeedbackType;
use crate::runtime::{Allow, render_object};

/// An inline feedback message, rendering like `Alert/AlertView.blade.php`.
///
/// ```
/// use cg_component::{Alert, Component, FeedbackType};
///
/// let html = Alert::new("Saved.").kind(FeedbackType::Success).render();
/// assert!(html.as_str().contains(r#"role="status""#));
/// ```
#[derive(Clone, Debug)]
pub struct Alert {
    message: Content,
    title: Option<Content>,
    kind: FeedbackType,
    icon: IconChoice,
    actions: Actions,
    dismissible: bool,
    close_label: String,
    visibility_key: String,
    key: String,
    attributes: Attributes,
}

#[derive(Clone, Debug)]
enum IconChoice {
    Auto,
    Custom(Icon),
    None,
}

impl Alert {
    #[must_use]
    pub fn new(message: impl Into<Content>) -> Self {
        Self {
            message: message.into(),
            title: None,
            kind: FeedbackType::Info,
            icon: IconChoice::Auto,
            actions: Actions::default(),
            dismissible: false,
            close_label: "關閉通知".to_owned(),
            visibility_key: "visible".to_owned(),
            key: format!("alert-{}", crate::html::next_instance()),
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<Content>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The severity, as PHP's `type()`. `danger` is announced assertively (`role="alert"`).
    #[must_use]
    pub const fn kind(mut self, kind: FeedbackType) -> Self {
        self.kind = kind;
        self
    }

    #[must_use]
    pub const fn success(self) -> Self {
        self.kind(FeedbackType::Success)
    }

    #[must_use]
    pub const fn info(self) -> Self {
        self.kind(FeedbackType::Info)
    }

    #[must_use]
    pub const fn warning(self) -> Self {
        self.kind(FeedbackType::Warning)
    }

    #[must_use]
    pub const fn danger(self) -> Self {
        self.kind(FeedbackType::Danger)
    }

    /// Replaces the icon chosen from the type (PHP renders it at the default `md` size).
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = IconChoice::Custom(icon);
        self
    }

    #[must_use]
    pub fn without_icon(mut self) -> Self {
        self.icon = IconChoice::None;
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl ActionComponent) -> Self {
        self.actions = self.actions.push(action);
        self
    }

    #[must_use]
    pub fn actions(mut self, actions: Actions) -> Self {
        self.actions = actions;
        self
    }

    /// Adds a close button that hides the alert through client state.
    ///
    /// # Panics
    ///
    /// Panics when the label is blank.
    #[must_use]
    pub fn dismissible(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Alert close label 不可為空。");
        self.dismissible = true;
        self.close_label = label;
        self
    }

    /// The client state key that controls visibility (default `visible`).
    ///
    /// # Panics
    ///
    /// Panics when the key isn't a valid state key.
    #[must_use]
    pub fn visibility_state(mut self, key: impl Into<String>) -> Self {
        let key = key.into();
        assert!(
            !key.starts_with('@') && validate_state_key(&key).is_ok(),
            "Alert visibility state key 不合法 [{key}]。"
        );
        self.visibility_key = key;
        self
    }

    /// Seeds a dismissible alert's state scope. Without one each instance gets its own seed, as
    /// PHP's object id; give a key when the scope must stay the same across requests.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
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

    fn resolved_icon(&self) -> Option<Icon> {
        match &self.icon {
            IconChoice::None => None,
            IconChoice::Custom(icon) => Some(icon.clone()),
            IconChoice::Auto => Some(Icon::new(match self.kind {
                FeedbackType::Success => "check",
                FeedbackType::Info => "info",
                FeedbackType::Warning => "warning",
                FeedbackType::Danger => "x",
            })),
        }
    }

    fn state_scope(&self) -> String {
        format!("alert-{}", &xxh128(&self.key)[..12])
    }
}

impl Component for Alert {
    fn write_html(&self, html: &mut String) {
        let (role, live) = if self.kind == FeedbackType::Danger {
            ("alert", "assertive")
        } else {
            ("status", "polite")
        };
        let visibility = escape(&self.visibility_key);

        let mut attributes = self.attributes.clone();
        if self.dismissible {
            attributes.set("data-state-init", format!("{}=true", self.visibility_key));
        }

        let kind = format!("cg-feedback--{}", self.kind);
        html.push_str("<div");
        html.push_str(&attributes.render(&["cg-feedback", "cg-alert", &kind]));
        let _ = write!(
            html,
            " data-component=\"alert\" role=\"{role}\" aria-live=\"{live}\" aria-atomic=\"true\""
        );
        if self.dismissible {
            let _ = write!(html, " data-state-show=\"{visibility}\"");
            let scope = render_object(&self.state_scope(), &[Allow::StateRead, Allow::StateWrite]);
            html.push_str(&scope.render(&[]));
        }
        html.push('>');

        if let Some(icon) = self.resolved_icon() {
            html.push_str("<span class=\"cg-feedback__icon\">");
            icon.write_html(html);
            html.push_str("</span>");
        }

        html.push_str("<div class=\"cg-feedback__body\">");
        if let Some(title) = present(self.title.as_ref()) {
            let _ = write!(html, "<p class=\"cg-feedback__title\">{}</p>", title.to_markup());
        }
        let _ = write!(
            html,
            "<div class=\"cg-feedback__message\">{}</div>",
            self.message.to_markup()
        );
        if !self.actions.is_empty() {
            html.push_str("<div class=\"cg-feedback__actions\">");
            self.actions.write_html(html);
            html.push_str("</div>");
        }
        html.push_str("</div>");

        if self.dismissible {
            let _ = write!(
                html,
                "<button type=\"button\" class=\"cg-feedback__close\" data-state-set=\"{visibility}=false\" aria-label=\"{}\">×</button>",
                escape(&self.close_label)
            );
        }

        html.push_str("</div>");
    }
}
