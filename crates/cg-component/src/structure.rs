//! The composition layers above components: PHP `Schema` (`Entries`, `Form`, `Actions`), `Page`
//! and `Cluster`. A schema holds components, a page holds schemas, a cluster holds pages and
//! renders a navigation plus the active page.
//!
//! ```
//! use cg_component::{Badge, Cluster, Component, Page, Schema};
//!
//! let html = Cluster::new("Docs")
//!     .page(Page::new("Overview").key("overview").url("/docs?page=overview")
//!         .schema(Schema::entries().push(Badge::new("New"))))
//!     .active_page("overview")
//!     .render();
//! assert!(html.as_str().contains(r#"aria-current="page""#));
//! ```

use std::fmt::Write;

use crate::Component;
use crate::children::Children;
use crate::html::{escape, laravel_slug};
use crate::node::{NodeParts, node_builders};
use crate::safe_url;

/// A group of components (PHP `Schema` subclasses): `entries`, `actions` or `form`.
#[derive(Clone, Debug)]
pub struct Schema {
    kind: &'static str,
    components: Children,
    method: &'static str,
    action: Option<String>,
    csrf: Option<String>,
    multipart: bool,
    novalidate: bool,
    node: NodeParts,
}

node_builders!(Schema, node);

impl Schema {
    fn of(kind: &'static str) -> Self {
        Self {
            kind,
            components: Children::default(),
            method: "POST",
            action: None,
            csrf: None,
            multipart: false,
            novalidate: false,
            node: NodeParts::default(),
        }
    }

    /// PHP `Entries::make()`.
    #[must_use]
    pub fn entries() -> Self {
        Self::of("entries")
    }

    /// PHP `Actions::make()` as a page schema.
    #[must_use]
    pub fn actions() -> Self {
        Self::of("actions")
    }

    /// PHP `Form::make()`. Pass the session token with [`csrf`](Self::csrf) for non-GET forms.
    #[must_use]
    pub fn form() -> Self {
        Self::of("form")
    }

    #[must_use]
    pub fn push(mut self, component: impl Component) -> Self {
        self.components.push(&component);
        self
    }

    #[must_use]
    pub fn components<C: Component>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.components.replace(components);
        self
    }

    /// # Panics
    ///
    /// Panics unless GET, POST, PUT, PATCH or DELETE.
    #[must_use]
    pub fn method(mut self, method: &str) -> Self {
        self.method = match method.to_ascii_uppercase().as_str() {
            "GET" => "GET",
            "POST" => "POST",
            "PUT" => "PUT",
            "PATCH" => "PATCH",
            "DELETE" => "DELETE",
            _ => panic!("Form method 只接受 GET、POST、PUT、PATCH 或 DELETE。"),
        };
        self
    }

    /// # Panics
    ///
    /// Panics unless a relative, `http` or `https` URL.
    #[must_use]
    pub fn action(mut self, action: &str) -> Self {
        assert!(
            safe_url::http(action),
            "Form action 只接受安全的相對、http 或 https 網址。"
        );
        self.action = Some(action.to_owned());
        self
    }

    /// The CSRF token to print (PHP `@csrf`); `None` turns it off (PHP `csrf(false)`).
    #[must_use]
    pub fn csrf(mut self, token: Option<&str>) -> Self {
        self.csrf = token.map(str::to_owned);
        self
    }

    #[must_use]
    pub const fn multipart(mut self, multipart: bool) -> Self {
        self.multipart = multipart;
        self
    }

    #[must_use]
    pub const fn novalidate(mut self, novalidate: bool) -> Self {
        self.novalidate = novalidate;
        self
    }
}

impl Component for Schema {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        if self.kind == "form" {
            let mut attributes = self.node.attributes.clone();
            for name in ["method", "action", "enctype", "novalidate"] {
                attributes.remove(name);
            }
            html.push_str("<form");
            html.push_str(&attributes.render(&["cg-schema", "cg-schema--form"]));
            let _ = write!(
                html,
                " method=\"{}\"",
                if self.method == "GET" { "GET" } else { "POST" }
            );
            if let Some(action) = &self.action {
                let _ = write!(html, " action=\"{}\"", escape(action));
            }
            if self.multipart {
                html.push_str(" enctype=\"multipart/form-data\"");
            }
            if self.novalidate {
                html.push_str(" novalidate");
            }
            html.push_str(&self.node.interaction_html());
            html.push('>');
            if let Some(token) = self.csrf.as_ref().filter(|_| self.method != "GET") {
                let _ = write!(
                    html,
                    "<input type=\"hidden\" name=\"_token\" value=\"{}\" autocomplete=\"off\">",
                    escape(token)
                );
            }
            if matches!(self.method, "PUT" | "PATCH" | "DELETE") {
                let _ = write!(
                    html,
                    "<input type=\"hidden\" name=\"_method\" value=\"{}\">",
                    self.method
                );
            }
            html.push_str(self.components.as_str());
            html.push_str("</form>");
            return;
        }

        let kind = format!("cg-schema--{}", self.kind);
        html.push('<');
        html.push_str("div");
        html.push_str(&self.node.attributes.render(&["cg-schema", &kind]));
        if self.kind == "actions" {
            html.push_str(" role=\"group\"");
        }
        let _ = write!(html, " data-schema=\"{}\"", self.kind);
        html.push_str(&self.node.interaction_html());
        html.push('>');
        html.push_str(self.components.as_str());
        html.push_str("</div>");
    }
}

/// A titled page of schemas (PHP `Page`).
#[derive(Clone, Debug)]
pub struct Page {
    title: String,
    slug: Option<String>,
    url: Option<String>,
    schemas: Children,
    node: NodeParts,
}

node_builders!(Page, node);

impl Page {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            slug: None,
            url: None,
            schemas: Children::default(),
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn schema(mut self, schema: Schema) -> Self {
        self.schemas.push(&schema);
        self
    }

    #[must_use]
    pub fn slug(mut self, slug: impl Into<String>) -> Self {
        self.slug = Some(slug.into());
        self
    }

    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// `slug`, else the key, else `Str::slug($title)`.
    #[must_use]
    pub fn get_slug(&self) -> String {
        self.slug
            .clone()
            .or_else(|| self.node.key.clone())
            .unwrap_or_else(|| laravel_slug(&self.title))
    }

    fn matches(&self, key: &str) -> bool {
        self.node.key.as_deref() == Some(key) || self.get_slug() == key
    }
}

impl Component for Page {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        html.push_str("<main");
        html.push_str(&self.node.attributes.render(&["cg-page"]));
        let _ = write!(html, " data-page=\"{}\"", escape(&self.get_slug()));
        html.push_str(&self.node.interaction_html());
        let _ = write!(
            html,
            "><header class=\"cg-page__header\"><h1 class=\"cg-page__title\">{}</h1></header>\
             <div class=\"cg-page__schemas\">{}</div></main>",
            escape(&self.title),
            self.schemas.as_str()
        );
    }
}

/// Pages under one navigation, rendering the active page (PHP `Cluster`).
#[derive(Clone, Debug)]
pub struct Cluster {
    label: String,
    slug: Option<String>,
    pages: Vec<Page>,
    active: Option<String>,
    render_active: bool,
    node: NodeParts,
}

node_builders!(Cluster, node);

impl Cluster {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            slug: None,
            pages: Vec::new(),
            active: None,
            render_active: false,
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn page(mut self, page: Page) -> Self {
        self.pages.push(page);
        self
    }

    #[must_use]
    pub fn pages(mut self, pages: impl IntoIterator<Item = Page>) -> Self {
        self.pages = pages.into_iter().collect();
        self
    }

    #[must_use]
    pub fn slug(mut self, slug: impl Into<String>) -> Self {
        self.slug = Some(slug.into());
        self
    }

    /// Selects a page and renders it below the navigation.
    #[must_use]
    pub fn active_page(mut self, key: impl Into<String>) -> Self {
        self.active = Some(key.into());
        self.render_active = true;
        self
    }

    #[must_use]
    pub const fn render_active_page(mut self, render: bool) -> Self {
        self.render_active = render;
        self
    }

    /// The page with this key or slug (PHP `page($key)`).
    #[must_use]
    pub fn find_page(&self, key: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.matches(key))
    }

    #[must_use]
    pub fn get_slug(&self) -> String {
        self.slug
            .clone()
            .or_else(|| self.node.key.clone())
            .unwrap_or_else(|| laravel_slug(&self.label))
    }

    fn resolved_active(&self) -> Option<&Page> {
        match &self.active {
            Some(key) => Some(
                self.pages
                    .iter()
                    .find(|page| page.matches(key) && page.node.visible)
                    .unwrap_or_else(|| panic!("Cluster [{}] 找不到可見 Page [{key}]。", self.get_slug())),
            ),
            None => self.pages.iter().find(|page| page.node.visible),
        }
    }
}

impl Component for Cluster {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics when the active page doesn't exist or is hidden.
    fn write_markup(&self, html: &mut String) {
        let active = self.resolved_active();
        let label = escape(&self.label);
        html.push_str("<section");
        html.push_str(&self.node.attributes.render(&["cg-cluster"]));
        let _ = write!(html, " data-cluster=\"{}\"", escape(&self.get_slug()));
        html.push_str(&self.node.interaction_html());
        let _ = write!(
            html,
            "><header class=\"cg-cluster__header\"><h2 class=\"cg-cluster__title\">{label}</h2></header>\
             <nav class=\"cg-cluster__navigation\" aria-label=\"{label}\">"
        );
        for page in self.pages.iter().filter(|page| page.node.visible) {
            let slug = page.get_slug();
            let href = page.url.clone().unwrap_or_else(|| format!("#{slug}"));
            let _ = write!(html, "<a href=\"{}\"", escape(&href));
            if active.is_some_and(|active| std::ptr::eq(active, page)) {
                html.push_str(" aria-current=\"page\" class=\"is-active\"");
            }
            let _ = write!(
                html,
                " data-page-link=\"{}\">{}</a>",
                escape(&slug),
                escape(&page.title)
            );
        }
        html.push_str("</nav>");
        if let Some(page) = active.filter(|_| self.render_active) {
            let _ = write!(
                html,
                "<div class=\"cg-cluster__page\" data-active-page=\"{}\">",
                escape(&page.get_slug())
            );
            page.write_html(html);
            html.push_str("</div>");
        }
        html.push_str("</section>");
    }
}
