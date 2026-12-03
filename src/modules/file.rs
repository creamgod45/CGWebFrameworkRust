//! PHP `UploadController`, `UploadViewComposer`, `FileRequest` and `FilePolicy`: the uploaded
//! files list, detail page and rename form. Files are created by FileDrop's `/file-drop/complete`,
//! so there's no create action here.

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde_json::{Value, json};

use super::{fragment_user, page_number, pager};
use crate::lang;
use crate::models::{File, User};
use crate::notify::Notify;

/// The fragments' `data-render-name` (PHP: `UploadController`).
pub const FRAGMENT: &str = "file";

const PER_PAGE: u64 = 20;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\UploadController", render);
}

/// What `partials/file/list.html` reads (PHP `UploadViewComposer`): the user's files, latest first.
async fn list_data(locale: &str, user: &User, page: u64) -> laravel::Result<Value> {
    let total = File::query().filter(File::user_id.eq(user.id)).count().await?;
    let files: Vec<File> = File::query()
        .filter(File::user_id.eq(user.id))
        .order_by(col("id").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    Ok(json!({
        "files": files.iter().map(File::to_view).collect::<Vec<_>>(),
        "total": total,
        // 沒有接管：清單的注入點就是這一塊本身，點下去走一般導頁
        "pager": pager(locale, total, PER_PAGE, page, "/file/index", &[], None),
    }))
}

/// One of the user's files (PHP `FilePolicy`: only the owner may view, rename or delete).
async fn owned(id: i64, user: i64) -> laravel::Result<File> {
    let file = File::find(id).await?.or_abort(404)?;
    laravel::abort_unless(file.user_id == user, 403)?;
    Ok(file)
}

/// The detail view's data: the file, and the "missing on disk" callout.
async fn detail_data(locale: &str, file: &File) -> Value {
    let missing = !file.exists_on_disk().await;
    json!({
        "file": file.to_view(),
        "missing": missing,
        "missing_notice": missing.then(|| Notify::callout(lang::trans(locale, "file.missing", &[])).danger().stay(true).to_json(locale)),
    })
}

/// GET /file/index
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let page = page_number(query.get("page").and_then(|v| v.as_text()));
    let list = list_data(&locale, &user, page).await?;
    Ok(view("pages.file.index", data! { list => list, file => Value::Null }))
}

/// GET /file/view/{file}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let file = owned(id, user.id).await?;
    let locale = lang::locale(&session);
    Ok(view(
        "pages.file.view",
        data! { detail => detail_data(&locale, &file).await, menu_detail => file.original_name.clone() },
    ))
}

/// The render fragments (PHP `renderCallSafely`): `list`, `page`, `detail`, or the form.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    // render 端點本身是公開的，授權由這裡負責
    let user = fragment_user(&input).await?;
    let locale = lang::default_locale_for(&input);
    let mode = input.param("mode").unwrap_or("form");
    let standalone = input.method == RenderMethod::Page;

    if mode == "list" {
        let list = list_data(&locale, &user, page_number(input.param("page"))).await?;
        return view(
            "partials.file.list",
            data! { list => list, file => Value::Null, standalone => standalone, current_path => "/file/index" },
        )
        .render();
    }

    let id: i64 = input.param("id").and_then(|id| id.parse().ok()).unwrap_or(0);
    let file = if id > 0 { Some(owned(id, user.id).await?) } else { None };

    if mode == "detail" || mode == "page" {
        let file = file.ok_or_else(|| laravel::abort(404))?;
        let template = if mode == "page" {
            "partials.file.page"
        } else {
            "partials.file.detail"
        };
        return view(
            template,
            data! { detail => detail_data(&locale, &file).await, standalone => mode == "page", current_path => format!("/file/view/{}", file.id), menu_detail => file.original_name.clone() },
        )
        .render();
    }

    view("partials.file.form", data! { file => file.as_ref().map(File::to_view) }).render()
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
    let mut file = owned(id, user.id).await?;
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
    let file = owned(id, user.id).await?;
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
