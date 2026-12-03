//! PHP `App\Models\Budget`: one month's budget threshold and actual value (`budgets` table).
//! `mouth` (sic) and `year` are strings like `"03"` and `"2026"`, as the PHP migration made them.

use laravel::model::model;
use laravel::time::Timestamp;

/// `budgets`
#[model(table = "budgets")]
pub struct Budget {
    pub id: i64,
    pub threshold: String,
    pub value: String,
    pub user_id: i64,
    pub mouth: String,
    pub year: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
