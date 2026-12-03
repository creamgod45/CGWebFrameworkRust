//! PHP `App\Models\File`: an uploaded file (`file` table).

use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::{Value, json};

#[model(table = "file")]
pub struct File {
    pub id: i64,
    pub r#type: String,
    pub disk: String,
    pub path: String,
    pub filename: String,
    pub extension: String,
    pub store_name: String,
    pub original_name: String,
    pub size: String,
    pub mime_type: String,
    pub user_id: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl File {
    /// The public URL.
    #[must_use]
    pub fn url(&self) -> Option<String> {
        (!self.path.is_empty() && !self.disk.is_empty())
            .then(|| format!("/storage/{}", self.path.trim_start_matches('/')))
    }

    /// `1.5 MB` (PHP `human_size`).
    #[must_use]
    pub fn human_size(&self) -> String {
        human_size(self.size.parse::<f64>().unwrap_or(0.0))
    }

    /// Whether the file is still on disk (PHP `exists()`).
    pub async fn exists_on_disk(&self) -> bool {
        if self.path.is_empty() {
            return false;
        }
        match laravel::storage::disk(&self.disk) {
            Ok(disk) => disk.exists(&self.path).await.unwrap_or(false),
            Err(_) => false,
        }
    }

    /// What the file views read.
    #[must_use]
    pub fn to_view(&self) -> Value {
        json!({
            "id": self.id,
            "type": self.r#type,
            "disk": self.disk,
            "filename": self.filename,
            "extension": self.extension,
            "extension_upper": if self.extension.is_empty() { "?".to_owned() } else { self.extension.to_uppercase() },
            "original_name": self.original_name,
            "mime_type": self.mime_type,
            "human_size": self.human_size(),
            "url": self.url(),
            "created_at": self.created_at.map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), "Y-m-d H:i")),
        })
    }

    /// What `FileDropBuilder::existing()` takes (PHP `toFileDropArray`).
    #[must_use]
    pub fn to_file_drop(&self) -> Value {
        json!({
            "id": self.id,
            "name": if self.original_name.is_empty() { &self.filename } else { &self.original_name },
            "size": self.size.parse::<i64>().unwrap_or(0),
            "mime": self.mime_type,
            "url": self.url(),
        })
    }
}

/// `1.5 MB`: whole bytes, else one decimal.
#[must_use]
pub fn human_size(bytes: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", value as i64, units[unit])
    } else {
        format!(
            "{} {}",
            cg_component::php::float_string(cg_component::php::round(value, 1)),
            units[unit]
        )
    }
}
