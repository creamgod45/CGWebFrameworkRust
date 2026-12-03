//! PHP `IssueController`, `IssueViewComposer`, `IssueLinker`, `IssuePolicy` and
//! `Support\Issue\IssueService`: the reporter side of the issue tracker.
//!
//! The service functions are the only place that writes `issue_revision`, so the admin side
//! (`super::issue_admin`) shares them instead of copying the rules.

use std::collections::HashMap;

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cg::render::fragment_user;
use crate::lang;
use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES, allowed_for_reporter};
use crate::models::{Customer, File, Issue, IssueComment, IssueRevision, User};
use crate::pagination::{PagerRender, page_number, pager};
use crate::support::format_php_datetime;
use crate::support::search::like_pattern;

/// The fragments' `data-render-name` (PHP: `IssueController`).
pub const FRAGMENT: &str = "issue";

/// PHP `config('issue.per_page', 10)`.
const PER_PAGE: u64 = 10;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\IssueController", render);
    cg_component::runtime::linker::register::<crate::linker::issue::IssueLinker>();
}

/// `[{value, label}]` of an enum group (`issue.status.*`, …).
pub fn options(locale: &str, group: &str, values: &[&str]) -> Vec<Value> {
    values
        .iter()
        .map(|value| json!({ "value": value, "label": label(locale, group, value) }))
        .collect()
}

/// PHP `IssueStatus::label()` and friends.
pub fn label(locale: &str, group: &str, value: &str) -> String {
    lang::trans(locale, &format!("issue.{group}.{value}"), &[])
}

/// `id → name` of users.
pub async fn user_names(ids: &[i64]) -> laravel::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let users: Vec<User> = User::query().filter(col("id").is_in(ids)).get().await?;
    Ok(users.into_iter().map(|user| (user.id, user.name)).collect())
}

/// `id → name` of customers.
pub async fn customer_names(ids: &[i64]) -> laravel::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let customers: Vec<Customer> = Customer::query().filter(col("id").is_in(ids)).get().await?;
    Ok(customers
        .into_iter()
        .map(|customer| (customer.id, customer.name))
        .collect())
}

/// `issue id → count` of rows in a pivot or child table.
pub async fn counts(table: &str, issue_ids: &[i64]) -> laravel::Result<HashMap<i64, i64>> {
    if issue_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<i64> = db::table(table)
        .filter(col("issue_id").is_in(issue_ids))
        .pluck("issue_id")
        .await?;
    let mut counts = HashMap::new();
    for id in ids {
        *counts.entry(id).or_insert(0) += 1;
    }
    Ok(counts)
}

// ---------------------------------------------------------------- views

/// Attachment entries (PHP `partials/issue/attachments`).
async fn files_of(issue_id: i64) -> laravel::Result<Vec<Value>> {
    let ids: Vec<i64> = db::table("pivot_issue_file")
        .filter(col("issue_id").eq(issue_id))
        .order_by("id")
        .pluck("file_id")
        .await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let files: Vec<File> = File::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(ids
        .iter()
        .filter_map(|id| files.iter().find(|file| file.id == *id))
        .map(|file| {
            let mut view = file.to_view();
            view["kind"] = Value::from(file.mime_type.split('/').next().unwrap_or_default());
            view
        })
        .collect())
}

/// Everything the detail view reads, for `viewer`. Internal notes are filtered in the query, not
/// the template: a missed template check leaks them, a missed filter shows nothing.
pub async fn detail_data(locale: &str, issue: &Issue, viewer: &User) -> laravel::Result<Value> {
    let internal = issue.can_be_viewed_internally_by(viewer).await?;
    let mut comments = db::table("issue_comment").filter(col("issue_id").eq(issue.id));
    if !internal {
        comments = comments.filter(col("internal").eq(false));
    }
    let comments: Vec<IssueComment> = comments
        .order_by("created_at")
        .order_by("id")
        .select(["id", "user_name", "body", "internal", "created_at"])
        .get()
        .await?;
    let revisions: Vec<IssueRevision> = db::table("issue_revision")
        .filter(col("issue_id").eq(issue.id))
        .order_by(col("created_at").desc())
        .order_by(col("id").desc())
        .select(["id", "user_name", "changes", "note", "created_at"])
        .get()
        .await?;
    let assignee_ids: Vec<i64> = db::table("pivot_issue_assignee")
        .filter(col("issue_id").eq(issue.id))
        .order_by("id")
        .pluck("user_id")
        .await?;
    let mut people: Vec<i64> = assignee_ids.clone();
    people.push(issue.user_id);
    people.extend(issue.handler_id);
    let names = user_names(&people).await?;
    let customer = match issue.customer_id {
        Some(id) => Customer::find(id).await?.map(|c| c.name),
        None => None,
    };

    Ok(json!({
        "id": issue.id,
        "code": issue.code,
        "status": issue.status,
        "status_label": label(locale, "status", &issue.status),
        "product_label": label(locale, "product", &issue.product),
        "category_label": label(locale, "category", &issue.category),
        "subject": issue.subject,
        "description": issue.description,
        "customer": customer,
        "handler": issue.handler_id.and_then(|id| names.get(&id).cloned()),
        "assignees": assignee_ids.iter().filter_map(|id| names.get(id).cloned()).collect::<Vec<_>>().join("、"),
        "reporter": names.get(&issue.user_id),
        "files": files_of(issue.id).await?,
        "comments": comments.iter().map(|c| json!({
            "user_name": c.user_name, "body": c.body, "internal": c.internal, "created_at": format_php_datetime(c.created_at),
        })).collect::<Vec<_>>(),
        "revisions": revisions.iter().map(|r| json!({
            "user_name": r.user_name,
            "note": r.note,
            "created_at": format_php_datetime(r.created_at),
            "lines": r.changes.0.as_object().map(|changes| changes.iter().map(|(field, change)| json!({
                "field": lang::trans(locale, &format!("issue.field.{field}"), &[]),
                "from": text_of(&change["from"]),
                "to": text_of(&change["to"]),
            })).collect::<Vec<_>>()).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "reporter_targets": options(locale, "status", allowed_for_reporter(&issue.status)),
        "can_comment": issue.can_be_commented_on_by(viewer).await?,
        "can_view_internal": internal,
    }))
}

fn text_of(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The list filters (PHP `issueFilters`). Unknown enum values mean "no filter".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filters {
    pub keyword: String,
    pub status: String,
    pub product: String,
}

impl Filters {
    pub(crate) fn from(keyword: &str, status: &str, product: &str) -> Self {
        let valid = |value: &str, allowed: &[&str]| {
            if allowed.contains(&value) {
                value.to_owned()
            } else {
                String::new()
            }
        };
        Self {
            keyword: keyword.trim().to_owned(),
            status: valid(status, &STATUSES),
            product: valid(product, &PRODUCTS),
        }
    }

    pub(crate) fn pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            ("keyword", self.keyword.clone()),
            ("status", self.status.clone()),
            ("product", self.product.clone()),
        ]
    }
}

/// PHP `Issue::scopeMatching`: code, subject or description.
pub fn matching(query: laravel::db::Builder<Issue>, keyword: &str) -> laravel::db::Builder<Issue> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return query;
    }
    let pattern = like_pattern(keyword);
    query.filter(
        col("code").like_case_sensitive(&pattern)
            | col("subject").like_case_sensitive(&pattern)
            | col("description").like_case_sensitive(&pattern),
    )
}

/// The reporter's issues matching the filters.
pub(crate) fn query(user: i64, filters: &Filters) -> laravel::db::Builder<Issue> {
    let mut query = matching(Issue::query().filter(Issue::user_id.eq(user)), &filters.keyword);
    if !filters.status.is_empty() {
        query = query.filter(Issue::status.eq(filters.status.as_str()));
    }
    if !filters.product.is_empty() {
        query = query.filter(Issue::product.eq(filters.product.as_str()));
    }
    query
}

/// What `partials/issue/{list,results}.html` read (PHP `IssueViewComposer`).
pub(crate) async fn list_data(locale: &str, user: &User, filters: &Filters, page: u64) -> laravel::Result<Value> {
    let total = query(user.id, filters).count().await?;
    let issues: Vec<Issue> = query(user.id, filters)
        .order_by(col("updated_at").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    let ids: Vec<i64> = issues.iter().map(|i| i.id).collect();
    let handlers = user_names(&issues.iter().filter_map(|i| i.handler_id).collect::<Vec<_>>()).await?;
    let customers = customer_names(&issues.iter().filter_map(|i| i.customer_id).collect::<Vec<_>>()).await?;
    let files = counts("pivot_issue_file", &ids).await?;
    let mut rows = Vec::new();
    for issue in &issues {
        rows.push(json!({
            "id": issue.id,
            "code": issue.code,
            "status": issue.status,
            "status_label": label(locale, "status", &issue.status),
            "product_label": label(locale, "product", &issue.product),
            "category_label": label(locale, "category", &issue.category),
            "files_count": files.get(&issue.id).copied().unwrap_or(0),
            "subject": issue.subject,
            "excerpt": issue.excerpt(120),
            "customer": issue.customer_id.and_then(|id| customers.get(&id).cloned()),
            "handler": issue.handler_id.and_then(|id| handlers.get(&id).cloned()),
            "updated_at": format_php_datetime(issue.updated_at),
            "can_update": issue.can_be_updated_by(user).await?,
            "reporter_targets": options(locale, "status", allowed_for_reporter(&issue.status)),
        }));
    }
    let mut render_params = vec![("mode", "results".to_owned())];
    render_params.extend(filters.pairs().into_iter().filter(|(_, v)| !v.is_empty()));
    let render = PagerRender {
        name: FRAGMENT,
        params: render_params,
        target: "#issue-list-results",
    };
    let state = json!({ "keyword": filters.keyword, "status": filters.status, "product": filters.product, "matchCount": total });
    Ok(json!({
        "issues": rows,
        "total": total,
        "pager": pager(locale, total, PER_PAGE, page, "/issue/index", &filters.pairs(), Some(&render)),
        "state_init": state,
        "statuses": options(locale, "status", &STATUSES),
        "products": options(locale, "product", &PRODUCTS),
    }))
}

/// What the form reads: the issue being edited (or none), the user's customers and the enums.
pub(crate) async fn form_data(locale: &str, user: &User, issue: Option<&Issue>) -> laravel::Result<Value> {
    let customers: Vec<Customer> = Customer::query()
        .filter(Customer::user_id.eq(user.id))
        .order_by("name")
        .get()
        .await?;
    let editing = match issue {
        Some(issue) => json!({
            "id": issue.id,
            "code": issue.code,
            "subject": issue.subject,
            "description": issue.description,
            "product": issue.product,
            "category": issue.category,
            "customer_id": issue.customer_id,
            "files": files_of(issue.id).await?,
        }),
        None => Value::Null,
    };
    Ok(json!({
        "issue": editing,
        "customers": customers.iter().map(|c| json!({ "id": c.id, "name": c.name })).collect::<Vec<_>>(),
        "products": options(locale, "product", &PRODUCTS),
        "categories": options(locale, "category", &CATEGORIES),
    }))
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    crate::linker::issue::mount(user).await
}

/// The render fragments: `list`, `results`, `form`, `detail`, `page`.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    let locale = lang::default_locale_for(&input);
    let mode = input.param("mode").unwrap_or("form");

    if mode == "list" || mode == "results" {
        let filters = Filters::from(
            input.param("keyword").unwrap_or_default(),
            input.param("status").unwrap_or_default(),
            input.param("product").unwrap_or_default(),
        );
        let list = list_data(&locale, &user, &filters, page_number(input.param("page"))).await?;
        if mode == "results" {
            return view("partials.issue.results", data! { list => list }).render();
        }
        let standalone = input.method == RenderMethod::Page;
        return view(
            "partials.issue.list",
            data! {
                list => list,
                form => form_data(&locale, &user, None).await?,
                standalone => standalone,
                current_path => "/issue/index",
            },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    let id: i64 = input.param("id").and_then(|id| id.parse().ok()).unwrap_or(0);
    let issue = if id > 0 {
        Some(Issue::find(id).await?.or_abort(404)?)
    } else {
        None
    };

    if mode == "detail" || mode == "page" {
        let issue = issue.ok_or_else(|| laravel::abort(404))?;
        laravel::abort_unless(issue.can_be_viewed_by(&user).await?, 403)?;
        let detail = detail_data(&locale, &issue, &user).await?;
        if mode == "detail" {
            return view("partials.issue.detail", data! { issue => detail }).render();
        }
        return view(
            "partials.issue.page",
            data! {
                issue => detail,
                standalone => true,
                current_path => format!("/issue/view/{}", issue.id),
                menu_detail => issue.code.clone(),
            },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    if let Some(issue) = &issue {
        laravel::abort_unless(issue.can_be_updated_by(&user).await?, 403)?;
    }
    view(
        "partials.issue.form",
        data! { form => form_data(&locale, &user, issue.as_ref()).await? },
    )
    .render()
}
