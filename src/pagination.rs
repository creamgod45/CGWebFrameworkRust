//! HTML pagination presentation, including fragment takeover links.

use std::fmt::Write;

use cg_component::query::QueryValue;
use cg_component::runtime::render::RenderMethod;
use cg_component::{Paginator, escape};

use crate::lang;

/// The fragment's `page` param (or the query's), at least 1.
#[must_use]
pub fn page_number(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.trim().parse().ok())
        .filter(|n| *n >= 1)
        .unwrap_or(1)
}

/// Where page links redraw a list: `(fragment, params, target)`.
pub struct PagerRender<'a> {
    pub name: &'a str,
    pub params: Vec<(&'a str, String)>,
    pub target: &'a str,
}

/// PHP `components/pagination/render-blade.blade.php`: page links on `path` that keep `keep`
/// (the filters), and redraw only the list through `render` when JavaScript is on.
#[must_use]
pub fn pager(
    locale: &str,
    total: u64,
    per_page: u64,
    page: u64,
    path: &str,
    keep: &[(&str, String)],
    render: Option<&PagerRender<'_>>,
) -> String {
    let count = usize::try_from(per_page.min(total.saturating_sub((page.max(1) - 1) * per_page))).unwrap_or(0);
    let appends: QueryValue = keep
        .iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| ((*key).to_owned(), QueryValue::from(value.as_str())))
        .collect();
    let paginator = Paginator::length_aware(total, per_page, page, count)
        .path(path)
        .appends(&appends);
    let last = paginator.last_page().unwrap_or(1);
    if !paginator.has_pages() {
        return String::new();
    }
    let current = paginator.current_page();
    let takeover = |page: u64| -> String {
        let Some(render) = render else { return String::new() };
        let page = page.to_string();
        let mut params: Vec<(&str, &str)> = render.params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        params.push(("page", &page));
        cg_component::runtime::render_trigger(render.name, RenderMethod::Components, Some(render.target), &params)
            .render(&[])
    };
    // @lang 不逸出：語系檔裡的 &laquo; 要原樣輸出
    let previous = lang::trans(locale, "pagination.previous", &[]);
    let next = lang::trans(locale, "pagination.next", &[]);

    let mut html = format!(
        "<nav class=\"cg-pager\" role=\"navigation\" aria-label=\"{}\">",
        lang::trans(locale, "pagination.label", &[])
    );
    match paginator.previous_page_url() {
        None => {
            let _ = write!(
                html,
                "<span class=\"cg-pager-step is-disabled\" aria-disabled=\"true\">{previous}</span>"
            );
        }
        Some(url) => {
            let _ = write!(
                html,
                "<a class=\"cg-pager-step\" href=\"{}\" rel=\"prev\"{}>{previous}</a>",
                escape(&url),
                takeover(current - 1)
            );
        }
    }
    html.push_str("<span class=\"cg-pager-pages\">");
    for number in current.saturating_sub(2).max(1)..=(current + 2).min(last) {
        if number == current {
            let _ = write!(
                html,
                "<span class=\"cg-pager-page is-current\" aria-current=\"page\">{number}</span>"
            );
        } else {
            let _ = write!(
                html,
                "<a class=\"cg-pager-page\" href=\"{}\"{}>{number}</a>",
                escape(&paginator.url(number)),
                takeover(number)
            );
        }
    }
    let _ = write!(
        html,
        "</span><span class=\"cg-pager-count\">{current} / {last}（{total}）</span>"
    );
    match paginator.next_page_url() {
        Some(url) => {
            let _ = write!(
                html,
                "<a class=\"cg-pager-step\" href=\"{}\" rel=\"next\"{}>{next}</a>",
                escape(&url),
                takeover(current + 1)
            );
        }
        None => {
            let _ = write!(
                html,
                "<span class=\"cg-pager-step is-disabled\" aria-disabled=\"true\">{next}</span>"
            );
        }
    }
    html.push_str("</nav>");
    html
}
