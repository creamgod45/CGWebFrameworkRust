//! PHP `IssueAdminController`, `IssueAdminViewComposer` and `IssueAdminLinker`: the admin
//! table of every issue, with filters, sorting, paging, per-row and bulk actions.
//!
//! Three kinds of state, each in its own layer: the selection is client state (checkboxes),
//! sorting and paging live in the Linker instance, and the rows are a render fragment.

use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::fragment_user;
use super::issue::{
    action, assign_handler, can_assign, can_delete, can_transition, counts, customer_names, fragment, label, matching,
    options, transition, user_names,
};
use super::rules::Rules;
use crate::lang;
use crate::models::issue_enum::{PRODUCTS, STATUSES, allowed_for_handler};
use crate::models::{Issue, User};
use crate::policies::is_admin;

/// The fragments' `data-render-name` (PHP: `IssueAdminController`).
pub const FRAGMENT: &str = "issue-admin";

/// PHP `config('issue.admin_per_page', 20)`.
const PER_PAGE: u64 = 20;

const SORTABLE: [&str; 5] = ["code", "status", "product", "updated_at", "created_at"];

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\IssueAdminController", render);
    linker::register::<IssueAdminLinker>();
}

/// Filters, sort and page: the table's whole query.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableState {
    keyword: String,
    status: String,
    product: String,
    handler: String,
    sort: String,
    dir: String,
    page: u64,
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
    fn from_param(param: impl Fn(&str) -> Option<String>) -> Self {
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
            page: super::page_number(param("page").as_deref()),
        }
    }

    fn params(&self) -> Value {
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

    fn query(&self) -> laravel::db::Builder<Issue> {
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
async fn table_data(locale: &str, user: &User, state: &TableState) -> laravel::Result<Value> {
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
            "updated_at": issue.updated_at.map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), "Y-m-d H:i")),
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

async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<IssueAdminLinker, User>(user, Args::new()).await?.html(),
    ))
}

/// GET /admin/issue
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    laravel::abort_unless(is_admin(&user).await?, 403)?;
    let locale = lang::locale(&session);
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let state = TableState::from_param(|key| query.get(key).and_then(|v| v.as_text()).map(str::to_owned));
    Ok(view(
        "pages.admin.issue.index",
        data! { table => table_data(&locale, &user, &state).await? },
    )
    .with_html("linker_attrs", mount(&user).await?))
}

/// The render fragments: `rows`, or the whole `table`. Every one checks the admin role: the
/// render endpoint is public, so without it anyone logged in could pull every issue.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    laravel::abort_unless(is_admin(&user).await?, 403)?;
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

// ---------------------------------------------------------------- Linker

/// The admin table's Linker (PHP `IssueAdminLinker`). Every row of a bulk action passes the
/// policy again: the client's selection is never trusted.
#[derive(Default, Serialize, Deserialize)]
pub struct IssueAdminLinker {
    state: TableState,
}

impl LinkerComponent for IssueAdminLinker {
    const ALIAS: &'static str = "issueAdmin";
    const METHODS: &'static [&'static str] = &[
        "filter",
        "sort",
        "page",
        "assign",
        "status",
        "bulkStatus",
        "bulkAssign",
        "bulkDelete",
    ];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/admin/issue", "/admin/issue/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = lang::linker_locale(context);
        let policy = || LinkerResponse::policy(&lang::trans(&locale, "linker.policy", &[]));
        let user_id: i64 = context.user.parse().unwrap_or_default();
        let Some(user) = User::find(user_id).await? else {
            return Ok(policy());
        };
        let mut rules = Rules::new(&args, &locale);
        let missing =
            || LinkerResponse::fail(linker::FailureKind::Service).message(&lang::trans(&locale, "issue.missing", &[]));

        Ok(match method {
            "filter" | "sort" | "page" if !is_admin(&user).await? => policy(),
            "filter" => {
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                let status = rules.string("status", false, 255).unwrap_or_default();
                let product = rules.string("product", false, 255).unwrap_or_default();
                let handler = rules.string("handler", false, 255).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.state.keyword = keyword.trim().to_owned();
                self.state.status = status;
                self.state.product = product;
                self.state.handler = handler;
                // 換條件要回第一頁，否則會停在一個不存在的頁碼上
                self.state.page = 1;
                let count = self.state.query().count().await?;
                self.table(LinkerResponse::ok().data("matchCount", count))
            }
            "sort" => {
                let Some(by) = rules.string("by", true, 64) else {
                    return Ok(rules.failed());
                };
                let by = if SORTABLE.contains(&by.as_str()) {
                    by
                } else {
                    "updated_at".to_owned()
                };
                self.state.dir = if self.state.sort == by && self.state.dir == "asc" {
                    "desc"
                } else {
                    "asc"
                }
                .to_owned();
                self.state.sort = by;
                self.table(LinkerResponse::ok())
            }
            "page" => {
                let Some(page) = rules.integer_between("page", true, 1, i64::MAX) else {
                    return Ok(rules.failed());
                };
                self.state.page = u64::try_from(page).unwrap_or(1);
                self.table(LinkerResponse::ok())
            }
            "assign" => {
                let id = rules.integer("id", true);
                let target = rules.integer("user", false);
                let Some(id) = id.filter(|_| rules.passes()) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(missing());
                };
                if !can_assign(&user, &issue).await? {
                    return Ok(policy());
                }
                let handler = match target.filter(|id| *id != 0) {
                    Some(id) => match User::find(id).await? {
                        Some(handler) => Some(handler),
                        None => {
                            return Ok(LinkerResponse::validation([(
                                "user",
                                lang::trans(&locale, "issue.validation.handler", &[]).as_str(),
                            )]));
                        }
                    },
                    None => None,
                };
                assign_handler(&mut issue, &user, handler.as_ref()).await?;
                let name = handler.map_or_else(|| "—".to_owned(), |h| h.name);
                self.table(LinkerResponse::ok()).then(Action::toast(
                    "success",
                    &lang::trans(
                        &locale,
                        "issue.assigned",
                        &[("code", issue.code.clone()), ("name", name)],
                    ),
                ))
            }
            "status" => {
                let id = rules.integer("id", true);
                let status = rules.string("status", true, 255);
                let (Some(id), Some(status)) = (id, status) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(missing());
                };
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(missing());
                }
                if !can_transition(&user, &issue).await? {
                    return Ok(policy());
                }
                let from = label(&locale, "status", &issue.status);
                if !transition(&locale, &mut issue, &user, &status, true).await? {
                    return Ok(LinkerResponse::fail(linker::FailureKind::Service).message(&lang::trans(
                        &locale,
                        "issue.transition_denied",
                        &[("from", from), ("to", label(&locale, "status", &status))],
                    )));
                }
                self.table(LinkerResponse::ok()).then(Action::toast(
                    "success",
                    &lang::trans(
                        &locale,
                        "issue.status_changed",
                        &[("status", label(&locale, "status", &status))],
                    ),
                ))
            }
            _ => self.bulk(&user, &locale, method, &mut rules).await?,
        })
    }
}

impl IssueAdminLinker {
    /// The rows redraw for the current state.
    fn table(&self, response: LinkerResponse) -> LinkerResponse {
        response
            .data("sortBy", &self.state.sort)
            .data("sortDir", &self.state.dir)
            .data("page", self.state.page)
            .then(fragment("#issue-admin-rows", FRAGMENT, self.state.params(), false))
    }

    /// `bulkStatus`, `bulkAssign`, `bulkDelete`: each issue passes its own policy check.
    async fn bulk(
        &self,
        user: &User,
        locale: &str,
        method: &str,
        rules: &mut Rules<'_>,
    ) -> laravel::Result<LinkerResponse> {
        let ids = rules.integers("ids");
        if ids.is_empty() {
            rules.fail("ids", "required", &[]);
        } else if ids.len() > 200 {
            rules.fail("ids", "max.array", &[("max", "200".to_owned())]);
        }
        let status = (method == "bulkStatus")
            .then(|| rules.string("status", true, 255))
            .flatten();
        let target = (method == "bulkAssign").then(|| rules.integer("user", true)).flatten();
        if !rules.passes() {
            return Ok(rules.failed());
        }

        let issues: Vec<Issue> = Issue::query().filter(col("id").is_in(&ids)).get().await?;
        let (mut done, mut skipped) = (0, 0);
        match method {
            "bulkStatus" => {
                let status = status.unwrap_or_default();
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(LinkerResponse::validation([(
                        "status",
                        lang::trans(locale, "issue.validation.status", &[]).as_str(),
                    )]));
                }
                for mut issue in issues {
                    if can_transition(user, &issue).await?
                        && transition(locale, &mut issue, user, &status, true).await?
                    {
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
            "bulkAssign" => {
                let Some(handler) = User::find(target.unwrap_or_default()).await? else {
                    return Ok(LinkerResponse::validation([(
                        "user",
                        lang::trans(locale, "issue.validation.handler", &[]).as_str(),
                    )]));
                };
                for mut issue in issues {
                    if can_assign(user, &issue).await? {
                        assign_handler(&mut issue, user, Some(&handler)).await?;
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
            _ => {
                let allowed = can_delete(user).await?;
                for issue in issues {
                    if allowed {
                        issue.delete().await?;
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
        }
        let message = lang::trans(
            locale,
            "issue.bulk_result",
            &[("done", done.to_string()), ("skipped", skipped.to_string())],
        );
        Ok(self
            .table(LinkerResponse::ok().data("selected", Value::Array(Vec::new())))
            .then(Action::toast(if done > 0 { "success" } else { "warning" }, &message))
            // 動作做完把勾選清掉，否則使用者會對著已經變更的列再按一次
            .then(action("state.clear", json!({ "scope": "issueAdminSelection" }))))
    }
}
