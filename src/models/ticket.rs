//! PHP `App\Models\Ticket` (`tickets`, soft-deleted). Product, category and status share the
//! issue enums: the migration's values are identical.

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;

/// `tickets`
#[model(table = "tickets")]
pub struct Ticket {
    pub id: i64,
    pub code: String,
    pub title: String,
    pub description: Option<String>,
    pub product: String,
    pub category: String,
    #[default]
    pub status: String,
    pub user_id: i64,
    pub enable: bool,
    pub assign_user_id: Option<i64>,
    pub closed_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
}

impl Ticket {
    /// `TICKET-000042` from the max id + 1 (PHP `TicketObserver::creating`).
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn next_code() -> laravel::Result<String> {
        let max: Option<i64> = db::table("tickets").max("id").await?;
        Ok(format!("TICKET-{:06}", max.unwrap_or(0) + 1))
    }
}
