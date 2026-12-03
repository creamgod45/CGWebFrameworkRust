//! PHP `NoteController`, `NoteViewComposer`, `NoteRequest` and `NotePolicy`: the notebook. Its
//! page logic lives in the browser's CGEvents (`Events/note.js`); writes are plain form posts.

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::validation::invalid;
use laravel::view::{Html, View};
use serde_json::{Value, json};

use super::{PagerRender, fragment_user, like_pattern, page_number, page_path, pager};
use crate::lang;
use crate::models::{Note, NoteTag, Notebook, User};
use crate::notify::Notify;

/// The fragments' `data-render-name`; `Events/note.js` calls the PHP class name, an alias.
pub const FRAGMENT: &str = "note";
const PHP_NAME: &str = "App\\Http\\Controllers\\NoteController";
const PER_PAGE: u64 = 20;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register(PHP_NAME, render);
}

/// The list filters (PHP `NoteViewComposer`), from the query string or the fragment's params.
#[derive(Clone, Debug, Default)]
struct Filters {
    keyword: String,
    archived: bool,
    notebook: i64,
}

impl Filters {
    fn from(get: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            keyword: get("keyword").unwrap_or_default(),
            archived: matches!(get("archived").as_deref(), Some("1" | "true" | "on" | "yes")),
            notebook: get("notebook").and_then(|n| n.trim().parse().ok()).unwrap_or(0),
        }
    }

    fn keep(&self) -> Vec<(&'static str, String)> {
        vec![
            ("keyword", self.keyword.clone()),
            (
                "notebook",
                if self.notebook > 0 {
                    self.notebook.to_string()
                } else {
                    String::new()
                },
            ),
            ("archived", if self.archived { "1".to_owned() } else { String::new() }),
        ]
    }
}

fn query(user: i64, filters: &Filters) -> db::Builder<Note> {
    let mut query = Note::query().filter(Note::user_id.eq(user));
    query = if filters.archived {
        query.filter(!Note::archived_at.is_null())
    } else {
        query.filter(Note::archived_at.is_null())
    };
    let keyword = filters.keyword.trim();
    if !keyword.is_empty() {
        let pattern = like_pattern(keyword);
        query = query.filter(col("title").like_case_sensitive(&pattern) | col("body").like_case_sensitive(&pattern));
    }
    if filters.notebook > 0 {
        query = query.filter(Note::notebook_id.eq(filters.notebook));
    }
    query
}

async fn notebooks(user: i64) -> laravel::Result<Vec<Notebook>> {
    Notebook::query()
        .filter(Notebook::user_id.eq(user))
        .order_by(Notebook::name)
        .get()
        .await
}

/// Tag names per note id.
async fn tags_of(note_ids: &[i64]) -> laravel::Result<Vec<(i64, String)>> {
    if note_ids.is_empty() {
        return Ok(Vec::new());
    }
    #[derive(db::FromRow)]
    struct Row {
        note_id: i64,
        name: String,
    }
    let rows: Vec<Row> = db::table("pivot_note_tag")
        .join("note_tag", col("note_tag.id").eq(col("pivot_note_tag.note_tag_id")))
        .filter(col("pivot_note_tag.note_id").is_in(note_ids))
        .order_by("note_tag.id")
        .select(["pivot_note_tag.note_id", "note_tag.name"])
        .get()
        .await?;
    Ok(rows.into_iter().map(|row| (row.note_id, row.name)).collect())
}

fn format_time(time: Option<laravel::time::Timestamp>) -> String {
    time.map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), "Y-m-d H:i"))
        .unwrap_or_default()
}

/// A note as the views read it, with its notebook and tags.
fn note_view(note: &Note, notebooks: &[Notebook], tags: &[(i64, String)]) -> Value {
    let notebook = note.notebook_id.and_then(|id| notebooks.iter().find(|n| n.id == id));
    json!({
        "id": note.id,
        "title": note.title,
        "body": note.body.clone().unwrap_or_default(),
        "excerpt": note.excerpt(),
        "pinned": note.pinned,
        "notebook_id": note.notebook_id,
        "notebook": notebook.map(|n| json!({ "name": n.name, "color": n.color })),
        "tags": tags.iter().filter(|(id, _)| *id == note.id).map(|(_, name)| name.clone()).collect::<Vec<_>>(),
        "updated_at": format_time(note.updated_at),
        "archived": note.is_archived(),
    })
}

async fn list_data(locale: &str, user: i64, filters: &Filters, page: u64) -> laravel::Result<Value> {
    let total = query(user, filters).count().await?;
    let notes: Vec<Note> = query(user, filters)
        .order_by(col("pinned").desc())
        .order_by(col("updated_at").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    let books = notebooks(user).await?;
    let tags = tags_of(&notes.iter().map(|n| n.id).collect::<Vec<_>>()).await?;
    let render = PagerRender {
        name: FRAGMENT,
        params: vec![("mode", "results".to_owned())],
        target: "#note-list-results",
    };
    Ok(json!({
        "notes": notes.iter().map(|n| note_view(n, &books, &tags)).collect::<Vec<_>>(),
        "total": total,
        "pager": pager(locale, total, PER_PAGE, page, "/note/index", &filters.keep(), Some(&render)),
        "notebooks": books.iter().map(|b| json!({ "id": b.id, "name": b.name })).collect::<Vec<_>>(),
        "filters": { "keyword": filters.keyword, "archived": filters.archived, "notebook": filters.notebook, "compact": false },
    }))
}

async fn find_owned(id: i64, user: i64) -> laravel::Result<Note> {
    let note = Note::find(id).await?.or_abort(404)?;
    laravel::abort_unless(note.user_id == user, 403)?;
    Ok(note)
}

async fn detail_view(note: &Note) -> laravel::Result<Value> {
    let books = notebooks(note.user_id).await?;
    let tags = tags_of(&[note.id]).await?;
    Ok(note_view(note, &books, &tags))
}

/// GET /note/index
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let get = |key: &str| query.get(key).and_then(|v| v.as_text()).map(str::to_owned);
    let filters = Filters::from(get);
    let list = list_data(
        &lang::locale(&session),
        user.id,
        &filters,
        page_number(get("page").as_deref()),
    )
    .await?;
    Ok(view("pages.note.index", data! { list => list }))
}

/// GET /note/view/{note}
pub async fn show(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<View> {
    let note = find_owned(id, user.id).await?;
    Ok(view("pages.note.view", data! { note => detail_view(&note).await? }))
}

/// The render fragments: `results`, `list`, `detail`, `page`, or the form (with `id` to edit).
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    let locale = lang::default_locale_for(&input);
    let mode = input.param("mode").unwrap_or("form");
    let filters = Filters::from(|key| input.param(key).map(str::to_owned));
    let path = page_path(&input, "/note/index");

    if mode == "results" || mode == "list" {
        let list = list_data(&locale, user.id, &filters, page_number(input.param("page"))).await?;
        let template = if mode == "results" {
            "partials.note.results"
        } else {
            "partials.note.list"
        };
        return view(
            template,
            data! { list => list, standalone => input.method == RenderMethod::Page, current_path => path },
        )
        .render();
    }

    let id: i64 = input.param("id").and_then(|id| id.parse().ok()).unwrap_or(0);
    let note = if id > 0 {
        Some(find_owned(id, user.id).await?)
    } else {
        None
    };

    if mode == "detail" || mode == "page" {
        let note = note.ok_or_else(|| laravel::abort(404))?;
        let template = if mode == "page" {
            "partials.note.page"
        } else {
            "partials.note.detail"
        };
        return view(
            template,
            data! { note => detail_view(&note).await?, standalone => mode == "page", current_path => path },
        )
        .render();
    }

    let books: Vec<Value> = notebooks(user.id)
        .await?
        .iter()
        .map(|b| json!({ "id": b.id, "name": b.name }))
        .collect();
    let note = match &note {
        Some(note) => Some(detail_view(note).await?),
        None => None,
    };
    view("partials.note.form", data! { note => note, notebooks => books }).render()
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
    let mut note = find_owned(id, user.id).await?;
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
    let mut note = find_owned(id, user.id).await?;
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
    let note = find_owned(id, user.id).await?;
    let title = note.title.clone();
    // pivot_note_tag 靠外鍵 cascade 清掉
    note.delete().await?;
    Notify::toast(lang::trans(&locale, "note.deleted", &[("title", title)]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/note/index"))
}
