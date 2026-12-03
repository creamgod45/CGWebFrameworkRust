//! HTTP handlers for uploaded files.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;
use serde_json::Value;

use crate::lang;
use crate::models::User;
use crate::modules::file;
use crate::notify::Notify;
use crate::pagination::page_number;

#[laravel::query]
pub struct FileIndexQuery {
    page: Option<String>,
}

/// GET /file/index
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<FileIndexQuery>,
) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let page = page_number(query.page.as_deref());
    let list = file::list_data(&locale, &user, page).await?;
    Ok(view("pages.file.index", data! { list => list, file => Value::Null }))
}

/// GET /file/view/{file}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let file = file::owned(id, user.id).await?;
    let locale = lang::locale(&session);
    Ok(view(
        "pages.file.view",
        data! { detail => file::detail_data(&locale, &file).await, menu_detail => file.original_name.clone() },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct FileForm {
    #[serde(default)]
    original_name: String,
}

/// POST /file/update/{file}: renames only; the stored filename is random and stays.
pub async fn update(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<FileForm>,
) -> laravel::Result<Redirect> {
    let mut file = file::owned(id, user.id).await?;
    let locale = lang::locale(&session);
    let name = form.original_name.trim().to_owned();
    let attribute = lang::trans(&locale, "file.fields.name", &[]);
    if name.is_empty() {
        laravel::validation::invalid!(original_name => lang::trans(&locale, "validation.required", &[("attribute", attribute)]));
    }
    if name.chars().count() > 255 {
        laravel::validation::invalid!(original_name => lang::trans(&locale, "validation.max.string", &[("attribute", attribute), ("max", "255".to_owned())]));
    }
    laravel::model::update!(file { original_name: name }).await?;
    Notify::toast(lang::trans(
        &locale,
        "file.updated",
        &[("name", file.original_name.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::to("/file/index"))
}

/// POST /file/delete/{file}
pub async fn destroy(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let file = file::owned(id, user.id).await?;
    let name = file.original_name.clone();
    // 先刪磁碟再刪資料列：反過來的話失敗會留下查不到的孤兒檔
    crate::storage::delete_public(&file.path).await;
    file.delete().await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(&locale, "file.deleted", &[("name", name)]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/file/index"))
}
