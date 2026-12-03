//! HTTP handlers for tickets.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;

use crate::lang;
use crate::models::User;
use crate::modules::{issue::Filters, ticket};
use crate::pagination::page_number;

#[laravel::query]
pub struct TicketIndexQuery {
    keyword: Option<String>,
    status: Option<String>,
    product: Option<String>,
    page: Option<String>,
}

/// GET /ticket/index
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<TicketIndexQuery>,
) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let filters = Filters::from(
        query.keyword.as_deref().unwrap_or_default(),
        query.status.as_deref().unwrap_or_default(),
        query.product.as_deref().unwrap_or_default(),
    );
    Ok(view(
        "pages.ticket.index",
        data! {
            list => ticket::list_data(&locale, &user, &filters, page_number(query.page.as_deref())).await?,
            server_wizard => ticket::wizard_data(&locale, "server"),
            local_wizard => ticket::wizard_data(&locale, "local"),
        },
    )
    .with_html("linker_attrs", ticket::mount(&user).await?))
}

/// GET /ticket/view/{ticket}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let ticket = ticket::find(id).await?.or_abort(404)?;
    laravel::abort_unless(ticket::owns(&user, &ticket), 403)?;
    let locale = lang::locale(&session);
    Ok(view("pages.ticket.view", data! { ticket => ticket::detail_data(&locale, &ticket).await?, standalone => true, menu_detail => ticket.code.clone() })
        .with_html("linker_attrs", ticket::mount(&user).await?))
}
