use std::fmt::Write;

use crate::Component;
use crate::action::{ActionParts, action_builders};
use crate::attributes::AttributeValue;
use crate::html::{Content, escape};
use crate::options::LinkTarget;
use crate::safe_url;

/// An `<a>` action, rendering like `Link/LinkView.blade.php`. A disabled link renders as a
/// `<span role="link" aria-disabled="true">` without its interactions, as in PHP.
///
/// ```
/// use cg_component::{Component, Link, Variant};
///
/// let html = Link::new("Docs", "/docs").variant(Variant::Ghost).new_tab(true).render();
/// assert!(html.as_str().contains(r#"rel="noopener noreferrer""#));
/// ```
#[derive(Clone, Debug)]
pub struct Link {
    parts: ActionParts,
    url: String,
    target: LinkTarget,
    rel: Vec<String>,
    download: Option<AttributeValue>,
}

action_builders!(Link);

impl Link {
    /// # Panics
    ///
    /// Panics unless the URL is relative or `http`, `https`, `mailto` or `tel`.
    #[must_use]
    pub fn new(label: impl Into<Content>, url: impl Into<String>) -> Self {
        let url = url.into();
        assert!(
            safe_url::link(&url),
            "Link url 只接受安全的相對、http、https、mailto 或 tel 網址。"
        );

        Self {
            parts: ActionParts::new(label.into()),
            url,
            target: LinkTarget::SelfFrame,
            rel: Vec::new(),
            download: None,
        }
    }

    #[must_use]
    pub const fn target(mut self, target: LinkTarget) -> Self {
        self.target = target;
        self
    }

    #[must_use]
    pub const fn new_tab(mut self, new_tab: bool) -> Self {
        self.target = if new_tab {
            LinkTarget::Blank
        } else {
            LinkTarget::SelfFrame
        };
        self
    }

    /// Adds space-separated `rel` tokens.
    ///
    /// # Panics
    ///
    /// Panics on a token outside `^[a-z][a-z0-9-]*$`.
    #[must_use]
    pub fn rel(mut self, relations: &str) -> Self {
        for relation in relations.split_whitespace() {
            let mut chars = relation.chars();
            let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            assert!(valid, "Link rel token 不合法 [{relation}]。");
            if !self.rel.iter().any(|existing| existing == relation) {
                self.rel.push(relation.to_owned());
            }
        }
        self
    }

    /// `download=""`, or `download="<filename>"` with a name.
    #[must_use]
    pub fn download(mut self, filename: Option<&str>) -> Self {
        self.download = Some(filename.map_or(AttributeValue::Flag(true), AttributeValue::from));
        self
    }

    fn resolved_rel(&self) -> String {
        let mut rel = self.rel.clone();
        if self.target == LinkTarget::Blank {
            for token in ["noopener", "noreferrer"] {
                if !rel.iter().any(|existing| existing == token) {
                    rel.push(token.to_owned());
                }
            }
        }
        rel.join(" ")
    }

    /// # Errors
    ///
    /// Returns the PHP version's message for the broken rule.
    pub fn validate(&self) -> Result<(), String> {
        self.parts.validate()
    }
}

impl Component for Link {
    fn is_visible(&self) -> bool {
        self.parts.node.visible
    }

    /// # Panics
    ///
    /// Panics when [`validate`](Link::validate) fails, as the PHP view throws.
    fn write_markup(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }

        let mut classes = self.parts.classes("cg-link");
        if self.parts.disabled {
            classes.push("is-disabled".to_owned());
        }
        let classes: Vec<&str> = classes.iter().map(String::as_str).collect();

        if self.parts.disabled {
            let mut attributes = self.parts.node.attributes.clone();
            for interaction in ["data-linker-bind", "data-state-set", "data-state-toggle"] {
                attributes.remove(interaction);
            }
            html.push_str("<span");
            html.push_str(&attributes.render(&classes));
            html.push_str(" data-component=\"link\" role=\"link\" aria-disabled=\"true\" tabindex=\"-1\"");
            self.parts.write_accessible_label(html);
            html.push('>');
            self.parts.write_content(html);
            html.push_str("</span>");
            return;
        }

        let mut attributes = self.parts.node.attributes.clone();
        if let Some(download) = &self.download
            && attributes.get("download").is_none()
        {
            attributes.set("download", download.clone());
        }

        html.push_str("<a");
        html.push_str(&self.parts.node.render_with(&attributes, &classes));
        let _ = write!(
            html,
            " data-component=\"link\" href=\"{}\" target=\"{}\"",
            escape(&self.url),
            self.target
        );
        let rel = self.resolved_rel();
        if !rel.is_empty() {
            let _ = write!(html, " rel=\"{}\"", escape(&rel));
        }
        self.parts.write_accessible_label(html);
        html.push('>');
        self.parts.write_content(html);
        html.push_str("</a>");
    }
}
