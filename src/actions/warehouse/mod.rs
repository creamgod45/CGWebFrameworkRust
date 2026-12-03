//! PHP `App\Services\Warehouse\{InventoryService, MaterialRequestService, ProductionService}`.
//!
//! Every state change locks its rows and runs inside a transaction (the callers wrap these in
//! [`atomically`]). A business rule that fails returns an [`InvalidInput`] error, which rolls the
//! transaction back like PHP's `ValidationException`; form posts redirect back with it, and the
//! Linker turns it into field errors.

use laravel::time::civil::Date;
use laravel::validation::InvalidInput;

/// A field error that rolls the transaction back.
pub fn invalid(field: &str, message: impl Into<String>) -> laravel::Error {
    InvalidInput::new().with(field, message.into()).into()
}

/// Runs the body in a transaction, retried up to 3 times on deadlocks (PHP `DB::transaction(…, 3)`).
/// An `Err` from the body rolls everything back.
macro_rules! atomically {
    ($body:expr) => {
        laravel::db::transaction_with_attempts(3, async |_| $body).await
    };
}
pub(crate) use atomically;

pub(super) fn expect(status: &str, allowed: &[&str], message: &str) -> laravel::Result<()> {
    if allowed.contains(&status) {
        Ok(())
    } else {
        Err(invalid("status", message))
    }
}

/// Today in the app's time zone.
pub fn today() -> Date {
    cg_component::php::now().date()
}

/// A source document a movement points at (PHP morph class and key).
#[derive(Clone, Copy)]
pub struct Reference<'a> {
    pub class: &'a str,
    pub id: i64,
}

impl<'a> Reference<'a> {
    pub const fn material_request(id: i64) -> Self {
        Self {
            class: "App\\Models\\MaterialRequest",
            id,
        }
    }

    pub const fn production_order(id: i64) -> Self {
        Self {
            class: "App\\Models\\ProductionOrder",
            id,
        }
    }
}

/// What a movement records besides the stock and quantity.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub user: Option<i64>,
    pub note: &'a str,
    pub reference: Option<Reference<'a>>,
    pub r#type: &'a str,
}

mod inventory;
mod material_requests;
mod production_orders;

pub use inventory::{adjust_to, issue, receive, receive_for_user};
pub use material_requests::{approve_request, cancel_request, issue_request, reject_request, submit_request};
pub use production_orders::{cancel_order, complete_order, release_order, start_order};
