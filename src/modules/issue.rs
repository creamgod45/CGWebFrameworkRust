//! PHP `IssueController`, `IssueViewComposer`, `IssueLinker`, `IssuePolicy` and
//! `Support\Issue\IssueService`: the reporter side of the issue tracker.
//!
//! The service functions are the only place that writes `issue_revision`, so the admin side
//! (`super::issue_admin`) shares them instead of copying the rules.

use std::collections::HashMap;

use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::rules::Rules;
use super::{PagerRender, fragment_user, like_pattern, page_number, pager};
use crate::lang;
use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES, allowed_for_reporter};
use crate::models::{Customer, File, Issue, IssueComment, IssueRevision, User};
use crate::policies::is_admin;

/// The fragments' `data-render-name` (PHP: `IssueController`).
pub const FRAGMENT: &str = "issue";

/// PHP `config('issue.per_page', 10)`.
const PER_PAGE: u64 = 10;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\IssueController", render);
    linker::register::<IssueLinker>();
}

pub(crate) fn format_time(time: Option<laravel::time::Timestamp>) -> String {
    time.map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), "Y-m-d H:i"))
        .unwrap_or_default()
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

// ---------------------------------------------------------------- policy (PHP IssuePolicy)

pub async fn can_view(user: &User, issue: &Issue) -> laravel::Result<bool> {
    Ok(issue.involves(user.id).await? || is_admin(user).await?)
}

/// The reporter may edit until the issue closes; admins always.
pub async fn can_update(user: &User, issue: &Issue) -> laravel::Result<bool> {
    Ok(is_admin(user).await? || (issue.user_id == user.id && !issue.is_closed()))
}

pub async fn can_transition(user: &User, issue: &Issue) -> laravel::Result<bool> {
    can_view(user, issue).await
}

/// Closed issues take no more replies: reopen to keep talking.
pub async fn can_comment(user: &User, issue: &Issue) -> laravel::Result<bool> {
    Ok(!issue.is_closed() && can_view(user, issue).await?)
}

/// Internal notes are for the handling side only (handler, assignees, admins).
pub async fn can_view_internal(user: &User, issue: &Issue) -> laravel::Result<bool> {
    Ok(is_admin(user).await? || issue.handler_id == Some(user.id) || issue.is_assignee(user.id).await?)
}

pub async fn can_assign(user: &User, issue: &Issue) -> laravel::Result<bool> {
    Ok(issue.handler_id == Some(user.id) || is_admin(user).await?)
}

pub async fn can_delete(user: &User) -> laravel::Result<bool> {
    is_admin(user).await
}

// ---------------------------------------------------------------- service (PHP IssueService)

/// Writes one edit-history row. `user_name` is a snapshot: the row outlives the user.
async fn revise(issue: &Issue, actor: &User, changes: Value, note: Option<String>) -> laravel::Result<()> {
    db::table("issue_revision")
        .insert(db::values! {
            issue_id: issue.id,
            user_id: actor.id,
            user_name: actor.name.clone(),
            changes: db::Json(changes),
            note: note,
            created_at: laravel::now(),
        })
        .await?;
    Ok(())
}

/// Attaches files: the ids come from the browser, so only the owner's own files count.
/// Returns how many were newly attached.
async fn sync_files(issue: &Issue, file_ids: &[i64], owner: &User) -> laravel::Result<u64> {
    if file_ids.is_empty() {
        return Ok(0);
    }
    let owned: Vec<i64> = File::query()
        .filter(col("id").is_in(file_ids) & File::user_id.eq(owner.id))
        .pluck(File::id)
        .await?;
    let mut added = 0;
    for id in owned {
        added += db::table("pivot_issue_file")
            .insert_or_ignore(db::values! { issue_id: issue.id, file_id: id, created_at: laravel::now() })
            .await?;
    }
    Ok(added)
}

/// The editable fields of an issue.
pub struct IssueData {
    pub subject: String,
    pub description: String,
    pub product: String,
    pub category: String,
    pub customer_id: Option<i64>,
}

/// Opens an issue. The code is max id + 1; a concurrent collision hits the unique index and
/// retries with a fresh number.
pub async fn create_issue(reporter: &User, data: IssueData, file_ids: &[i64]) -> laravel::Result<Issue> {
    let mut attempt = 0;
    let issue = loop {
        let code = Issue::next_code().await?;
        let result = create!(Issue {
            code,
            user_id: reporter.id,
            customer_id: data.customer_id,
            handler_id: None::<i64>,
            product: data.product.clone(),
            category: data.category.clone(),
            status: "open",
            subject: data.subject.clone(),
            description: data.description.clone(),
            closed_at: None::<laravel::time::Timestamp>,
        })
        .await;
        match result {
            Ok(issue) => break issue,
            Err(_) if attempt < 2 => attempt += 1,
            Err(error) => return Err(error),
        }
    };
    sync_files(&issue, file_ids, reporter).await?;
    let locale = lang::default_locale();
    revise(
        &issue,
        reporter,
        json!({ "status": { "from": "", "to": "open" } }),
        Some(lang::trans(&locale, "issue.revision.created", &[])),
    )
    .await?;
    Ok(issue)
}

/// Updates the content and records only the fields that really changed.
pub async fn update_issue(
    locale: &str,
    issue: &mut Issue,
    editor: &User,
    data: IssueData,
    file_ids: &[i64],
) -> laravel::Result<()> {
    let mut changes = Map::new();
    let mut record = |field: &str, from: String, to: String| {
        if from != to {
            changes.insert(field.to_owned(), json!({ "from": from, "to": to }));
        }
    };
    let limit = |text: &str| cg_component::php::str_limit(text, 120, "...");
    record("subject", limit(&issue.subject), limit(&data.subject));
    record("description", limit(&issue.description), limit(&data.description));
    record(
        "product",
        label(locale, "product", &issue.product),
        label(locale, "product", &data.product),
    );
    record(
        "category",
        label(locale, "category", &issue.category),
        label(locale, "category", &data.category),
    );
    let id_text = |id: Option<i64>| id.map(|id| id.to_string()).unwrap_or_default();
    record("customer_id", id_text(issue.customer_id), id_text(data.customer_id));

    laravel::model::update!(issue {
        subject: data.subject,
        description: data.description,
        product: data.product,
        category: data.category,
        customer_id: data.customer_id,
    })
    .await?;
    let added = sync_files(issue, file_ids, editor).await?;
    if added > 0 {
        changes.insert("files".to_owned(), json!({ "from": "", "to": added.to_string() }));
    }
    if !changes.is_empty() {
        revise(issue, editor, Value::Object(changes), None).await?;
    }
    Ok(())
}

/// A status change through the state machine. `false` when the move isn't allowed.
pub async fn transition(
    locale: &str,
    issue: &mut Issue,
    actor: &User,
    target: &str,
    as_handler: bool,
) -> laravel::Result<bool> {
    if !issue.can_transition_to(target, as_handler) {
        return Ok(false);
    }
    let from = issue.status.clone();
    let closed_at = (target == "closed").then(laravel::now);
    laravel::model::update!(issue {
        status: target,
        closed_at: closed_at
    })
    .await?;
    revise(
        issue,
        actor,
        json!({ "status": { "from": label(locale, "status", &from), "to": label(locale, "status", target) } }),
        None,
    )
    .await?;
    Ok(true)
}

/// Assigns the handler. The previous handler stays an assignee, so "who handled this" survives
/// the hand-over. Taking an open issue moves it to in progress.
pub async fn assign_handler(issue: &mut Issue, actor: &User, handler: Option<&User>) -> laravel::Result<()> {
    let previous = match issue.handler_id {
        Some(id) => User::find(id).await?,
        None => None,
    };
    let status = if handler.is_some() && issue.status == "open" {
        "progress".to_owned()
    } else {
        issue.status.clone()
    };
    laravel::model::update!(issue {
        handler_id: handler.map(|h| h.id),
        status: status
    })
    .await?;
    for user in [previous.as_ref(), handler].into_iter().flatten() {
        db::table("pivot_issue_assignee")
            .insert_or_ignore(db::values! { issue_id: issue.id, user_id: user.id, created_at: laravel::now() })
            .await?;
    }
    let name = |user: Option<&User>| user.map(|u| u.name.clone()).unwrap_or_default();
    revise(
        issue,
        actor,
        json!({ "handler": { "from": name(previous.as_ref()), "to": name(handler) } }),
        None,
    )
    .await?;
    Ok(())
}

/// A reply. A public reply moves the issue on: the handling side answering an open issue, or the
/// reporter answering one that waits on them, both mean "in progress".
pub async fn comment(
    locale: &str,
    issue: &mut Issue,
    author: &User,
    body: &str,
    internal: bool,
) -> laravel::Result<()> {
    db::table("issue_comment")
        .insert(db::values! {
            issue_id: issue.id,
            user_id: author.id,
            user_name: author.name.clone(),
            body: body.to_owned(),
            internal: internal,
            created_at: laravel::now(),
            updated_at: laravel::now(),
        })
        .await?;
    if internal {
        return Ok(());
    }
    let from_handler = issue.handler_id == Some(author.id) || issue.is_assignee(author.id).await?;
    let target = match (from_handler, issue.status.as_str()) {
        (true, "open") | (false, "pending") => "progress",
        _ => return Ok(()),
    };
    let from = issue.status.clone();
    laravel::model::update!(issue { status: target }).await?;
    revise(
        issue,
        author,
        json!({ "status": { "from": label(locale, "status", &from), "to": label(locale, "status", target) } }),
        Some(lang::trans(locale, "issue.revision.by_comment", &[])),
    )
    .await
}

/// Adds assignees; ones already there are skipped and not recorded.
pub async fn add_assignees(issue: &Issue, actor: &User, user_ids: &[i64]) -> laravel::Result<usize> {
    let existing: Vec<i64> = db::table("pivot_issue_assignee")
        .filter(col("issue_id").eq(issue.id))
        .pluck("user_id")
        .await?;
    let fresh: Vec<i64> = user_ids.iter().copied().filter(|id| !existing.contains(id)).collect();
    if fresh.is_empty() {
        return Ok(0);
    }
    for id in &fresh {
        db::table("pivot_issue_assignee")
            .insert_or_ignore(db::values! { issue_id: issue.id, user_id: *id, created_at: laravel::now() })
            .await?;
    }
    let names = user_names(&fresh).await?;
    let joined = fresh
        .iter()
        .filter_map(|id| names.get(id).cloned())
        .collect::<Vec<_>>()
        .join("、");
    revise(issue, actor, json!({ "assignees": { "from": "", "to": joined } }), None).await?;
    Ok(fresh.len())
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
    let internal = can_view_internal(viewer, issue).await?;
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
            "user_name": c.user_name, "body": c.body, "internal": c.internal, "created_at": format_time(c.created_at),
        })).collect::<Vec<_>>(),
        "revisions": revisions.iter().map(|r| json!({
            "user_name": r.user_name,
            "note": r.note,
            "created_at": format_time(r.created_at),
            "lines": r.changes.0.as_object().map(|changes| changes.iter().map(|(field, change)| json!({
                "field": lang::trans(locale, &format!("issue.field.{field}"), &[]),
                "from": text_of(&change["from"]),
                "to": text_of(&change["to"]),
            })).collect::<Vec<_>>()).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "reporter_targets": options(locale, "status", allowed_for_reporter(&issue.status)),
        "can_comment": can_comment(viewer, issue).await?,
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
fn query(user: i64, filters: &Filters) -> laravel::db::Builder<Issue> {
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
async fn list_data(locale: &str, user: &User, filters: &Filters, page: u64) -> laravel::Result<Value> {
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
            "updated_at": format_time(issue.updated_at),
            "can_update": can_update(user, issue).await?,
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
async fn form_data(locale: &str, user: &User, issue: Option<&Issue>) -> laravel::Result<Value> {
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

async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<IssueLinker, User>(user, Args::new()).await?.html(),
    ))
}

fn query_filters(request: &Request) -> (Filters, u64) {
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let text = |key: &str| query.get(key).and_then(|v| v.as_text()).unwrap_or_default().to_owned();
    (
        Filters::from(&text("keyword"), &text("status"), &text("product")),
        page_number(Some(&text("page"))),
    )
}

/// GET /issue/index
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let (filters, page) = query_filters(&request);
    Ok(view(
        "pages.issue.index",
        data! {
            list => list_data(&locale, &user, &filters, page).await?,
            form => form_data(&locale, &user, None).await?,
        },
    )
    .with_html("linker_attrs", mount(&user).await?))
}

/// GET /issue/view/{issue}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let issue = Issue::find(id).await?.or_abort(404)?;
    laravel::abort_unless(can_view(&user, &issue).await?, 403)?;
    let locale = lang::locale(&session);
    Ok(view(
        "pages.issue.view",
        data! { issue => detail_data(&locale, &issue, &user).await?, menu_detail => issue.code.clone() },
    )
    .with_html("linker_attrs", mount(&user).await?))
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
        laravel::abort_unless(can_view(&user, &issue).await?, 403)?;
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
        laravel::abort_unless(can_update(&user, issue).await?, 403)?;
    }
    view(
        "partials.issue.form",
        data! { form => form_data(&locale, &user, issue.as_ref()).await? },
    )
    .render()
}

// ---------------------------------------------------------------- Linker

pub(crate) fn fragment(target: &str, name: &str, params: Value, fresh: bool) -> Action {
    let mut args = json!({ "target": target, "name": name, "params": params });
    if fresh {
        args["fresh"] = Value::Bool(true);
    }
    Action::new("render.fragment", args).expect("render.fragment arguments")
}

pub(crate) fn action(name: &str, args: Value) -> Action {
    Action::new(name, args).expect("built-in action arguments")
}

/// The browser's file ids: an array, or FileDrop's comma-separated hidden field.
fn file_ids(value: Option<&Value>) -> Vec<i64> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()))
            .collect(),
        Some(Value::String(text)) => text.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        Some(Value::Number(n)) => n.as_i64().into_iter().collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|id| *id > 0)
    .collect()
}

fn policy(locale: &str) -> LinkerResponse {
    LinkerResponse::policy(&lang::trans(locale, "linker.policy", &[]))
}

fn service(message: String) -> LinkerResponse {
    LinkerResponse::fail(linker::FailureKind::Service).message(&message)
}

/// The reporter side (PHP `IssueLinker`): own issues, open new ones, add details, confirm
/// closing. It answers data and `render.fragment` actions, never HTML.
#[derive(Default, Serialize, Deserialize)]
pub struct IssueLinker {
    editing: Option<i64>,
    filters: Filters,
}

impl LinkerComponent for IssueLinker {
    const ALIAS: &'static str = "issue";
    const METHODS: &'static [&'static str] = &["filter", "edit", "reset", "save", "changeStatus", "reply"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/issue/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let user_id: i64 = context.user.parse().unwrap_or_default();
        let Some(user) = User::find(user_id).await? else {
            return Ok(policy(&lang::linker_locale(context)));
        };
        let locale = lang::linker_locale(context);
        let mut rules = Rules::new(&args, &locale);
        Ok(match method {
            "filter" => {
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                let status = rules.string("status", false, 255).unwrap_or_default();
                let product = rules.string("product", false, 255).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.filters = Filters::from(&keyword, &status, &product);
                let count = query(user.id, &self.filters).count().await?;
                let mut params = json!({ "mode": "results" });
                for (key, value) in self.filters.pairs() {
                    params[key] = Value::from(value);
                }
                LinkerResponse::ok()
                    .data("matchCount", count)
                    .data("hasFilter", self.filters != Filters::default())
                    .then(fragment("#issue-list-results", FRAGMENT, params, false))
            }
            "edit" => {
                let Some(id) = rules.integer("id", true) else {
                    return Ok(rules.failed());
                };
                match Issue::find(id).await? {
                    Some(issue) if can_update(&user, &issue).await? => {}
                    _ => return Ok(policy(&locale)),
                }
                self.editing = Some(id);
                LinkerResponse::ok()
                    .data("editing", id)
                    .then(action("state.clear", json!({ "scope": "issueForm" })))
                    .then(fragment(
                        "#issue-form-host",
                        FRAGMENT,
                        json!({ "mode": "form", "id": id.to_string() }),
                        true,
                    ))
                    .then(action("dom.scrollTo", json!({ "target": "#issue-form-host" })))
                    .then(action("form.focus", json!({ "target": "[name=subject]" })))
            }
            "reset" => {
                self.editing = None;
                LinkerResponse::ok()
                    .data("editing", Value::Null)
                    .then(action("state.clear", json!({ "scope": "issueForm" })))
                    .then(fragment("#issue-form-host", FRAGMENT, json!({ "mode": "form" }), true))
            }
            "save" => self.save(&user, &locale, &args).await?,
            "changeStatus" => {
                let id = rules.integer("id", true);
                let status = rules.string("status", true, 255);
                let (Some(id), Some(status)) = (id, status) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                };
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                }
                if !can_transition(&user, &issue).await? {
                    return Ok(policy(&locale));
                }
                let from = label(&locale, "status", &issue.status);
                if !transition(&locale, &mut issue, &user, &status, false).await? {
                    return Ok(service(lang::trans(
                        &locale,
                        "issue.transition_denied",
                        &[("from", from), ("to", label(&locale, "status", &status))],
                    )));
                }
                LinkerResponse::ok()
                    .data("status", &status)
                    .then(Action::toast(
                        "success",
                        &lang::trans(
                            &locale,
                            "issue.status_changed",
                            &[("status", label(&locale, "status", &status))],
                        ),
                    ))
                    .then(fragment(
                        "#issue-detail-host",
                        FRAGMENT,
                        json!({ "mode": "detail", "id": issue.id.to_string() }),
                        false,
                    ))
            }
            _ => {
                let id = rules.integer("id", true);
                let body = rules.string("body", true, 4000);
                let internal = rules.boolean("internal");
                let (Some(id), Some(body)) = (id, body) else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                };
                if !can_comment(&user, &issue).await? {
                    let message = if issue.is_closed() {
                        lang::trans(&locale, "issue.closed_no_comment", &[])
                    } else {
                        lang::trans(&locale, "linker.policy", &[])
                    };
                    return Ok(LinkerResponse::policy(&message));
                }
                // 開單者把 internal 打勾（或直接送 true）也不算數
                if internal && !can_view_internal(&user, &issue).await? {
                    return Ok(policy(&locale));
                }
                comment(&locale, &mut issue, &user, &body, internal).await?;
                LinkerResponse::ok()
                    .data("replied", true)
                    .then(Action::toast("success", &lang::trans(&locale, "issue.replied", &[])))
                    .then(action("state.clear", json!({ "scope": "issueReply" })))
                    .then(fragment(
                        "#issue-detail-host",
                        FRAGMENT,
                        json!({ "mode": "detail", "id": issue.id.to_string() }),
                        false,
                    ))
            }
        })
    }
}

impl IssueLinker {
    /// Opens or updates: which one is the server's choice (`editing`), not the browser's.
    async fn save(&mut self, user: &User, locale: &str, args: &Args) -> laravel::Result<LinkerResponse> {
        let mut rules = Rules::new(args, locale);
        let subject = rules.string("subject", true, 160);
        let description = rules.string("description", true, 8000);
        let product = rules.string("product", true, 255);
        let category = rules.string("category", true, 255);
        let customer_id = rules.integer("customer_id", false);
        let (Some(subject), Some(description), Some(product), Some(category)) =
            (subject, description, product, category)
        else {
            return Ok(rules.failed());
        };
        if !rules.passes() {
            return Ok(rules.failed());
        }

        let mut existing = None;
        if let Some(id) = self.editing {
            let Some(issue) = Issue::find(id).await? else {
                return Ok(LinkerResponse::fail(linker::FailureKind::Expired));
            };
            if !can_update(user, &issue).await? {
                return Ok(policy(locale));
            }
            existing = Some(issue);
        }

        // 下拉選單的值要驗，而且客戶必須是自己的（寫入型 IDOR）
        let mut errors: Vec<(&str, String)> = Vec::new();
        if !PRODUCTS.contains(&product.as_str()) {
            errors.push(("product", lang::trans(locale, "issue.validation.product", &[])));
        }
        if !CATEGORIES.contains(&category.as_str()) {
            errors.push(("category", lang::trans(locale, "issue.validation.category", &[])));
        }
        let customer_id = customer_id.filter(|id| *id != 0);
        if let Some(id) = customer_id
            && !Customer::query()
                .filter(Customer::id.eq(id) & Customer::user_id.eq(user.id))
                .exists()
                .await?
        {
            errors.push(("customer_id", lang::trans(locale, "issue.validation.customer", &[])));
        }
        if !errors.is_empty() {
            return Ok(LinkerResponse::validation(
                errors.iter().map(|(field, message)| (*field, message.as_str())),
            ));
        }

        let data = IssueData {
            subject,
            description,
            product,
            category,
            customer_id,
        };
        let files = file_ids(args.get("files"));
        let editing = existing.is_some();
        let code = match existing {
            Some(mut issue) => {
                update_issue(locale, &mut issue, user, data, &files).await?;
                issue.code
            }
            None => create_issue(user, data, &files).await?.code,
        };
        self.editing = None;

        let mut params = json!({ "mode": "results" });
        for (key, value) in self.filters.pairs() {
            params[key] = Value::from(value);
        }
        Ok(LinkerResponse::ok()
            .data("editing", Value::Null)
            .data("savedCode", &code)
            .then(Action::toast(
                "success",
                &lang::trans(
                    locale,
                    if editing { "issue.updated" } else { "issue.created" },
                    &[("code", code.clone())],
                ),
            ))
            .then(action("state.clear", json!({ "scope": "issueForm" })))
            .then(fragment("#issue-form-host", FRAGMENT, json!({ "mode": "form" }), true))
            .then(fragment("#issue-list-results", FRAGMENT, params, false)))
    }
}
