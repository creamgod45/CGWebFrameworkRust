mod ticket;
mod warehouse_management;
mod warehouse_transfer_demo;

pub use ticket::ticket;
pub use warehouse_management::warehouse_management;
pub use warehouse_transfer_demo::warehouse_transfer_demo;

use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    User::first_or_create(
        User::email.eq("test@example.com"),
        create!(User {
            name: "Test User",
            username: Some("testuser"),
            email_verified_at: Some(laravel::now()),
            password: laravel::hash::make("password").await?,
            ..
        }),
    )
    .await?;

    warehouse_transfer_demo().await?;
    warehouse_management().await?;

    Ok(())
}
