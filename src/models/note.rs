//! PHP `App\Models\Note`, `Notebook` and `NoteTag`.

use laravel::model::model;
use laravel::time::Timestamp;

/// `note`
#[model(table = "note")]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    pub notebook_id: Option<i64>,
    pub title: String,
    pub body: Option<String>,
    #[default]
    pub pinned: bool,
    pub archived_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Note {
    /// The body on one line, cut to 120 display columns (PHP `excerpt()`).
    #[must_use]
    pub fn excerpt(&self) -> String {
        let flat = self
            .body
            .as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        cg_component::php::str_limit(&flat, 120, "...")
    }

    #[must_use]
    pub const fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }
}

/// `notebook`
#[model(table = "notebook")]
pub struct Notebook {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    #[default]
    pub color: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `note_tag`
#[model(table = "note_tag")]
pub struct NoteTag {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
