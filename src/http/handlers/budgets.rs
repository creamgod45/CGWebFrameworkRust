//! HTTP handler for the budget dashboard.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;

use crate::lang;
use crate::models::User;
use crate::modules::budget;

/// GET /budget/index
pub async fn index(user: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    Ok(view(
        "pages.budget.index",
        data! { budget => budget::page_data(&locale, &user).await? },
    )
    .with_html("linker_attrs", budget::mount(&user).await?))
}
