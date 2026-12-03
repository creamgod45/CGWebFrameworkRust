//! PHP `IssueAdminController`, `IssueAdminViewComposer` and `IssueAdminLinker`: the admin
//! table of every issue, with filters, sorting, paging, per-row and bulk actions.
//!
//! Three kinds of state, each in its own layer: the selection is client state (checkboxes),
//! sorting and paging live in the Linker instance, and the rows are a render fragment.

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::col;
use laravel::prelude::*;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::issue::{counts, customer_names, label, matching, options, user_names};
use crate::cg::render::fragment_user;
use crate::lang;
use crate::models::issue_enum::{PRODUCTS, STATUSES, allowed_for_handler};
use crate::models::{Issue, User};
use crate::support::format_php_datetime;

/// The fragments' `data-render-name` (PHP: `IssueAdminController`).
pub const FRAGMENT: &str = "issue-admin";

/// PHP `config('issue.admin_per_page', 20)`.
const PER_PAGE: u64 = 20;

pub(crate) const SORTABLE: [&str; 5] = ["code", "status", "product", "updated_at", "created_at"];

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\IssueAdminController", render);
    crate::linker::issue_admin::register();
}

/// Filters, sort and page: the table's whole query.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct TableState {
    pub(crate) keyword: String,
    pub(crate) status: String,
    pub(crate) product: String,
    pub(crate) handler: String,
    pub(crate) sort: String,
    pub(crate) dir: String,
    pub(crate) page: u64,
}

impl Default for TableState {
    fn default() -> Self {
        Self {
            keyword: String::new(),
            status: String::new(),
            product: String::new(),
            handler: String::new(),
            sort: "updated_at".to_owned(),
            dir: "desc".to_owned(),
            page: 1,
        }
    }
}

impl TableState {
    /// From untrusted params: an unknown sort column falls back to `updated_at`.
    pub(crate) fn from_param(param: impl Fn(&str) -> Option<String>) -> Self {
        let text = |key: &str| param(key).unwrap_or_default();
        let sort = text("sort");
        Self {
            keyword: text("keyword").trim().to_owned(),
            status: text("status"),
            product: text("product"),
            handler: text("handler"),
            sort: if SORTABLE.contains(&sort.as_str()) {
                sort
            } else {
                "updated_at".to_owned()
            },
            dir: if text("dir") == "asc" {
                "asc".to_owned()
            } else {
                "desc".to_owned()
            },
            page: crate::pagination::page_number(param("page").as_deref()),
        }
    }

    pub(crate) fn params(&self) -> Value {
        json!({
            "mode": "rows",
            "keyword": self.keyword,
            "status": self.status,
            "product": self.product,
            "handler": self.handler,
            "sort": self.sort,
            "dir": self.dir,
            "page": self.page.to_string(),
        })
    }

    pub(crate) fn query(&self) -> laravel::db::Builder<Issue> {
        let mut query = matching(Issue::query(), &self.keyword);
        if !self.status.is_empty() {
            query = query.filter(Issue::status.eq(self.status.as_str()));
        }
        if !self.product.is_empty() {
            query = query.filter(Issue::product.eq(self.product.as_str()));
        }
        if let Ok(handler) = self.handler.parse::<i64>() {
            query = query.filter(col("handler_id").eq(handler));
        }
        query
    }
}

/// What `partials/admin/issue/{table,rows}.html` read (PHP `IssueAdminViewComposer`).
pub(crate) async fn table_data(locale: &str, user: &User, state: &TableState) -> laravel::Result<Value> {
    let total = state.query().count().await?;
    let order = if state.dir == "asc" {
        col(state.sort.as_str()).asc()
    } else {
        col(state.sort.as_str()).desc()
    };
    let issues: Vec<Issue> = state
        .query()
        .order_by(order)
        .for_page(state.page, PER_PAGE)
        .get()
        .await?;
    let ids: Vec<i64> = issues.iter().map(|i| i.id).collect();
    let reporters = user_names(&issues.iter().map(|i| i.user_id).collect::<Vec<_>>()).await?;
    let customers = customer_names(&issues.iter().filter_map(|i| i.customer_id).collect::<Vec<_>>()).await?;
    let files = counts("pivot_issue_file", &ids).await?;
    let revisions = counts("issue_revision", &ids).await?;
    let handlers: Vec<User> = User::query().order_by("name").get().await?;
    let last = total.div_ceil(PER_PAGE).max(1);

    let mut rows = Vec::new();
    for issue in &issues {
        rows.push(json!({
            "id": issue.id,
            "code": issue.code,
            "status": issue.status,
            "status_label": label(locale, "status", &issue.status),
            "product_label": label(locale, "product", &issue.product),
            "updated_at": format_php_datetime(issue.updated_at),
            "subject": issue.subject,
            "reporter": reporters.get(&issue.user_id),
            "customer": issue.customer_id.and_then(|id| customers.get(&id).cloned()),
            "files_count": files.get(&issue.id).copied().unwrap_or(0),
            "revisions_count": revisions.get(&issue.id).copied().unwrap_or(0),
            "handler_id": issue.handler_id,
            "handler_targets": options(locale, "status", allowed_for_handler(&issue.status)),
        }));
    }
    let _ = user;
    Ok(json!({
        "issues": rows,
        "total": total,
        "page": state.page,
        "last_page": last,
        "has_pages": total > PER_PAGE,
        "sort": { "by": state.sort, "dir": state.dir },
        "state_init": {
            "keyword": state.keyword, "status": state.status, "product": state.product, "handler": state.handler,
            "bulkStatus": "", "bulkHandler": "",
        },
        "statuses": options(locale, "status", &STATUSES),
        "products": options(locale, "product", &PRODUCTS),
        "handlers": handlers.iter().map(|h| json!({ "id": h.id, "name": h.name })).collect::<Vec<_>>(),
        "sort_columns": (["code", "status", "product", "updated_at"]).iter().map(|field| json!({
            "field": field,
            "label": lang::trans(locale, &format!("issue.field.{field}"), &[]),
        })).collect::<Vec<_>>(),
    }))
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    crate::linker::issue_admin::mount(user).await
}

/// The render fragments: `rows`, or the whole `table`. Every one checks the admin role: the
/// render endpoint is public, so without it anyone logged in could pull every issue.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    laravel::abort_unless(user.is_admin().await?, 403)?;
    let locale = lang::default_locale_for(&input);
    let state = TableState::from_param(|key| input.param(key).map(str::to_owned));
    let table = table_data(&locale, &user, &state).await?;
    if input.param("mode") == Some("rows") {
        return view("partials.admin.issue.rows", data! { table => table }).render();
    }
    view(
        "partials.admin.issue.table",
        data! {
            table => table,
            standalone => input.method == RenderMethod::Page,
            current_path => "/admin/issue",
        },
    )
    .with_html("linker_attrs", mount(&user).await?)
    .render()
}
