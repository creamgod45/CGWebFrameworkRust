//! HTTP handlers and form actions for notes.

use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::validation::invalid;
use laravel::view::View;

use crate::lang;
use crate::models::{Note, NoteTag, Notebook, User};
use crate::modules::note::{self, Filters};
use crate::notify::Notify;
use crate::pagination::page_number;

#[laravel::query]
pub struct NoteIndexQuery {
    keyword: Option<String>,
    archived: Option<String>,
    notebook: Option<String>,
    page: Option<String>,
}

/// GET /note/index
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<NoteIndexQuery>,
) -> laravel::Result<View> {
    let get = |key: &str| match key {
        "keyword" => query.keyword.clone(),
        "archived" => query.archived.clone(),
        "notebook" => query.notebook.clone(),
        _ => None,
    };
    let filters = Filters::from(get);
    let list = note::list_data(
        &lang::locale(&session),
        user.id,
        &filters,
        page_number(query.page.as_deref()),
    )
    .await?;
    Ok(view("pages.note.index", data! { list => list }))
}

/// GET /note/view/{note}
pub async fn show(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<View> {
    let note = note::find_owned(id, user.id).await?;
    Ok(view(
        "pages.note.view",
        data! { note => note::detail_view(&note).await? },
    ))
}

// ---------------------------------------------------------------- form posts

#[laravel::input]
#[validate(authenticated)]
pub struct NoteForm {
    #[validate(required, max_length(128))]
    title: String,
    #[serde(default)]
    #[validate(max_length(16000))]
    body: Option<String>,
    #[serde(default)]
    notebook_id: Option<i64>,
    #[serde(default)]
    pinned: Option<String>,
    #[serde(default)]
    tags: Option<String>,
}

/// 前端送逗號分隔字串，拆成最多 10 個、各 32 字、大小寫不同視為同一個的標籤。
fn split_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text.split([',', '，']) {
        let tag: String = tag.chars().take(32).collect::<String>().trim().to_owned();
        if !tag.is_empty() && !tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
            tags.push(tag);
        }
    }
    tags
}

async fn validate(form: &NoteForm, user: i64, locale: &str) -> laravel::Result<Vec<String>> {
    if let Some(notebook) = form.notebook_id {
        // 只能指定自己的分類
        let owned = Notebook::query()
            .filter(Notebook::id.eq(notebook) & Notebook::user_id.eq(user))
            .exists()
            .await?;
        if !owned {
            invalid!(notebook_id => lang::trans(locale, "validation.exists", &[("attribute", "notebook id".to_owned())]));
        }
    }
    let tags = split_tags(form.tags.as_deref().unwrap_or_default());
    if tags.len() > 10 {
        invalid!(tags => lang::trans(locale, "validation.max.array", &[("attribute", "tags".to_owned()), ("max", "10".to_owned())]));
    }
    Ok(tags)
}

/// Tag names → ids, creating the missing ones (unique per user), then syncs the pivot.
async fn sync_tags(note: &Note, names: &[String]) -> laravel::Result<()> {
    let mut ids = Vec::new();
    for name in names {
        let existing = NoteTag::query()
            .filter(NoteTag::user_id.eq(note.user_id) & NoteTag::name.eq(name.as_str()))
            .first()
            .await?;
        let tag = match existing {
            Some(tag) => tag,
            None => match create!(NoteTag {
                user_id: note.user_id,
                name: name.clone()
            })
            .await
            {
                Ok(tag) => tag,
                // 別的請求在這兩行之間搶先建好了
                Err(_) => NoteTag::query()
                    .filter(NoteTag::user_id.eq(note.user_id) & NoteTag::name.eq(name.as_str()))
                    .first()
                    .await?
                    .or_abort(500)?,
            },
        };
        ids.push(tag.id);
    }
    db::table("pivot_note_tag")
        .filter(col("note_id").eq(note.id))
        .delete()
        .await?;
    for id in ids {
        db::table("pivot_note_tag")
            .insert(db::values! { note_id: note.id, note_tag_id: id })
            .await?;
    }
    Ok(())
}

fn pinned(form: &NoteForm) -> bool {
    matches!(form.pinned.as_deref(), Some("1" | "true" | "on" | "yes"))
}

/// POST /note/create
pub async fn store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<NoteForm>,
) -> laravel::Result<Redirect> {
    let locale = lang::locale(&session);
    let tags = validate(&form, user.id, &locale).await?;
    let note = create!(Note {
        user_id: user.id,
        notebook_id: form.notebook_id,
        title: form.title.clone(),
        body: form.body.clone(),
        pinned: pinned(&form),
        archived_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    sync_tags(&note, &tags).await?;
    Notify::toast(lang::trans(&locale, "note.created", &[("title", note.title.clone())]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/note/index"))
}

/// POST /note/update/{note}
pub async fn update(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<NoteForm>,
) -> laravel::Result<Redirect> {
    let locale = lang::locale(&session);
    let mut note = note::find_owned(id, user.id).await?;
    let tags = validate(&form, user.id, &locale).await?;
    let is_pinned = pinned(&form);
    laravel::model::update!(note {
        title: form.title.clone(),
        body: form.body.clone(),
        notebook_id: form.notebook_id,
        pinned: is_pinned
    })
    .await?;
    sync_tags(&note, &tags).await?;
    Notify::toast(lang::trans(&locale, "note.updated", &[("title", note.title.clone())]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/note/index"))
}

/// POST /note/archive/{note}: toggles archiving.
pub async fn archive(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let locale = lang::locale(&session);
    let mut note = note::find_owned(id, user.id).await?;
    let archived_at = if note.is_archived() {
        None
    } else {
        Some(laravel::time::Timestamp::now())
    };
    laravel::model::update!(note { archived_at }).await?;
    let key = if note.is_archived() {
        "note.archived"
    } else {
        "note.unarchived"
    };
    Notify::toast(lang::trans(&locale, key, &[("title", note.title.clone())]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/note/index"))
}

/// POST /note/delete/{note}
pub async fn destroy(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let locale = lang::locale(&session);
    let note = note::find_owned(id, user.id).await?;
    let title = note.title.clone();
    // pivot_note_tag 靠外鍵 cascade 清掉
    note.delete().await?;
    Notify::toast(lang::trans(&locale, "note.deleted", &[("title", title)]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/note/index"))
}
