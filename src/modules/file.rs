//! PHP `UploadController`, `UploadViewComposer`, `FileRequest` and `FilePolicy`: the uploaded
//! files list, detail page and rename form. Files are created by FileDrop's `/file-drop/complete`,
//! so there's no create action here.

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::col;
use laravel::prelude::*;
use laravel::view::Html;
use serde_json::{Value, json};

use crate::cg::render::fragment_user;
use crate::lang;
use crate::models::{File, User};
use crate::notify::Notify;
use crate::pagination::{page_number, pager};

/// The fragments' `data-render-name` (PHP: `UploadController`).
pub const FRAGMENT: &str = "file";

const PER_PAGE: u64 = 20;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\UploadController", render);
}

/// What `partials/file/list.html` reads (PHP `UploadViewComposer`): the user's files, latest first.
pub(crate) async fn list_data(locale: &str, user: &User, page: u64) -> laravel::Result<Value> {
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
pub(crate) async fn owned(id: i64, user: i64) -> laravel::Result<File> {
    let file = File::find(id).await?.or_abort(404)?;
    laravel::abort_unless(file.user_id == user, 403)?;
    Ok(file)
}

/// The detail view's data: the file, and the "missing on disk" callout.
pub(crate) async fn detail_data(locale: &str, file: &File) -> Value {
    let missing = !file.exists_on_disk().await;
    json!({
        "file": file.to_view(),
        "missing": missing,
        "missing_notice": missing.then(|| Notify::callout(lang::trans(locale, "file.missing", &[])).danger().stay(true).to_json(locale)),
    })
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
