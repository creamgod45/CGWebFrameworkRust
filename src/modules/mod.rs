//! The PHP app's business modules (controllers, view composers, Linker components and their
//! views), ported module by module.

pub mod account;
pub mod budget;
pub mod customer;
pub mod file;
pub mod issue;
pub mod issue_admin;
pub mod note;
pub mod rules;
pub mod ticket;
pub mod warehouse;

use std::fmt::Write;

use cg_component::query::QueryValue;
use cg_component::runtime::render::{RenderInput, RenderMethod};
use cg_component::{Paginator, escape};

use crate::lang;
use crate::models::User;

/// PHP's LIKE escaping (`\`, `%`, `_`) before wrapping in `%…%`.
#[must_use]
pub fn like_pattern(keyword: &str) -> String {
    format!(
        "%{}%",
        keyword.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
    )
}

/// The logged-in user of a render fragment (PHP `abort_unless(auth()->check(), 403)`).
///
/// # Errors
///
/// 403 for a guest.
pub async fn fragment_user(input: &RenderInput) -> laravel::Result<User> {
    let id: i64 = input.user.as_deref().and_then(|id| id.parse().ok()).unwrap_or_default();
    User::find(id).await?.ok_or_else(|| laravel::abort(403))
}

/// The page a fragment draws for (PHP `MenuContext::url()`): its path, from the URL the browser
/// sent, or `fallback`.
#[must_use]
pub fn page_path(input: &RenderInput, fallback: &str) -> String {
    input
        .url
        .as_deref()
        .and_then(|url| {
            url.split("://")
                .nth(1)
                .map_or(Some(url), |rest| rest.find('/').map(|i| &rest[i..]))
        })
        .map(|path| path.split(['?', '#']).next().unwrap_or_default().to_owned())
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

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

/// Registers the modules' render fragments and Linker components.
pub fn register() {
    account::register();
    budget::register();
    customer::register();
    file::register();
    issue::register();
    issue_admin::register();
    note::register();
    ticket::register();
    warehouse::register();
}

/// Takes over a FileDrop upload (PHP `ClaimsUploadedFiles`): moves it under `directory` on the
/// public disk and drops the `file` row, so the calling column owns the file from now on.
///
/// # Errors
///
/// 404 for an unknown file, 403 for someone else's, 422 for a type outside `mime_prefix`.
pub async fn claim_uploaded_file(
    file_id: i64,
    directory: &str,
    owner: i64,
    mime_prefix: &str,
) -> laravel::Result<String> {
    let file = crate::models::File::find(file_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    // 前端送的 id 不可信：必須是自己上傳的
    laravel::abort_unless(file.user_id == owner, 403)?;
    if !mime_prefix.is_empty() {
        laravel::abort_unless(file.mime_type.starts_with(mime_prefix), 422)?;
    }
    let directory = directory.trim_matches('/');
    let name = file.path.rsplit('/').next().unwrap_or_default().to_owned();
    let target = format!("{directory}/{name}");
    tokio::fs::create_dir_all(crate::storage::public_path(directory))
        .await
        .map_err(|error| laravel::Error::msg(format!("cannot create directory: {error}")))?;
    tokio::fs::rename(
        crate::storage::public_path(&file.path),
        crate::storage::public_path(&target),
    )
    .await
    .map_err(|error| laravel::Error::msg(format!("cannot move uploaded file into place: {error}")))?;
    file.delete().await?;
    Ok(target)
}
