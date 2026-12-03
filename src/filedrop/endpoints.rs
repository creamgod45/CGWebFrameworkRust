//! The chunked upload endpoints (PHP `HandlesFileDropUploads`): init → chunk… → complete, plus
//! abort, remove and status. Chunks are appended to a temp file on disk, never held in memory;
//! each chunk's offset must equal the temp file's length, which rejects reordering and replays.

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::auth::Authenticated;
use laravel::http::{StatusCode, UploadedFile};
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use super::token;
use crate::models::{File, User};
use crate::storage::{public_path, public_url};

const TEMP_DIR: &str = "filedrop/tmp";
const TARGET_DIR: &str = "filedrop/files";
const DISK: &str = "public";

/// 2GB，實際限制由前端設定與反向代理決定
const MAX_BYTES: u64 = 2_147_483_648;

/// Chunks being processed right now (PHP keeps it in the cache across FPM workers; this server
/// is one process).
static INFLIGHT: AtomicUsize = AtomicUsize::new(0);

/// `FILEDROP_CAPACITY`, default 8.
fn capacity() -> usize {
    std::env::var("FILEDROP_CAPACITY")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(8)
}

fn json_status(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

fn temp_path(upload_id: &str) -> std::path::PathBuf {
    public_path(&format!("{TEMP_DIR}/{upload_id}.part"))
}

async fn ensure_directory(relative: &str) -> laravel::Result<()> {
    tokio::fs::create_dir_all(public_path(relative))
        .await
        .map_err(|error| laravel::Error::msg(format!("cannot create directory: {error}")))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Init {
    #[validate(required, max_length(255))]
    name: String,
    #[validate(required)]
    size: u64,
    #[serde(default)]
    #[validate(max_length(191))]
    mime: Option<String>,
}

/// Opens an upload: the name, size and type go in the ticket, so chunks needn't be trusted.
pub async fn init(session: Session, user: Authenticated<User>, Valid(input): Valid<Init>) -> laravel::Result<Response> {
    if input.size > MAX_BYTES {
        laravel::validation::invalid!(size => format!("The size field must not be greater than {MAX_BYTES}."));
    }
    let (upload_id, token) = token::issue(
        &session,
        json!({
            "name": input.name,
            "size": input.size,
            "mime": input.mime.filter(|m| !m.is_empty()).unwrap_or_else(|| "application/octet-stream".to_owned()),
            "user_id": user.id,
        }),
    );
    ensure_directory(TEMP_DIR).await?;
    Ok(Json(json!({ "uploadId": upload_id, "token": token, "offset": 0 })).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Chunk {
    #[serde(rename = "uploadId")]
    #[validate(required, uuid)]
    upload_id: String,
    #[validate(required)]
    token: String,
    #[validate(required)]
    offset: u64,
    #[validate(required)]
    chunk: UploadedFile,
}

/// Appends one chunk. A wrong offset answers 409 with the real one, so the browser resumes.
pub async fn chunk(session: Session, Valid(input): Valid<Chunk>) -> laravel::Result<Response> {
    let Some(ticket) = token::verify(&session, &input.upload_id, &input.token) else {
        return Ok(json_status(
            StatusCode::FORBIDDEN,
            json!({ "message": "invalid upload ticket" }),
        ));
    };
    let path = temp_path(&input.upload_id);
    let current = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
    if input.offset != current {
        return Ok(json_status(
            StatusCode::CONFLICT,
            json!({ "message": "offset mismatch", "offset": current }),
        ));
    }
    let declared = ticket["meta"]["size"].as_u64().unwrap_or(0);
    if current + input.chunk.size() > declared {
        return Ok(json_status(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "message": "chunk exceeds declared size" }),
        ));
    }

    INFLIGHT.fetch_add(1, Ordering::SeqCst);
    let appended = async {
        let mut source = tokio::fs::File::open(input.chunk.path()).await?;
        let mut target = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .await?;
        tokio::io::copy(&mut source, &mut target).await?;
        target.flush().await?;
        tokio::fs::metadata(&path).await.map(|m| m.len())
    }
    .await;
    // 例外時也要減回去，否則計數器永久偏高
    INFLIGHT.fetch_sub(1, Ordering::SeqCst);
    let received = appended.map_err(|error| laravel::Error::msg(format!("cannot append upload chunk: {error}")))?;

    token::advance(&session, &input.upload_id, received);
    let inflight = INFLIGHT.load(Ordering::SeqCst);
    Ok(Json(json!({
        "offset": received,
        "done": received >= declared,
        "inflight": inflight,
        "busy": inflight >= capacity(),
    }))
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Complete {
    #[serde(rename = "uploadId")]
    #[validate(required, uuid)]
    upload_id: String,
    #[validate(required)]
    token: String,
    #[serde(default, rename = "displayName")]
    #[validate(max_length(255))]
    display_name: Option<String>,
}

/// The `file.type` enum from a MIME type.
fn file_type(mime: &str) -> &'static str {
    if mime.starts_with("image/") {
        "image"
    } else if mime.starts_with("video/") {
        "video"
    } else if mime.starts_with("audio/") {
        "audio"
    } else if ["pdf", "word", "excel", "text"].iter().any(|t| mime.contains(t)) {
        "document"
    } else if ["zip", "tar", "rar", "7z"].iter().any(|t| mime.contains(t)) {
        "archive"
    } else {
        "other"
    }
}

/// Moves the finished temp file into place and records it.
pub async fn complete(
    session: Session,
    user: Authenticated<User>,
    Valid(input): Valid<Complete>,
) -> laravel::Result<Response> {
    let Some(ticket) = token::verify(&session, &input.upload_id, &input.token) else {
        return Ok(json_status(
            StatusCode::FORBIDDEN,
            json!({ "message": "invalid upload ticket" }),
        ));
    };
    let temp = temp_path(&input.upload_id);
    let Ok(metadata) = tokio::fs::metadata(&temp).await else {
        return Ok(json_status(
            StatusCode::NOT_FOUND,
            json!({ "message": "upload not found" }),
        ));
    };
    let meta = &ticket["meta"];
    let declared = meta["size"].as_u64().unwrap_or(0);
    if metadata.len() != declared {
        return Ok(json_status(
            StatusCode::UNPROCESSABLE_ENTITY,
            json!({ "message": format!("size mismatch: expected {declared}, got {}", metadata.len()) }),
        ));
    }

    let original = meta["name"].as_str().unwrap_or_default().to_owned();
    let extension = std::path::Path::new(&original)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    let stored = if extension.is_empty() {
        laravel::str::random(40)
    } else {
        format!("{}.{extension}", laravel::str::random(40))
    };
    ensure_directory(TARGET_DIR).await?;
    let relative = format!("{TARGET_DIR}/{stored}");
    tokio::fs::rename(&temp, public_path(&relative))
        .await
        .map_err(|error| laravel::Error::msg(format!("cannot move upload into place: {error}")))?;
    token::revoke(&session, &input.upload_id);

    let mime = meta["mime"].as_str().unwrap_or("application/octet-stream").to_owned();
    let display = input.display_name.filter(|n| !n.is_empty()).unwrap_or(original);
    let file = create!(File {
        r#type: file_type(&mime),
        disk: DISK,
        path: relative.clone(),
        filename: stored.clone(),
        extension,
        store_name: stored,
        original_name: display,
        size: metadata.len().to_string(),
        mime_type: mime,
        user_id: meta["user_id"].as_i64().unwrap_or(user.id),
    })
    .await?;

    Ok(Json(json!({
        "id": file.id,
        "name": file.original_name,
        "size": metadata.len(),
        "mime": file.mime_type,
        "url": public_url(&relative),
    }))
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Abort {
    #[serde(rename = "uploadId")]
    #[validate(required, uuid)]
    upload_id: String,
    #[validate(required)]
    token: String,
}

/// Drops the temp file and the ticket.
pub async fn abort(session: Session, Valid(input): Valid<Abort>) -> laravel::Result<Response> {
    if token::verify(&session, &input.upload_id, &input.token).is_some() {
        let _ = tokio::fs::remove_file(temp_path(&input.upload_id)).await;
        token::revoke(&session, &input.upload_id);
    }
    Ok(Json(json!({ "ok": true })).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Remove {
    #[validate(required)]
    id: i64,
}

/// Deletes one of the user's own files.
pub async fn remove(user: Authenticated<User>, Valid(input): Valid<Remove>) -> laravel::Result<Response> {
    let file = File::find(input.id).await?.or_abort(404)?;
    laravel::abort_unless(file.user_id == user.id, 403)?;
    crate::storage::delete_public(&file.path).await;
    file.delete().await?;
    Ok(Json(json!({ "ok": true })).into_response())
}

/// How busy uploads are: the browser waits when `busy`.
pub async fn status() -> Response {
    let inflight = INFLIGHT.load(Ordering::SeqCst);
    let busy = inflight >= capacity();
    Json(json!({
        "ok": true,
        "inflight": inflight,
        "capacity": capacity(),
        "busy": busy,
        "retryAfter": if busy { 1500 } else { 0 },
    }))
    .into_response()
}
