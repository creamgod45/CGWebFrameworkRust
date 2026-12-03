//! PHP `TicketSeeder`: creates 100 sample tickets for user #1 (or the first user).
//!
//! ```text
//! cargo run -- db:seed ticket
//! ```

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::Timestamp;

use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES};
use crate::models::{Ticket, User};

#[seeder(without_events)]
pub async fn ticket() -> laravel::Result<()> {
    let user_id = match User::find(1).await? {
        Some(user) => user.id,
        None => match User::query().order_by(User::id.asc()).first().await? {
            Some(user) => user.id,
            None => return Ok(()),
        },
    };

    for i in 0..100usize {
        let code = Ticket::next_code().await?;
        let product = PRODUCTS[i % PRODUCTS.len()];
        let category = CATEGORIES[i % CATEGORIES.len()];
        let status = STATUSES[i % STATUSES.len()];
        let closed_at = (status == "closed").then(laravel::now);

        create!(Ticket {
            code,
            title: format!("Sample Ticket #{}", i + 1),
            description: Some(format!("Seeded ticket description for item #{}.", i + 1)),
            product,
            category,
            status,
            user_id,
            enable: true,
            assign_user_id: None::<i64>,
            closed_at,
            deleted_at: None::<Timestamp>,
        })
        .await?;
    }

    Ok(())
}
