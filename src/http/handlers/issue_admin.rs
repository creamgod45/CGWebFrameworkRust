//! HTTP handler for the administrator issue table.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;

use crate::lang;
use crate::models::User;
use crate::modules::issue_admin::{self, TableState};

#[laravel::query]
pub struct IssueAdminIndexQuery {
    keyword: Option<String>,
    status: Option<String>,
    product: Option<String>,
    handler: Option<String>,
    sort: Option<String>,
    dir: Option<String>,
    page: Option<String>,
}

/// GET /admin/issue
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<IssueAdminIndexQuery>,
) -> laravel::Result<View> {
    laravel::abort_unless(user.is_admin().await?, 403)?;
    let locale = lang::locale(&session);
    let state = TableState::from_param(|key| match key {
        "keyword" => query.keyword.clone(),
        "status" => query.status.clone(),
        "product" => query.product.clone(),
        "handler" => query.handler.clone(),
        "sort" => query.sort.clone(),
        "dir" => query.dir.clone(),
        "page" => query.page.clone(),
        _ => None,
    });
    Ok(view(
        "pages.admin.issue.index",
        data! { table => issue_admin::table_data(&locale, &user, &state).await? },
    )
    .with_html("linker_attrs", issue_admin::mount(&user).await?))
}
