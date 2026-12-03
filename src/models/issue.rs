//! PHP `App\Models\Issue`, `IssueRevision`, `IssueComment` and the `IssueStatus`,
//! `IssueProduct`, `IssueCategory` enums.

use laravel::db::{self, col};
use laravel::model::model;
use laravel::time::Timestamp;

use super::User;

/// `issue`
#[model(table = "issue")]
pub struct Issue {
    pub id: i64,
    pub code: String,
    pub user_id: i64,
    pub customer_id: Option<i64>,
    pub handler_id: Option<i64>,
    pub product: String,
    pub category: String,
    #[default]
    pub status: String,
    pub subject: String,
    pub description: String,
    pub closed_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `IssueStatus` values, in declaration order.
pub const STATUSES: [&str; 5] = ["open", "progress", "pending", "resolved", "closed"];
/// `IssueProduct` values.
pub const PRODUCTS: [&str; 4] = ["core", "portal", "mobile", "integration"];
/// `IssueCategory` values.
pub const CATEGORIES: [&str; 5] = ["bug", "question", "feature", "billing", "other"];

/// The statuses a reporter may move to (PHP `allowedForReporter`): send more information
/// (back to open) or confirm closing.
#[must_use]
pub fn allowed_for_reporter(status: &str) -> &'static [&'static str] {
    match status {
        "pending" => &["open"],
        "resolved" => &["closed", "open"],
        _ => &[],
    }
}

/// The statuses a handler may move to (PHP `allowedForHandler`).
#[must_use]
pub fn allowed_for_handler(status: &str) -> &'static [&'static str] {
    match status {
        "open" => &["progress", "pending", "resolved"],
        "progress" => &["pending", "resolved"],
        "pending" => &["progress", "resolved"],
        "resolved" => &["closed", "progress"],
        "closed" => &["open"],
        _ => &[],
    }
}

impl Issue {
    /// `ISS-000042` from the table's current max id + 1: deleted issues never free a number. The
    /// unique index catches concurrent collisions (see the service's retry).
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn next_code() -> laravel::Result<String> {
        let max: Option<i64> = db::table("issue").max("id").await?;
        Ok(format!("ISS-{:06}", max.unwrap_or(0) + 1))
    }

    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.status == "closed"
    }

    pub async fn can_be_viewed_by(&self, user: &User) -> laravel::Result<bool> {
        Ok(self.involves(user.id).await? || user.is_admin().await?)
    }

    pub async fn can_be_updated_by(&self, user: &User) -> laravel::Result<bool> {
        Ok(user.is_admin().await? || (self.user_id == user.id && !self.is_closed()))
    }

    pub async fn can_be_transitioned_by(&self, user: &User) -> laravel::Result<bool> {
        self.can_be_viewed_by(user).await
    }

    pub async fn can_be_commented_on_by(&self, user: &User) -> laravel::Result<bool> {
        Ok(!self.is_closed() && self.can_be_viewed_by(user).await?)
    }

    pub async fn can_be_viewed_internally_by(&self, user: &User) -> laravel::Result<bool> {
        Ok(user.is_admin().await? || self.handler_id == Some(user.id) || self.is_assignee(user.id).await?)
    }

    pub async fn can_be_assigned_by(&self, user: &User) -> laravel::Result<bool> {
        Ok(self.handler_id == Some(user.id) || user.is_admin().await?)
    }

    /// The state machine lives on the server: whatever the browser sends passes through here.
    #[must_use]
    pub fn can_transition_to(&self, target: &str, as_handler: bool) -> bool {
        let allowed = if as_handler {
            allowed_for_handler(&self.status)
        } else {
            allowed_for_reporter(&self.status)
        };
        allowed.contains(&target)
    }

    /// The description on one line, cut to `length` display columns.
    #[must_use]
    pub fn excerpt(&self, length: usize) -> String {
        let flat = self.description.split_whitespace().collect::<Vec<_>>().join(" ");
        cg_component::php::str_limit(&flat, length, "...")
    }

    /// Whether `user` is the current handler or has been an assignee.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn is_assignee(&self, user: i64) -> laravel::Result<bool> {
        db::table("pivot_issue_assignee")
            .filter(col("issue_id").eq(self.id) & col("user_id").eq(user))
            .exists()
            .await
    }

    /// PHP `IssuePolicy::involved`: the reporter, the handler or an assignee.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn involves(&self, user: i64) -> laravel::Result<bool> {
        Ok(self.user_id == user || self.handler_id == Some(user) || self.is_assignee(user).await?)
    }
}

/// An `issue_revision` row.
#[derive(Debug, db::FromRow)]
pub struct IssueRevision {
    pub id: i64,
    pub user_name: String,
    pub changes: db::Json<serde_json::Value>,
    pub note: Option<String>,
    pub created_at: Option<Timestamp>,
}

/// An `issue_comment` row.
#[derive(Debug, db::FromRow)]
pub struct IssueComment {
    pub id: i64,
    pub user_name: String,
    pub body: String,
    pub internal: bool,
    pub created_at: Option<Timestamp>,
}
