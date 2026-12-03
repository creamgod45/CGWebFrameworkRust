//! Page-content components: PHP `Heading`, `Image`, `Quote`, `Hero`, `Header`, `Footer`,
//! `Breadcrumbs`, `Accordion` and `Navigation`, each rendering like its Blade view.
//!
//! ```
//! use cg_component::{Component, Heading};
//!
//! let html = Heading::new("Luma").level(3).description("Light for living").render();
//! assert!(html.as_str().contains(r#"<h3 class="cg-heading cg-heading--lg""#));
//! ```

use std::fmt::Write;

use crate::Component;
use crate::actions::{ActionComponent, Actions};
use crate::children::Children;
use crate::html::{Content, escape, next_instance, xxh128};
use crate::icon::Icon;
use crate::node::{NodeParts, node_builders};
use crate::options::IconSize;
use crate::safe_url;

/// `^[A-Za-z][A-Za-z0-9_.-]*$`
fn assert_key(key: &str, what: &str) {
    let mut chars = key.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    assert!(ok, "{what} key 不合法 [{key}]。");
}

/// PHP `assertContent`: text may not be blank.
fn assert_present(content: &Content, message: &str) {
    if let Content::Text(text) = content {
        assert!(!text.trim().is_empty(), "{message}");
    }
}

/// The root's attributes without the ones the template owns, plus its default classes.
fn open_tag(html: &mut String, tag: &str, node: &NodeParts, classes: &[&str], owned: &[&str]) {
    let mut attributes = node.attributes.clone();
    for name in owned {
        attributes.remove(name);
    }
    html.push('<');
    html.push_str(tag);
    html.push_str(&attributes.render(classes));
}

fn small_icon(name: &str) -> Icon {
    Icon::new(name).size(IconSize::Sm)
}

/* Heading ------------------------------------------------------------------------------------ */

/// A heading with an optional description (PHP `Heading`).
#[derive(Clone, Debug)]
pub struct Heading {
    content: Content,
    level: u8,
    size: Option<&'static str>,
    description: Option<String>,
    node: NodeParts,
}

node_builders!(Heading, node);

impl Heading {
    pub const SIZES: [&str; 6] = ["xs", "sm", "md", "lg", "xl", "2xl"];

    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
            level: 2,
            size: None,
            description: None,
            node: NodeParts::default(),
        }
    }

    /// # Panics
    ///
    /// Panics outside 1–6.
    #[must_use]
    pub fn level(mut self, level: u8) -> Self {
        assert!((1..=6).contains(&level), "Heading level 必須介於 1 到 6。");
        self.level = level;
        self
    }

    /// # Panics
    ///
    /// Panics on an unknown size.
    #[must_use]
    pub fn size(mut self, size: &str) -> Self {
        let size = Self::SIZES
            .iter()
            .find(|s| **s == size)
            .unwrap_or_else(|| panic!("Heading size 可用：{}。", Self::SIZES.join(", ")));
        self.size = Some(size);
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

impl Component for Heading {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let size = self.size.unwrap_or(match self.level {
            1 => "2xl",
            2 => "xl",
            3 => "lg",
            4 => "md",
            5 => "sm",
            _ => "xs",
        });
        let class = format!("cg-heading--{size}");
        html.push_str("<header class=\"cg-heading-group\" data-component=\"heading-group\">");
        let _ = write!(html, "<h{}", self.level);
        html.push_str(&self.node.attributes.render(&["cg-heading", &class]));
        html.push_str(" data-component=\"heading\"");
        html.push_str(&self.node.interaction_html());
        let _ = write!(html, ">{}</h{}>", self.content.to_markup(), self.level);
        if let Some(description) = self.description.as_deref().filter(|d| !d.is_empty()) {
            let _ = write!(html, "<p class=\"cg-heading__description\">{}</p>", escape(description));
        }
        html.push_str("</header>");
    }
}

/* Image -------------------------------------------------------------------------------------- */

/// An `<img>` (PHP `Image`).
#[derive(Clone, Debug)]
pub struct Image {
    source: String,
    alt: String,
    width: Option<u32>,
    height: Option<u32>,
    fit: &'static str,
    eager: bool,
    node: NodeParts,
}

node_builders!(Image, node);

impl Image {
    pub const FITS: [&str; 5] = ["contain", "cover", "fill", "none", "scale-down"];

    /// # Panics
    ///
    /// Panics unless the source is a non-empty relative, `http` or `https` URL.
    #[must_use]
    pub fn new(source: impl Into<String>, alt: impl Into<String>) -> Self {
        let source = source.into();
        assert!(
            !source.is_empty() && safe_url::http(&source),
            "Image source 必須是安全的相對、http 或 https 網址。"
        );
        Self {
            source,
            alt: alt.into(),
            width: None,
            height: None,
            fit: "cover",
            eager: false,
            node: NodeParts::default(),
        }
    }

    /// # Panics
    ///
    /// Panics on a zero dimension.
    #[must_use]
    pub fn dimensions(mut self, width: Option<u32>, height: Option<u32>) -> Self {
        assert!(
            width != Some(0) && height != Some(0),
            "Image width 與 height 必須是正整數。"
        );
        self.width = width;
        self.height = height;
        self
    }

    /// # Panics
    ///
    /// Panics on an unknown fit.
    #[must_use]
    pub fn fit(mut self, fit: &str) -> Self {
        self.fit = Self::FITS
            .iter()
            .find(|f| **f == fit)
            .unwrap_or_else(|| panic!("Image fit 可用：{}。", Self::FITS.join(", ")));
        self
    }

    #[must_use]
    pub const fn eager(mut self, eager: bool) -> Self {
        self.eager = eager;
        self
    }
}

impl Component for Image {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let fit = format!("cg-image--{}", self.fit);
        html.push_str("<img");
        html.push_str(&self.node.attributes.render(&["cg-image", &fit]));
        let _ = write!(
            html,
            " data-component=\"image\" src=\"{}\" alt=\"{}\"",
            escape(&self.source),
            escape(&self.alt)
        );
        if let Some(width) = self.width {
            let _ = write!(html, " width=\"{width}\"");
        }
        if let Some(height) = self.height {
            let _ = write!(html, " height=\"{height}\"");
        }
        let _ = write!(
            html,
            " loading=\"{}\" decoding=\"async\"",
            if self.eager { "eager" } else { "lazy" }
        );
        html.push_str(&self.node.interaction_html());
        html.push('>');
    }
}

/* Quote -------------------------------------------------------------------------------------- */

/// A pull quote with author and source (PHP `Quote`).
#[derive(Clone, Debug)]
pub struct Quote {
    content: Content,
    author: Option<Content>,
    source_title: Option<Content>,
    source_url: Option<String>,
    alignment: &'static str,
    size: &'static str,
    node: NodeParts,
}

node_builders!(Quote, node);

impl Quote {
    /// # Panics
    ///
    /// Panics when the content is blank.
    #[must_use]
    pub fn new(content: impl Into<Content>) -> Self {
        let content = content.into();
        assert_present(&content, "Quote content 不可為空。");
        Self {
            content,
            author: None,
            source_title: None,
            source_url: None,
            alignment: "start",
            size: "md",
            node: NodeParts::default(),
        }
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn author(mut self, author: impl Into<Content>) -> Self {
        let author = author.into();
        assert_present(&author, "Quote author 不可為空。");
        self.author = Some(author);
        self
    }

    /// # Panics
    ///
    /// Panics when the title is blank or the URL unsafe.
    #[must_use]
    pub fn source(mut self, title: impl Into<Content>, url: Option<&str>) -> Self {
        let title = title.into();
        assert_present(&title, "Quote source title 不可為空。");
        if let Some(url) = url {
            assert!(safe_url::link(url), "Quote source URL 不安全。");
        }
        self.source_title = Some(title);
        self.source_url = url.map(str::to_owned);
        self
    }

    /// # Panics
    ///
    /// Panics unless `start`, `center` or `end`.
    #[must_use]
    pub fn align(mut self, alignment: &str) -> Self {
        self.alignment = match alignment {
            "start" => "start",
            "center" => "center",
            "end" => "end",
            _ => panic!("Quote alignment 只接受 start、center 或 end。"),
        };
        self
    }

    /// # Panics
    ///
    /// Panics unless `sm`, `md` or `lg`.
    #[must_use]
    pub fn size(mut self, size: &str) -> Self {
        self.size = match size {
            "sm" => "sm",
            "md" => "md",
            "lg" => "lg",
            _ => panic!("Quote size 只接受 sm、md 或 lg。"),
        };
        self
    }
}

impl Component for Quote {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let alignment = format!("cg-quote--{}", self.alignment);
        let size = format!("cg-quote--{}", self.size);
        open_tag(
            html,
            "figure",
            &self.node,
            &["cg-quote", &alignment, &size],
            &["data-component"],
        );
        html.push_str(" data-component=\"quote\"");
        html.push_str(&self.node.interaction_html());
        let _ = write!(
            html,
            "><blockquote class=\"cg-quote__body\"><span class=\"cg-quote__mark\" aria-hidden=\"true\">“</span>\
             <div class=\"cg-quote__content\">{}</div></blockquote>",
            self.content.to_markup()
        );
        if self.author.is_some() || self.source_title.is_some() {
            html.push_str("<figcaption class=\"cg-quote__caption\">");
            if let Some(author) = &self.author {
                let _ = write!(html, "<span class=\"cg-quote__author\">{}</span>", author.to_markup());
            }
            if self.author.is_some() && self.source_title.is_some() {
                html.push_str("<span aria-hidden=\"true\"> — </span>");
            }
            if let Some(title) = &self.source_title {
                html.push_str("<cite class=\"cg-quote__source\">");
                match &self.source_url {
                    Some(url) => {
                        let _ = write!(html, "<a href=\"{}\">{}</a>", escape(url), title.to_markup());
                    }
                    None => html.push_str(&title.to_markup()),
                }
                html.push_str("</cite>");
            }
            html.push_str("</figcaption>");
        }
        html.push_str("</figure>");
    }
}

/* Hero --------------------------------------------------------------------------------------- */

/// A page hero: eyebrow, title, description, body, actions and media (PHP `Hero`).
#[derive(Clone, Debug)]
pub struct Hero {
    title: Content,
    eyebrow: Option<Content>,
    description: Option<Content>,
    body: Children,
    media: Option<String>,
    actions: Actions,
    heading_level: u8,
    alignment: &'static str,
    size: &'static str,
    tone: &'static str,
    node: NodeParts,
}

node_builders!(Hero, node);

impl Hero {
    pub const TONES: [&str; 4] = ["default", "muted", "primary", "dark"];

    /// # Panics
    ///
    /// Panics when the title is blank.
    #[must_use]
    pub fn new(title: impl Into<Content>) -> Self {
        let title = title.into();
        assert_present(&title, "Hero title 不可為空。");
        Self {
            title,
            eyebrow: None,
            description: None,
            body: Children::default(),
            media: None,
            actions: Actions::default(),
            heading_level: 1,
            alignment: "start",
            size: "md",
            tone: "default",
            node: NodeParts::default(),
        }
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn eyebrow(mut self, eyebrow: impl Into<Content>) -> Self {
        let eyebrow = eyebrow.into();
        assert_present(&eyebrow, "Hero eyebrow 不可為空。");
        self.eyebrow = Some(eyebrow);
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn description(mut self, description: impl Into<Content>) -> Self {
        let description = description.into();
        assert_present(&description, "Hero description 不可為空。");
        self.description = Some(description);
        self
    }

    #[must_use]
    pub fn body(mut self, content: impl Component) -> Self {
        self.body = Children::default();
        self.body.push(&content);
        self
    }

    #[must_use]
    pub fn push(mut self, content: impl Component) -> Self {
        self.body.push(&content);
        self
    }

    #[must_use]
    pub fn media(mut self, media: impl Component) -> Self {
        let mut html = String::new();
        media.write_html(&mut html);
        self.media = Some(html);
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

    /// # Panics
    ///
    /// Panics outside 1–3.
    #[must_use]
    pub fn heading_level(mut self, level: u8) -> Self {
        assert!((1..=3).contains(&level), "Hero headingLevel 必須介於 1 到 3。");
        self.heading_level = level;
        self
    }

    /// # Panics
    ///
    /// Panics unless `start` or `center`.
    #[must_use]
    pub fn align(mut self, alignment: &str) -> Self {
        self.alignment = match alignment {
            "start" => "start",
            "center" => "center",
            _ => panic!("Hero alignment 只接受 start 或 center。"),
        };
        self
    }

    /// # Panics
    ///
    /// Panics unless `sm`, `md` or `lg`.
    #[must_use]
    pub fn size(mut self, size: &str) -> Self {
        self.size = match size {
            "sm" => "sm",
            "md" => "md",
            "lg" => "lg",
            _ => panic!("Hero size 只接受 sm、md 或 lg。"),
        };
        self
    }

    /// # Panics
    ///
    /// Panics on an unknown tone.
    #[must_use]
    pub fn tone(mut self, tone: &str) -> Self {
        self.tone = Self::TONES
            .iter()
            .find(|t| **t == tone)
            .unwrap_or_else(|| panic!("Hero tone 不受支援。"));
        self
    }
}

impl Component for Hero {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let alignment = format!("cg-hero--{}", self.alignment);
        let size = format!("cg-hero--{}", self.size);
        let tone = format!("cg-hero--{}", self.tone);
        let mut classes = vec!["cg-hero", alignment.as_str(), size.as_str(), tone.as_str()];
        if self.media.is_some() {
            classes.push("cg-hero--with-media");
        }
        open_tag(html, "section", &self.node, &classes, &["data-component"]);
        html.push_str(" data-component=\"hero\"");
        html.push_str(&self.node.interaction_html());
        html.push_str("><div class=\"cg-hero__content\">");
        if let Some(eyebrow) = &self.eyebrow {
            let _ = write!(html, "<div class=\"cg-hero__eyebrow\">{}</div>", eyebrow.to_markup());
        }
        let _ = write!(
            html,
            "<h{0} class=\"cg-hero__title\">{1}</h{0}>",
            self.heading_level,
            self.title.to_markup()
        );
        if let Some(description) = &self.description {
            let _ = write!(
                html,
                "<div class=\"cg-hero__description\">{}</div>",
                description.to_markup()
            );
        }
        if !self.body.is_empty() {
            let _ = write!(html, "<div class=\"cg-hero__body\">{}</div>", self.body.as_str());
        }
        if !self.actions.is_empty() {
            html.push_str("<div class=\"cg-hero__actions\">");
            self.actions.write_html(html);
            html.push_str("</div>");
        }
        html.push_str("</div>");
        if let Some(media) = &self.media {
            let _ = write!(html, "<div class=\"cg-hero__media\">{media}</div>");
        }
        html.push_str("</section>");
    }
}

/* Header ------------------------------------------------------------------------------------- */

/// A site header: brand, content and actions (PHP `Header`).
#[derive(Clone, Debug)]
pub struct Header {
    brand: Option<Content>,
    brand_url: Option<String>,
    content: Children,
    actions: Actions,
    variant: &'static str,
    sticky: bool,
    bordered: bool,
    compact: bool,
    node: NodeParts,
}

node_builders!(Header, node);

impl Default for Header {
    fn default() -> Self {
        Self {
            brand: None,
            brand_url: None,
            content: Children::default(),
            actions: Actions::default(),
            variant: "default",
            sticky: false,
            bordered: true,
            compact: false,
            node: NodeParts::default(),
        }
    }
}

impl Header {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// # Panics
    ///
    /// Panics when the brand is blank or the URL unsafe.
    #[must_use]
    pub fn brand(mut self, brand: impl Into<Content>, url: Option<&str>) -> Self {
        let brand = brand.into();
        assert_present(&brand, "Header brand 不可為空字串。");
        if let Some(url) = url {
            assert!(safe_url::link(url), "Header brand URL 不安全。");
        }
        self.brand = Some(brand);
        self.brand_url = url.map(str::to_owned);
        self
    }

    #[must_use]
    pub fn push(mut self, component: impl Component) -> Self {
        self.content.push(&component);
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl ActionComponent) -> Self {
        self.actions = self.actions.push(action);
        self
    }

    /// # Panics
    ///
    /// Panics unless `default`, `transparent` or `dark`.
    #[must_use]
    pub fn variant(mut self, variant: &str) -> Self {
        self.variant = match variant {
            "default" => "default",
            "transparent" => "transparent",
            "dark" => "dark",
            _ => panic!("Header variant 不受支援。"),
        };
        self
    }

    #[must_use]
    pub const fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }

    #[must_use]
    pub const fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    #[must_use]
    pub const fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl Component for Header {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let variant = format!("cg-header--{}", self.variant);
        let mut classes = vec!["cg-header", variant.as_str()];
        for (on, class) in [
            (self.sticky, "cg-header--sticky"),
            (self.bordered, "cg-header--bordered"),
            (self.compact, "cg-header--compact"),
        ] {
            if on {
                classes.push(class);
            }
        }
        open_tag(html, "header", &self.node, &classes, &["data-component"]);
        html.push_str(" data-component=\"header\"");
        html.push_str(&self.node.interaction_html());
        html.push_str("><div class=\"cg-header__inner\">");
        if let Some(brand) = &self.brand {
            match &self.brand_url {
                Some(url) => {
                    let _ = write!(
                        html,
                        "<a class=\"cg-header__brand\" href=\"{}\">{}</a>",
                        escape(url),
                        brand.to_markup()
                    );
                }
                None => {
                    let _ = write!(html, "<div class=\"cg-header__brand\">{}</div>", brand.to_markup());
                }
            }
        }
        if !self.content.is_empty() {
            let _ = write!(
                html,
                "<div class=\"cg-header__content\">{}</div>",
                self.content.as_str()
            );
        }
        if !self.actions.is_empty() {
            html.push_str("<div class=\"cg-header__actions\">");
            self.actions.write_html(html);
            html.push_str("</div>");
        }
        html.push_str("</div></header>");
    }
}

/* Footer ------------------------------------------------------------------------------------- */

/// A site footer: columns, copyright and actions (PHP `Footer`).
#[derive(Clone, Debug)]
pub struct Footer {
    copyright: Option<Content>,
    columns: Children,
    actions: Actions,
    variant: &'static str,
    bordered: bool,
    node: NodeParts,
}

node_builders!(Footer, node);

impl Default for Footer {
    fn default() -> Self {
        Self {
            copyright: None,
            columns: Children::default(),
            actions: Actions::default(),
            variant: "default",
            bordered: true,
            node: NodeParts::default(),
        }
    }
}

impl Footer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn copyright(mut self, copyright: impl Into<Content>) -> Self {
        let copyright = copyright.into();
        assert_present(&copyright, "Footer copyright 不可為空字串。");
        self.copyright = Some(copyright);
        self
    }

    #[must_use]
    pub fn push(mut self, column: impl Component) -> Self {
        self.columns.push(&column);
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl ActionComponent) -> Self {
        self.actions = self.actions.push(action);
        self
    }

    /// # Panics
    ///
    /// Panics unless `default`, `muted` or `dark`.
    #[must_use]
    pub fn variant(mut self, variant: &str) -> Self {
        self.variant = match variant {
            "default" => "default",
            "muted" => "muted",
            "dark" => "dark",
            _ => panic!("Footer variant 不受支援。"),
        };
        self
    }

    #[must_use]
    pub const fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }
}

impl Component for Footer {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let variant = format!("cg-footer--{}", self.variant);
        let mut classes = vec!["cg-footer", variant.as_str()];
        if self.bordered {
            classes.push("cg-footer--bordered");
        }
        open_tag(html, "footer", &self.node, &classes, &["data-component"]);
        html.push_str(" data-component=\"footer\"");
        html.push_str(&self.node.interaction_html());
        html.push('>');
        if !self.columns.is_empty() {
            let _ = write!(
                html,
                "<div class=\"cg-footer__columns\">{}</div>",
                self.columns.as_str()
            );
        }
        if self.copyright.is_some() || !self.actions.is_empty() {
            html.push_str("<div class=\"cg-footer__bottom\">");
            if let Some(copyright) = &self.copyright {
                let _ = write!(
                    html,
                    "<div class=\"cg-footer__copyright\">{}</div>",
                    copyright.to_markup()
                );
            }
            if !self.actions.is_empty() {
                html.push_str("<div class=\"cg-footer__actions\">");
                self.actions.write_html(html);
                html.push_str("</div>");
            }
            html.push_str("</div>");
        }
        html.push_str("</footer>");
    }
}

/* Breadcrumbs -------------------------------------------------------------------------------- */

/// One breadcrumb (PHP `BreadcrumbItem`).
#[derive(Clone, Debug)]
pub struct BreadcrumbItem {
    label: Content,
    url: Option<String>,
    icon: Option<Icon>,
    current: bool,
    node: NodeParts,
}

node_builders!(BreadcrumbItem, node);

impl BreadcrumbItem {
    /// # Panics
    ///
    /// Panics on an invalid key.
    #[must_use]
    pub fn new(key: &str, label: impl Into<Content>) -> Self {
        assert_key(key, "BreadcrumbItem");
        let mut node = NodeParts::default();
        node.key = Some(key.to_owned());
        Self {
            label: label.into(),
            url: None,
            icon: None,
            current: false,
            node,
        }
    }

    /// # Panics
    ///
    /// Panics on an unsafe URL.
    #[must_use]
    pub fn url(mut self, url: &str) -> Self {
        assert!(
            safe_url::link(url),
            "BreadcrumbItem [{}] URL 不安全。",
            self.node.key.as_deref().unwrap_or_default()
        );
        self.url = Some(url.to_owned());
        self
    }

    #[must_use]
    pub fn icon(mut self, name: &str) -> Self {
        self.icon = Some(small_icon(name));
        self
    }

    #[must_use]
    pub const fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

/// A breadcrumb trail; the last item is always current (PHP `Breadcrumbs`).
#[derive(Clone, Debug)]
pub struct Breadcrumbs {
    items: Vec<BreadcrumbItem>,
    label: String,
    separator: Content,
    node: NodeParts,
}

node_builders!(Breadcrumbs, node);

impl Breadcrumbs {
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = BreadcrumbItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            label: "麵包屑導覽".into(),
            separator: Content::from("/"),
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, item: BreadcrumbItem) -> Self {
        self.items.push(item);
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Breadcrumbs accessible label 不可為空。");
        self.label = label;
        self
    }

    #[must_use]
    pub fn separator(mut self, separator: impl Into<Content>) -> Self {
        self.separator = separator.into();
        self
    }
}

impl Component for Breadcrumbs {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics without items, with two current items or a current item that isn't last.
    fn write_markup(&self, html: &mut String) {
        let items: Vec<&BreadcrumbItem> = self.items.iter().filter(|item| item.node.visible).collect();
        assert!(!items.is_empty(), "Breadcrumbs 至少需要一個 BreadcrumbItem。");
        let current: Vec<usize> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| item.current.then_some(index))
            .collect();
        assert!(current.len() <= 1, "Breadcrumbs 只能有一個 current item。");
        let last = items.len() - 1;
        assert!(
            current.first().is_none_or(|index| *index == last),
            "Breadcrumbs current item 必須是最後一項。"
        );

        open_tag(
            html,
            "nav",
            &self.node,
            &["cg-breadcrumbs"],
            &["data-component", "aria-label"],
        );
        let _ = write!(
            html,
            " data-component=\"breadcrumbs\" aria-label=\"{}\"",
            escape(&self.label)
        );
        html.push_str(&self.node.interaction_html());
        html.push_str("><ol class=\"cg-breadcrumbs__list\">");
        for (index, item) in items.iter().enumerate() {
            html.push_str("<li");
            html.push_str(&item.node.render(&["cg-breadcrumbs__item"]));
            html.push('>');
            if index > 0 {
                let _ = write!(
                    html,
                    "<span class=\"cg-breadcrumbs__separator\" aria-hidden=\"true\">{}</span>",
                    self.separator.to_markup()
                );
            }
            let is_current = index == last;
            let icon = item
                .icon
                .as_ref()
                .map(|icon| icon.render().as_str().to_owned())
                .unwrap_or_default();
            match (&item.url, is_current) {
                (Some(url), false) => {
                    let _ = write!(
                        html,
                        "<a class=\"cg-breadcrumbs__link\" href=\"{}\">{icon}<span>{}</span></a>",
                        escape(url),
                        item.label.to_markup()
                    );
                }
                _ => {
                    let _ = write!(
                        html,
                        "<span class=\"cg-breadcrumbs__current\"{}>{icon}<span>{}</span></span>",
                        if is_current { " aria-current=\"page\"" } else { "" },
                        item.label.to_markup()
                    );
                }
            }
            html.push_str("</li>");
        }
        html.push_str("</ol></nav>");
    }
}

/* Accordion ---------------------------------------------------------------------------------- */

/// One collapsible section (PHP `AccordionItem`).
#[derive(Clone, Debug)]
pub struct AccordionItem {
    label: Content,
    icon: Option<Icon>,
    content: Children,
    open: bool,
    node: NodeParts,
}

node_builders!(AccordionItem, node);

impl AccordionItem {
    /// # Panics
    ///
    /// Panics on an invalid key.
    #[must_use]
    pub fn new(key: &str, label: impl Into<Content>) -> Self {
        assert_key(key, "AccordionItem");
        let mut node = NodeParts::default();
        node.key = Some(key.to_owned());
        Self {
            label: label.into(),
            icon: None,
            content: Children::default(),
            open: false,
            node,
        }
    }

    #[must_use]
    pub fn icon(mut self, name: &str) -> Self {
        self.icon = Some(small_icon(name));
        self
    }

    /// Replaces the content (text is escaped).
    #[must_use]
    pub fn content(mut self, content: impl Component) -> Self {
        self.content = Children::default();
        self.content.push(&content);
        self
    }

    #[must_use]
    pub fn push(mut self, content: impl Component) -> Self {
        self.content.push(&content);
        self
    }

    #[must_use]
    pub const fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
}

/// A group of `<details>`; `single` lets only one stay open (PHP `Accordion`).
#[derive(Clone, Debug)]
pub struct Accordion {
    items: Vec<AccordionItem>,
    single: bool,
    label: Option<String>,
    seed: String,
    node: NodeParts,
}

node_builders!(Accordion, node);

impl Accordion {
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = AccordionItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            single: false,
            label: None,
            seed: format!("instance-{}", next_instance()),
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, item: AccordionItem) -> Self {
        self.items.push(item);
        self
    }

    #[must_use]
    pub const fn single(mut self, single: bool) -> Self {
        self.single = single;
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Accordion accessible label 不可為空。");
        self.label = Some(label);
        self
    }
}

impl Component for Accordion {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let seed = self.node.key.as_deref().unwrap_or(&self.seed);
        let group = format!("cg-accordion-{}", &xxh128(seed)[..12]);
        open_tag(
            html,
            "div",
            &self.node,
            &["cg-accordion"],
            &["data-component", "role", "aria-label"],
        );
        html.push_str(" data-component=\"accordion\"");
        if let Some(label) = &self.label {
            let _ = write!(html, " role=\"group\" aria-label=\"{}\"", escape(label));
        }
        html.push_str(&self.node.interaction_html());
        html.push('>');

        let mut has_open = false;
        for item in self.items.iter().filter(|item| item.node.visible) {
            let open = item.open && (!self.single || !has_open);
            has_open |= open;
            let key = item.node.key.as_deref().unwrap_or_default();
            let id = format!("{group}-{key}");
            open_tag(
                html,
                "details",
                &item.node,
                &["cg-accordion__item"],
                &["id", "name", "open", "data-accordion-item"],
            );
            let _ = write!(html, " id=\"{}\" data-accordion-item=\"{}\"", escape(&id), escape(key));
            if self.single {
                let _ = write!(html, " name=\"{}\"", escape(&group));
            }
            if open {
                html.push_str(" open");
            }
            html.push_str(&item.node.interaction_html());
            let id = escape(&id);
            let _ = write!(
                html,
                "><summary class=\"cg-accordion__summary\" id=\"{id}-summary\" aria-controls=\"{id}-content\">\
                 <span class=\"cg-accordion__label\">"
            );
            if let Some(icon) = &item.icon {
                icon.write_html(html);
            }
            let _ = write!(
                html,
                "<span>{}</span></span><span class=\"cg-accordion__indicator\" aria-hidden=\"true\">⌄</span></summary>\
                 <div class=\"cg-accordion__content\" id=\"{id}-content\" role=\"region\" aria-labelledby=\"{id}-summary\">{}</div></details>",
                item.label.to_markup(),
                item.content.as_str()
            );
        }
        html.push_str("</div>");
    }
}

/* Navigation --------------------------------------------------------------------------------- */

/// A navigation entry; entries with children become `<details>` branches (PHP `NavigationItem`).
#[derive(Clone, Debug)]
pub struct NavigationItem {
    label: Content,
    url: Option<String>,
    description: Option<String>,
    badge: Option<Content>,
    icon: Option<Icon>,
    children: Vec<NavigationItem>,
    current: bool,
    disabled: bool,
    expanded: bool,
    node: NodeParts,
}

node_builders!(NavigationItem, node);

impl NavigationItem {
    /// # Panics
    ///
    /// Panics on an invalid key.
    #[must_use]
    pub fn new(key: &str, label: impl Into<Content>) -> Self {
        assert_key(key, "NavigationItem");
        let mut node = NodeParts::default();
        node.key = Some(key.to_owned());
        Self {
            label: label.into(),
            url: None,
            description: None,
            badge: None,
            icon: None,
            children: Vec::new(),
            current: false,
            disabled: false,
            expanded: false,
            node,
        }
    }

    /// # Panics
    ///
    /// Panics on an unsafe URL.
    #[must_use]
    pub fn url(mut self, url: &str) -> Self {
        assert!(
            safe_url::link(url),
            "NavigationItem [{}] URL 不安全。",
            self.node.key.as_deref().unwrap_or_default()
        );
        self.url = Some(url.to_owned());
        self
    }

    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    #[must_use]
    pub fn badge(mut self, badge: impl Into<Content>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    #[must_use]
    pub fn icon(mut self, name: &str) -> Self {
        self.icon = Some(small_icon(name));
        self
    }

    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Self>) -> Self {
        self.children = children.into_iter().collect();
        self
    }

    #[must_use]
    pub fn push(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    #[must_use]
    pub const fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    fn item_key(&self) -> &str {
        self.node.key.as_deref().unwrap_or_default()
    }

    fn contains_current(&self) -> bool {
        self.children
            .iter()
            .filter(|child| child.node.visible)
            .any(|child| child.current || child.contains_current())
    }
}

/// A navigation tree (PHP `Navigation`).
#[derive(Clone, Debug)]
pub struct Navigation {
    items: Vec<NavigationItem>,
    label: String,
    orientation: &'static str,
    single: bool,
    seed: String,
    node: NodeParts,
}

node_builders!(Navigation, node);

impl Navigation {
    #[must_use]
    pub fn new(items: impl IntoIterator<Item = NavigationItem>) -> Self {
        Self {
            items: items.into_iter().collect(),
            label: "主要導覽".into(),
            orientation: "vertical",
            single: false,
            seed: format!("instance-{}", next_instance()),
            node: NodeParts::default(),
        }
    }

    #[must_use]
    pub fn push(mut self, item: NavigationItem) -> Self {
        self.items.push(item);
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Navigation accessible label 不可為空。");
        self.label = label;
        self
    }

    /// # Panics
    ///
    /// Panics unless `horizontal` or `vertical`.
    #[must_use]
    pub fn orientation(mut self, orientation: &str) -> Self {
        self.orientation = match orientation {
            "horizontal" => "horizontal",
            "vertical" => "vertical",
            _ => panic!("Navigation orientation 只接受 horizontal 或 vertical。"),
        };
        self
    }

    #[must_use]
    pub const fn single(mut self, single: bool) -> Self {
        self.single = single;
        self
    }

    /// PHP `normalizeItem`'s checks: unique keys, one current item, branches without URL,
    /// current or disabled.
    fn check(items: &[NavigationItem], keys: &mut Vec<String>, current: &mut usize) {
        for item in items.iter().filter(|item| item.node.visible) {
            let key = item.item_key();
            assert!(
                !keys.iter().any(|seen| seen == key),
                "Navigation 全樹有重複 item key [{key}]。"
            );
            keys.push(key.to_owned());
            let has_children = item.children.iter().any(|child| child.node.visible);
            if has_children {
                assert!(item.url.is_none(), "Navigation branch [{key}] 不可同時設定 URL。");
                assert!(!item.current, "Navigation branch [{key}] 不可設為 current。");
                assert!(!item.disabled, "Navigation branch [{key}] 不可設為 disabled。");
            }
            if item.current {
                assert!(!item.disabled, "Navigation disabled item [{key}] 不可設為 current。");
                *current += 1;
            }
            Self::check(&item.children, keys, current);
        }
    }

    fn write_items(&self, html: &mut String, items: &[NavigationItem], level: u8, group: &str) {
        let _ = write!(
            html,
            "<ul class=\"cg-navigation__list\" data-navigation-level=\"{level}\">"
        );
        for item in items.iter().filter(|item| item.node.visible) {
            let mut classes = vec!["cg-navigation__item"];
            if item.current {
                classes.push("is-current");
            }
            if item.disabled {
                classes.push("is-disabled");
            }
            open_tag(html, "li", &item.node, &classes, &["data-navigation-item"]);
            let _ = write!(html, " data-navigation-item=\"{}\"", escape(item.item_key()));
            html.push_str(&item.node.interaction_html());
            html.push('>');
            let text = |html: &mut String| {
                if let Some(icon) = &item.icon {
                    icon.write_html(html);
                }
                let _ = write!(
                    html,
                    "<span class=\"cg-navigation__text\"><span class=\"cg-navigation__label\">{}</span>",
                    item.label.to_markup()
                );
                if let Some(description) = &item.description {
                    let _ = write!(
                        html,
                        "<span class=\"cg-navigation__description\">{}</span>",
                        escape(description)
                    );
                }
                html.push_str("</span>");
                if let Some(badge) = &item.badge {
                    let _ = write!(
                        html,
                        "<span class=\"cg-navigation__badge\">{}</span>",
                        badge.to_markup()
                    );
                }
            };
            if item.children.iter().any(|child| child.node.visible) {
                html.push_str("<details class=\"cg-navigation__branch\"");
                if self.single && level == 1 {
                    let _ = write!(html, " name=\"{}\"", escape(group));
                }
                if item.expanded || item.contains_current() {
                    html.push_str(" open");
                }
                html.push_str("><summary class=\"cg-navigation__summary\">");
                text(html);
                html.push_str("<span class=\"cg-navigation__indicator\" aria-hidden=\"true\">›</span></summary>");
                self.write_items(html, &item.children, level + 1, group);
                html.push_str("</details>");
            } else {
                let link = item.url.as_ref().filter(|_| !item.disabled);
                match link {
                    Some(url) => {
                        let _ = write!(html, "<a class=\"cg-navigation__link\" href=\"{}\"", escape(url));
                    }
                    None => html.push_str("<span class=\"cg-navigation__link\""),
                }
                if item.current {
                    html.push_str(" aria-current=\"page\"");
                }
                if item.disabled {
                    html.push_str(" aria-disabled=\"true\"");
                }
                html.push('>');
                text(html);
                html.push_str(if link.is_some() { "</a>" } else { "</span>" });
            }
            html.push_str("</li>");
        }
        html.push_str("</ul>");
    }
}

impl Component for Navigation {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics on duplicate keys, two current items or an invalid branch.
    fn write_markup(&self, html: &mut String) {
        let mut keys = Vec::new();
        let mut current = 0;
        Self::check(&self.items, &mut keys, &mut current);
        assert!(current <= 1, "Navigation 只能有一個 current item。");
        let seed = self.node.key.as_deref().unwrap_or(&self.seed);
        let group = format!("cg-nav-{}", &xxh128(seed)[..12]);
        let orientation = format!("cg-navigation--{}", self.orientation);
        open_tag(
            html,
            "nav",
            &self.node,
            &["cg-navigation", &orientation],
            &["data-component", "aria-label"],
        );
        let _ = write!(
            html,
            " data-component=\"navigation\" aria-label=\"{}\"",
            escape(&self.label)
        );
        html.push_str(&self.node.interaction_html());
        html.push('>');
        self.write_items(html, &self.items, 1, &group);
        html.push_str("</nav>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breadcrumbs_mark_the_last_item_current() {
        let html = Breadcrumbs::new([
            BreadcrumbItem::new("home", "首頁").url("/"),
            BreadcrumbItem::new("current", "燈具"),
        ])
        .render();
        assert!(
            html.as_str()
                .contains(r#"<a class="cg-breadcrumbs__link" href="/"><span>首頁</span></a>"#)
        );
        assert!(html.as_str().contains(r#"aria-current="page"><span>燈具</span>"#));
    }

    #[test]
    fn single_accordion_opens_one_item() {
        let html = Accordion::new([
            AccordionItem::new("a", "A").content(Content::from("x")).open(true),
            AccordionItem::new("b", "B").content(Content::from("y")).open(true),
        ])
        .single(true)
        .key("faq")
        .render();
        assert_eq!(html.as_str().matches(" open").count(), 1);
    }

    #[test]
    #[should_panic(expected = "Navigation 只能有一個 current item。")]
    fn navigation_rejects_two_current_items() {
        let _ = Navigation::new([
            NavigationItem::new("a", "A").url("/a").current(true),
            NavigationItem::new("b", "B").url("/b").current(true),
        ])
        .render();
    }
}
