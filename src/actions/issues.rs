//! Reusable issue workflows shared by HTTP and Linker adapters.

use laravel::db::{self, col};
use laravel::model::create;
use serde_json::{Map, Value, json};

use crate::lang;
use crate::models::{File, Issue, User};

// ---------------------------------------------------------------- issue operations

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
        crate::modules::issue::label(locale, "product", &issue.product),
        crate::modules::issue::label(locale, "product", &data.product),
    );
    record(
        "category",
        crate::modules::issue::label(locale, "category", &issue.category),
        crate::modules::issue::label(locale, "category", &data.category),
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
        json!({ "status": { "from": crate::modules::issue::label(locale, "status", &from), "to": crate::modules::issue::label(locale, "status", target) } }),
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
        json!({ "status": { "from": crate::modules::issue::label(locale, "status", &from), "to": crate::modules::issue::label(locale, "status", target) } }),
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
    let names = crate::modules::issue::user_names(&fresh).await?;
    let joined = fresh
        .iter()
        .filter_map(|id| names.get(id).cloned())
        .collect::<Vec<_>>()
        .join("、");
    revise(issue, actor, json!({ "assignees": { "from": "", "to": joined } }), None).await?;
    Ok(fresh.len())
}
