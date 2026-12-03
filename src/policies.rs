//! Authorization helpers shared by the ported modules (PHP `app/Policies`).

use laravel::db::{self, col};

use crate::models::User;

/// `ISSUE_ADMIN_ROLE`, default `admin` (PHP `config('issue.admin_role')`).
fn admin_role() -> String {
    std::env::var("ISSUE_ADMIN_ROLE")
        .ok()
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "admin".to_owned())
}

/// PHP `$user->hasRole(config('issue.admin_role'))` on spatie/laravel-permission's tables.
///
/// # Errors
///
/// When the query fails.
pub async fn is_admin(user: &User) -> laravel::Result<bool> {
    let roles = db::table("roles").filter(col("name").eq(admin_role())).select(["id"]);
    let result = db::table("model_has_roles")
        .filter(col("model_id").eq(user.id) & col("model_type").eq("App\\Models\\User") & col("role_id").is_in(roles))
        .exists()
        .await;
    match result {
        // 沒有角色資料表（例如測試用的 SQLite）就是沒有管理員 —— PHP 的 IssuePolicy 在
        // User 沒有 hasRole() 時也是退回「不是管理員」
        Err(error) if missing_table(&error) => Ok(false),
        other => other,
    }
}

/// SQLite's `no such table` or PostgreSQL's `relation "…" does not exist`.
fn missing_table(error: &laravel::Error) -> bool {
    let message = error.to_string();
    message.contains("no such table") || (message.contains("relation") && message.contains("does not exist"))
}
