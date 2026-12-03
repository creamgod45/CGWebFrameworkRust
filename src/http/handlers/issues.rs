//! HTTP handlers for reporter issue pages.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;

use crate::lang;
use crate::models::{Issue, User};
use crate::modules::issue::{self, Filters};
use crate::pagination::page_number;

#[laravel::query]
pub struct IssueIndexQuery {
    keyword: Option<String>,
    status: Option<String>,
    product: Option<String>,
    page: Option<String>,
}

fn query_filters(query: IssueIndexQuery) -> (Filters, u64) {
    (
        Filters::from(
            query.keyword.as_deref().unwrap_or_default(),
            query.status.as_deref().unwrap_or_default(),
            query.product.as_deref().unwrap_or_default(),
        ),
        page_number(query.page.as_deref()),
    )
}

/// GET /issue/index
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<IssueIndexQuery>,
) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let (filters, page) = query_filters(query);
    Ok(view(
        "pages.issue.index",
        data! {
            list => issue::list_data(&locale, &user, &filters, page).await?,
            form => issue::form_data(&locale, &user, None).await?,
        },
    )
    .with_html("linker_attrs", issue::mount(&user).await?))
}

/// GET /issue/view/{issue}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let issue = Issue::find(id).await?.or_abort(404)?;
    laravel::abort_unless(issue.can_be_viewed_by(&user).await?, 403)?;
    let locale = lang::locale(&session);
    Ok(view(
        "pages.issue.view",
        data! { issue => issue::detail_data(&locale, &issue, &user).await?, menu_detail => issue.code.clone() },
    )
    .with_html("linker_attrs", issue::mount(&user).await?))
}
