use std::fmt::Write;

use serde_json::{Map, Value, json};

use crate::Component;
use crate::attributes::Attributes;
use crate::html::{escape, xxh128};
use crate::node::{NodeParts, node_builders};
use crate::query::{QueryValue, build_query};
use crate::runtime::Allow;
use crate::runtime::render::RenderMethod;
use crate::safe_url;

/// What a page of results knows about its neighbours, as Laravel's `LengthAwarePaginator`,
/// `Paginator` (simple) and `CursorPaginator` do. Builds the page URLs the same way:
/// `path?…appended query…&page=N`.
///
/// ```
/// use cg_component::Paginator;
///
/// let paginator = Paginator::length_aware(42, 10, 2, 10).path("https://shop.test/orders");
/// assert_eq!(paginator.url(3), "https://shop.test/orders?page=3");
/// assert_eq!(paginator.last_page(), Some(5));
/// ```
#[derive(Clone, Debug)]
pub struct Paginator {
    current_page: u64,
    per_page: u64,
    total: Option<u64>,
    count: usize,
    has_more: bool,
    cursor: Option<Cursors>,
    path: String,
    page_name: String,
    query: QueryValue,
}

#[derive(Clone, Debug)]
struct Cursors {
    previous: Option<String>,
    next: Option<String>,
}

impl Paginator {
    /// A page that knows the total (Laravel `LengthAwarePaginator`). `count` is how many items
    /// this page holds.
    #[must_use]
    pub fn length_aware(total: u64, per_page: u64, current_page: u64, count: usize) -> Self {
        let per_page = per_page.max(1);
        let current_page = current_page.max(1);
        let last = total.div_ceil(per_page).max(1);
        Self {
            current_page,
            per_page,
            total: Some(total),
            count,
            has_more: current_page < last,
            cursor: None,
            path: "/".to_owned(),
            page_name: "page".to_owned(),
            query: QueryValue::default(),
        }
    }

    /// A page without a total (Laravel `Paginator`): `fetched` is how many items the query
    /// returned when it asked for `per_page + 1`.
    #[must_use]
    pub fn simple(per_page: u64, current_page: u64, fetched: usize) -> Self {
        let per_page = per_page.max(1);
        let limit = usize::try_from(per_page).unwrap_or(usize::MAX);
        Self {
            current_page: current_page.max(1),
            per_page,
            total: None,
            count: fetched.min(limit),
            has_more: fetched > limit,
            cursor: None,
            path: "/".to_owned(),
            page_name: "page".to_owned(),
            query: QueryValue::default(),
        }
    }

    /// A cursor page (Laravel `CursorPaginator`): encoded cursors for the neighbouring pages.
    #[must_use]
    pub fn cursor(per_page: u64, count: usize, previous: Option<String>, next: Option<String>) -> Self {
        Self {
            current_page: 1,
            per_page: per_page.max(1),
            total: None,
            count,
            has_more: next.is_some(),
            cursor: Some(Cursors { previous, next }),
            path: "/".to_owned(),
            page_name: "cursor".to_owned(),
            query: QueryValue::default(),
        }
    }

    /// The URL the page links start from (Laravel `withPath`).
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    #[must_use]
    pub fn page_name(mut self, name: impl Into<String>) -> Self {
        self.page_name = name.into();
        self
    }

    /// Query parameters every page link keeps (Laravel `appends`).
    #[must_use]
    pub fn appends(mut self, query: &QueryValue) -> Self {
        for (key, value) in query.entries() {
            self.query.insert(key.clone(), value.clone());
        }
        self
    }

    #[must_use]
    pub const fn current_page(&self) -> u64 {
        self.current_page
    }

    #[must_use]
    pub const fn per_page(&self) -> u64 {
        self.per_page
    }

    #[must_use]
    pub const fn total(&self) -> Option<u64> {
        self.total
    }

    /// `None` without a total.
    #[must_use]
    pub fn last_page(&self) -> Option<u64> {
        self.total.map(|total| total.div_ceil(self.per_page).max(1))
    }

    #[must_use]
    pub const fn is_cursor(&self) -> bool {
        self.cursor.is_some()
    }

    #[must_use]
    pub const fn has_more_pages(&self) -> bool {
        self.has_more
    }

    /// Whether there is more than one page (Laravel `hasPages`).
    #[must_use]
    pub fn has_pages(&self) -> bool {
        match &self.cursor {
            Some(cursors) => cursors.previous.is_some() || cursors.next.is_some(),
            None => self.current_page != 1 || self.has_more,
        }
    }

    /// 1-based position of the first item on this page, `None` when it's empty.
    #[must_use]
    pub fn first_item(&self) -> Option<u64> {
        (self.count > 0 && self.cursor.is_none()).then(|| (self.current_page - 1) * self.per_page + 1)
    }

    #[must_use]
    pub fn last_item(&self) -> Option<u64> {
        self.first_item().map(|first| first + self.count as u64 - 1)
    }

    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    fn page_path(&self) -> &str {
        if self.path == "/" {
            "/"
        } else {
            self.path.trim_end_matches('/')
        }
    }

    fn link(&self, value: QueryValue) -> String {
        let mut parameters = self.query.clone();
        parameters.insert(self.page_name.clone(), value);
        let separator = if self.page_path().contains('?') { '&' } else { '?' };
        format!("{}{separator}{}", self.page_path(), build_query(&parameters))
    }

    /// The URL of a page number (Laravel `url($page)`).
    #[must_use]
    pub fn url(&self, page: u64) -> String {
        self.link(QueryValue::Text(page.max(1).to_string()))
    }

    #[must_use]
    pub fn previous_page_url(&self) -> Option<String> {
        match &self.cursor {
            Some(cursors) => cursors
                .previous
                .as_ref()
                .map(|cursor| self.link(QueryValue::Text(cursor.clone()))),
            None => (self.current_page > 1).then(|| self.url(self.current_page - 1)),
        }
    }

    #[must_use]
    pub fn next_page_url(&self) -> Option<String> {
        match &self.cursor {
            Some(cursors) => cursors
                .next
                .as_ref()
                .map(|cursor| self.link(QueryValue::Text(cursor.clone()))),
            None => self.has_more.then(|| self.url(self.current_page + 1)),
        }
    }
}

/// A page value for `pageAttributes`: a number, or an encoded cursor.
#[derive(Clone, Debug)]
enum PageRef {
    Number(u64),
    Cursor(String),
}

#[derive(Clone, Debug)]
struct PageRenderer {
    name: String,
    method: RenderMethod,
    params: Vec<(String, String)>,
    target: String,
    extra: Attributes,
}

#[derive(Clone, Debug)]
struct PageLinker {
    method: String,
    extra: Map<String, Value>,
}

/// Page navigation, rendering like `Pagination/PaginationView.blade.php`.
///
/// ```
/// use cg_component::{Component, Pagination, Paginator};
///
/// let paginator = Paginator::length_aware(42, 10, 2, 10).path("/orders");
/// let html = Pagination::new(paginator).render();
/// assert!(html.as_str().contains(r#"<span class="cg-pagination__page is-current" aria-current="page">2</span>"#));
/// ```
#[derive(Clone, Debug)]
pub struct Pagination {
    paginator: Paginator,
    on_each_side: u64,
    label: String,
    show_summary: bool,
    hide_when_single_page: bool,
    page_renderer: Option<PageRenderer>,
    page_linker: Option<PageLinker>,
    seed: String,
    node: NodeParts,
}

node_builders!(Pagination, node);

impl Pagination {
    #[must_use]
    pub fn new(paginator: Paginator) -> Self {
        Self {
            paginator,
            on_each_side: 2,
            label: "分頁導覽".to_owned(),
            show_summary: true,
            hide_when_single_page: true,
            page_renderer: None,
            page_linker: None,
            seed: format!("instance-{}", crate::html::next_instance()),
            node: NodeParts::default(),
        }
    }

    /// # Panics
    ///
    /// Panics outside 0–10, as PHP throws.
    #[must_use]
    pub fn on_each_side(mut self, pages: u64) -> Self {
        assert!(pages <= 10, "Pagination onEachSide 必須介於 0 到 10。");
        self.on_each_side = pages;
        self
    }

    /// # Panics
    ///
    /// Panics on an empty label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Pagination accessible label 不可為空。");
        self.label = label;
        self
    }

    #[must_use]
    pub const fn show_summary(mut self, show: bool) -> Self {
        self.show_summary = show;
        self
    }

    #[must_use]
    pub const fn hide_when_single_page(mut self, hide: bool) -> Self {
        self.hide_when_single_page = hide;
        self
    }

    /// Page links re-render a fragment instead of navigating (PHP `renderPagesWith`): each link
    /// gets `data-render-*` with `params` plus `page` (or `cursor`). `extra` adds attributes.
    ///
    /// # Panics
    ///
    /// Panics when [`linker_paginate`](Self::linker_paginate) is set, or the target is empty.
    #[must_use]
    pub fn render_pages_with(
        mut self,
        name: &str,
        target: &str,
        method: RenderMethod,
        params: &[(&str, &str)],
        extra: Attributes,
    ) -> Self {
        assert!(
            self.page_linker.is_none(),
            "Pagination renderPagesWith 與 linkerPaginate 不可同時設定。"
        );
        assert!(!target.trim().is_empty(), "Pagination render target 不可為空。");
        self.page_renderer = Some(PageRenderer {
            name: name.to_owned(),
            method,
            params: params.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            target: target.to_owned(),
            extra,
        });
        self
    }

    /// Page links call a Linker method on click (PHP `linkerPaginate`), with `extra` plus
    /// `page` (or `cursor`).
    ///
    /// # Panics
    ///
    /// Panics when [`render_pages_with`](Self::render_pages_with) is set, or the method name is
    /// invalid.
    #[must_use]
    pub fn linker_paginate(mut self, method: &str, extra: Map<String, Value>) -> Self {
        assert!(
            self.page_renderer.is_none(),
            "Pagination linkerPaginate 與 renderPagesWith 不可同時設定。"
        );
        assert!(valid_method(method), "@linkerBind 第 0 組的 call 不合法：{method}");
        self.page_linker = Some(PageLinker {
            method: method.to_owned(),
            extra,
        });
        self
    }

    #[must_use]
    pub const fn paginator(&self) -> &Paginator {
        &self.paginator
    }

    fn page_attributes(&self, page: Option<&PageRef>) -> String {
        let Some(page) = page else { return String::new() };
        let (param, value) = match page {
            PageRef::Number(number) => ("page", Value::from(*number)),
            PageRef::Cursor(cursor) => ("cursor", Value::from(cursor.as_str())),
        };

        if let Some(renderer) = &self.page_renderer {
            let text = match &value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let mut params: Vec<(&str, &str)> = renderer
                .params
                .iter()
                .filter(|(key, _)| key != param)
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            params.push((param, &text));
            let mut attributes =
                crate::runtime::render_trigger(&renderer.name, renderer.method, Some(&renderer.target), &params);
            attributes.merge(renderer.extra.clone());
            return attributes.render(&[]);
        }

        if let Some(linker) = &self.page_linker {
            let mut extra = linker.extra.clone();
            extra.insert(param.to_owned(), value);
            return linker_bind(&json!([{
                "call": linker.method,
                "on": "click",
                "extra": extra,
                "prevent": true,
            }]));
        }

        String::new()
    }

    fn safe(url: Option<String>) -> Option<String> {
        if let Some(url) = &url {
            assert!(safe_url::http(url), "Pagination 產生了不安全的 URL。");
        }
        url
    }

    fn page_range(&self, current: u64, last: u64) -> Vec<Option<u64>> {
        let start = current.saturating_sub(self.on_each_side).max(1);
        let end = (current + self.on_each_side).min(last);
        let mut numbers: Vec<u64> = std::iter::once(1)
            .chain((start..=end).filter(|_| start <= end))
            .chain(std::iter::once(last))
            .collect();
        numbers.sort_unstable();
        numbers.dedup();

        let mut items = Vec::new();
        let mut previous: Option<u64> = None;
        for page in numbers {
            if previous.is_some_and(|previous| page - previous > 1) {
                items.push(None);
            }
            items.push(Some(page));
            previous = Some(page);
        }
        items
    }
}

/// ` data-linker-bind="…"` from an already ordered binding list (PHP `LinkerAttributes::bind`).
pub(crate) fn linker_bind(bindings: &Value) -> String {
    format!(" data-linker-bind=\"{}\"", escape(&bindings.to_string()))
}

pub(crate) fn valid_method(method: &str) -> bool {
    let mut chars = method.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric())
}

impl Component for Pagination {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        let paginator = &self.paginator;
        let cursor = paginator.is_cursor();
        let current = paginator.current_page();
        let last = if cursor { None } else { paginator.last_page() };
        let has_pages = if cursor {
            paginator.has_pages()
        } else {
            paginator.previous_page_url().is_some() || paginator.has_more_pages()
        };

        if self.hide_when_single_page && !has_pages {
            return;
        }

        let (previous_page, next_page) = match &paginator.cursor {
            Some(cursors) => (
                cursors.previous.clone().map(PageRef::Cursor),
                cursors.next.clone().map(PageRef::Cursor),
            ),
            None => (
                Some(PageRef::Number(current.saturating_sub(1))),
                Some(PageRef::Number(current + 1)),
            ),
        };
        let previous_url = Self::safe(paginator.previous_page_url());
        let next_url = Self::safe(paginator.next_page_url());

        // renderPagesWith 需要包在允許 render 的 renderObject 裡。
        let mut node = self.node.clone();
        if self.page_renderer.is_some() {
            let seed = node.key.clone().unwrap_or_else(|| self.seed.clone());
            node.set_render_object(&format!("pagination-{}", &xxh128(&seed)[..12]), &[Allow::Render]);
        }
        let mut attributes = node.attributes.clone();
        for name in ["data-component", "role", "aria-label"] {
            attributes.remove(name);
        }

        let _ = write!(
            html,
            "<nav{} data-component=\"pagination\" role=\"navigation\" aria-label=\"{}\"{}>",
            attributes.render(&["cg-pagination"]),
            escape(&self.label),
            node.interaction_html()
        );

        match &previous_url {
            None => {
                html.push_str("<span class=\"cg-pagination__step is-disabled\" aria-disabled=\"true\">上一頁</span>")
            }
            Some(url) => {
                let _ = write!(
                    html,
                    "<a class=\"cg-pagination__step\" href=\"{}\" rel=\"prev\"{}>上一頁</a>",
                    escape(url),
                    self.page_attributes(previous_page.as_ref())
                );
            }
        }

        if let Some(last) = last {
            html.push_str("<span class=\"cg-pagination__pages\">");
            for item in self.page_range(current, last) {
                match item {
                    None => html.push_str("<span class=\"cg-pagination__ellipsis\" aria-hidden=\"true\">…</span>"),
                    Some(page) if page == current => {
                        let _ = write!(
                            html,
                            "<span class=\"cg-pagination__page is-current\" aria-current=\"page\">{page}</span>"
                        );
                    }
                    Some(page) => {
                        let url = Self::safe(Some(paginator.url(page))).unwrap_or_else(|| "#".to_owned());
                        let _ = write!(
                            html,
                            "<a class=\"cg-pagination__page\" href=\"{}\"{}>{page}</a>",
                            escape(&url),
                            self.page_attributes(Some(&PageRef::Number(page)))
                        );
                    }
                }
            }
            html.push_str("</span>");
        } else if !cursor {
            let _ = write!(
                html,
                "<span class=\"cg-pagination__page is-current\" aria-current=\"page\">{current}</span>"
            );
        }

        if self.show_summary && !cursor {
            html.push_str("<span class=\"cg-pagination__summary\">");
            match paginator.total() {
                Some(total) => {
                    let _ = write!(
                        html,
                        "{}–{} / {total}",
                        paginator.first_item().unwrap_or(0),
                        paginator.last_item().unwrap_or(0)
                    );
                }
                None => {
                    let _ = write!(html, "第 {current} 頁");
                }
            }
            html.push_str("</span>");
        }

        match &next_url {
            None => {
                html.push_str("<span class=\"cg-pagination__step is-disabled\" aria-disabled=\"true\">下一頁</span>")
            }
            Some(url) => {
                let _ = write!(
                    html,
                    "<a class=\"cg-pagination__step\" href=\"{}\" rel=\"next\"{}>下一頁</a>",
                    escape(url),
                    self.page_attributes(next_page.as_ref())
                );
            }
        }

        html.push_str("</nav>");
    }
}
