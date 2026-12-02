use std::fmt::Write;

use crate::Component;
use crate::actions::{ActionComponent, Actions};
use crate::attributes::{AttributeValue, Attributes};
use crate::children::Children;
use crate::html::{Content, escape};
use crate::options::CardColor;
use crate::runtime::linker::{Args, LinkerComponent, LinkerContext, LinkerMount, LinkerResponse};
use crate::runtime::{Allow, render_object};
use crate::safe_url;

/// A titled surface with body content and actions, rendering like `Card/CardView.blade.php`.
///
/// ```
/// use cg_component::{Badge, Button, Card, Component};
///
/// let html = Card::new("Billing")
///     .description("Invoices and payment methods")
///     .push(Badge::new("Paid"))
///     .action(Button::new("Open"))
///     .render();
/// assert!(html.as_str().contains(r#"<h3 class="cg-card__title">Billing</h3>"#));
/// ```
#[derive(Clone, Debug)]
pub struct Card {
    title: Option<Content>,
    description: Option<Content>,
    url: Option<String>,
    image: Option<String>,
    color: CardColor,
    heading_level: u8,
    collapsible: bool,
    collapsed: bool,
    linker: Option<Attributes>,
    key: Option<String>,
    body: Children,
    actions: Actions,
    attributes: Attributes,
}

impl Card {
    #[must_use]
    pub fn new(title: impl Into<Content>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::untitled()
        }
    }

    #[must_use]
    pub fn untitled() -> Self {
        Self {
            title: None,
            description: None,
            url: None,
            image: None,
            color: CardColor::Default,
            heading_level: 3,
            collapsible: false,
            collapsed: false,
            linker: None,
            key: None,
            body: Children::default(),
            actions: Actions::default(),
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<Content>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Links the title.
    ///
    /// # Panics
    ///
    /// Panics unless the URL is relative or `http`, `https`, `mailto` or `tel`.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        let url = url.into();
        assert!(
            safe_url::link(&url),
            "Card url 只接受相對網址或 http、https、mailto、tel。"
        );
        self.url = Some(url);
        self
    }

    /// # Panics
    ///
    /// Panics unless the URL is relative, `http` or `https`.
    #[must_use]
    pub fn image(mut self, image: impl Into<String>) -> Self {
        let image = image.into();
        assert!(
            safe_url::http(&image),
            "Card image 只接受安全的相對、http 或 https 網址。"
        );
        self.image = Some(image);
        self
    }

    #[must_use]
    pub const fn color(mut self, color: CardColor) -> Self {
        self.color = color;
        self
    }

    /// # Panics
    ///
    /// Panics unless the level is between 2 and 6.
    #[must_use]
    pub fn heading_level(mut self, level: u8) -> Self {
        assert!((2..=6).contains(&level), "Card headingLevel 必須介於 2 到 6。");
        self.heading_level = level;
        self
    }

    /// Appends body content: a component, `Html`, or text (escaped).
    #[must_use]
    pub fn push(mut self, child: impl Component) -> Self {
        self.body.push(&child);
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

    /// Expands and collapses in the browser through client state; no request is made.
    #[must_use]
    pub fn collapsible(mut self, collapsible: bool, collapsed: bool) -> Self {
        self.collapsible = collapsible;
        self.collapsed = collapsed;
        self.linker = None;
        self
    }

    /// Keeps the collapsed state on the server through [`CardLinker`]; use it only when the
    /// server must guard or remember the state. `mount` comes from [`CardLinker::mount`].
    ///
    /// ```ignore
    /// let mount = CardLinker::mount(&user, false).await?;
    /// let card = Card::new("Billing").server_collapsible(false, &mount);
    /// ```
    #[must_use]
    pub fn server_collapsible(mut self, collapsed: bool, mount: &LinkerMount) -> Self {
        self.collapsible = true;
        self.collapsed = collapsed;
        self.linker = Some(mount.attributes.clone());
        self
    }

    /// `data-component-key`; a collapsible card also uses it as its state scope. Without one, a
    /// collapsible card derives it from the title, as in PHP.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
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

    fn resolved_key(&self) -> Option<String> {
        if self.key.is_some() || !self.collapsible {
            return self.key.clone();
        }

        let seed = self.title.as_ref().map(Content::as_source).unwrap_or_default();
        Some(format!("card-{}", &crate::html::xxh128(seed)[..10]))
    }
}

impl Component for Card {
    fn write_html(&self, html: &mut String) {
        let key = self.resolved_key();
        let mut attributes = self.attributes.clone();
        if self.collapsible {
            attributes.set("data-state-init", format!("collapsed={}", self.collapsed));
        }

        let color = format!("cg-card--{}", self.color);
        html.push_str("<article");
        html.push_str(&attributes.render(&["cg-card", &color]));
        html.push_str(" data-component=\"card\"");
        if let Some(key) = &key {
            let _ = write!(html, " data-component-key=\"{}\"", escape(key));
        }
        if let (true, Some(key)) = (self.collapsible, &key) {
            html.push_str(&render_object(key, &[Allow::StateRead, Allow::StateWrite]).render(&[]));
        }
        if let Some(linker) = &self.linker {
            html.push_str(&linker.render(&[]));
        }
        html.push('>');

        if let Some(image) = &self.image {
            let _ = write!(
                html,
                "<img class=\"cg-card__image\" src=\"{}\" alt=\"\" loading=\"lazy\">",
                escape(image)
            );
        }

        html.push_str("<div class=\"cg-card__header\"><div class=\"cg-card__heading\">");
        if let Some(title) = present(self.title.as_ref()) {
            let level = self.heading_level;
            let _ = write!(html, "<h{level} class=\"cg-card__title\">");
            match &self.url {
                Some(url) => {
                    let _ = write!(html, "<a href=\"{}\">{}</a>", escape(url), title.to_markup());
                }
                None => html.push_str(&title.to_markup()),
            }
            let _ = write!(html, "</h{level}>");
        }
        if let Some(description) = present(self.description.as_ref()) {
            let _ = write!(
                html,
                "<div class=\"cg-card__description\">{}</div>",
                description.to_markup()
            );
        }
        html.push_str("</div>");

        if self.collapsible {
            let trigger = if self.linker.is_some() {
                "data-linker-call=\"toggle\""
            } else {
                "data-state-toggle=\"collapsed\""
            };
            let _ = write!(
                html,
                "<button type=\"button\" class=\"cg-card__toggle\" {trigger} aria-label=\"切換內容\">⌄</button>"
            );
        }
        html.push_str("</div>");

        html.push_str("<div class=\"cg-card__content\"");
        if self.collapsible {
            html.push_str(" data-state-show=\"!collapsed\"");
        }
        html.push('>');
        html.push_str(self.body.as_str());
        html.push_str("</div>");

        if !self.actions.is_empty() {
            html.push_str("<footer class=\"cg-card__actions\">");
            self.actions.write_html(html);
            html.push_str("</footer>");
        }

        html.push_str("</article>");
    }
}

/// Blade's `$value !== null && $value !== ''`.
pub(crate) fn present(content: Option<&Content>) -> Option<&Content> {
    content.filter(|content| content.as_text() != Some(""))
}

/// The server side of [`Card::server_collapsible`] (PHP `CardLinker`). Register it once with
/// `cg_component::runtime::linker::register::<CardLinker>()`.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CardLinker {
    pub collapsed: bool,
}

impl CardLinker {
    /// Mounts a stateful instance for `user`, starting `collapsed` or expanded.
    ///
    /// # Errors
    ///
    /// Fails when `CardLinker` isn't registered or the cache fails.
    pub async fn mount<U: laravel::auth::Authenticatable>(user: &U, collapsed: bool) -> laravel::Result<LinkerMount> {
        let mut params = Args::new();
        params.insert("collapsed".to_owned(), collapsed.into());
        crate::runtime::linker::mount::<Self, U>(user, params).await
    }
}

impl LinkerComponent for CardLinker {
    const ALIAS: &'static str = "card";
    const METHODS: &'static [&'static str] = &["toggle"];

    async fn mount(&mut self, _: &LinkerContext, params: &Args) -> laravel::Result<()> {
        self.collapsed = params
            .get("collapsed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        Ok(())
    }

    async fn call(&mut self, _: &LinkerContext, _method: &str, _: Args) -> laravel::Result<LinkerResponse> {
        self.collapsed = !self.collapsed;
        Ok(LinkerResponse::ok().data("collapsed", self.collapsed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The futures here never wait on I/O, so polling once with a no-op waker finishes them.
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        match std::pin::pin!(future).poll(&mut context) {
            std::task::Poll::Ready(output) => output,
            std::task::Poll::Pending => panic!("future waited on I/O"),
        }
    }

    fn mount() -> LinkerMount {
        let mut attributes = Attributes::default();
        attributes.set("data-linker", "card");
        attributes.set("data-linker-instance", "i-1");
        LinkerMount { attributes }
    }

    #[test]
    fn a_server_collapsible_card_toggles_through_its_linker() {
        let html = Card::new("Billing").server_collapsible(true, &mount()).render();
        let html = html.as_str();

        assert!(
            html.contains(r#"data-linker="card" data-linker-instance="i-1""#),
            "{html}"
        );
        assert!(html.contains(r#"data-linker-call="toggle""#));
        assert!(!html.contains("data-state-toggle"));
        assert!(html.contains(r#"data-state-init="collapsed=true""#));
    }

    #[test]
    fn the_linker_flips_the_stored_state() {
        let context = LinkerContext {
            user: "1".to_owned(),
            alias: "card",
            instance: Some("i-1".to_owned()),
            referer: None,
        };
        let mut linker = CardLinker::default();
        let mut params = Args::new();
        params.insert("collapsed".to_owned(), true.into());

        block_on(async {
            linker.mount(&context, &params).await.unwrap();
            let response = linker.call(&context, "toggle", Args::new()).await.unwrap();

            assert!(!linker.collapsed);
            assert_eq!(response.to_json()["data"]["collapsed"], false);
        });
    }
}
