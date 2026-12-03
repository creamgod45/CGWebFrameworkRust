//! PHP `NoteController`, `NoteViewComposer`, `NoteRequest` and `NotePolicy`: the notebook. Its
//! page logic lives in the browser's CGEvents (`Events/note.js`); writes are plain form posts.

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::view::Html;
use serde_json::{Value, json};

use crate::cg::render::{fragment_user, page_path};
use crate::lang;
use crate::models::{Note, Notebook};
use crate::pagination::{PagerRender, page_number, pager};
use crate::support::format_php_datetime;
use crate::support::search::like_pattern;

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
pub(crate) struct Filters {
    keyword: String,
    archived: bool,
    notebook: i64,
}

impl Filters {
    pub(crate) fn from(get: impl Fn(&str) -> Option<String>) -> Self {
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
        "updated_at": format_php_datetime(note.updated_at),
        "archived": note.is_archived(),
    })
}

pub(crate) async fn list_data(locale: &str, user: i64, filters: &Filters, page: u64) -> laravel::Result<Value> {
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

pub(crate) async fn find_owned(id: i64, user: i64) -> laravel::Result<Note> {
    let note = Note::find(id).await?.or_abort(404)?;
    laravel::abort_unless(note.user_id == user, 403)?;
    Ok(note)
}

pub(crate) async fn detail_view(note: &Note) -> laravel::Result<Value> {
    let books = notebooks(note.user_id).await?;
    let tags = tags_of(&[note.id]).await?;
    Ok(note_view(note, &books, &tags))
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
