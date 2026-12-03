//! The public disk the ported modules write uploads to (PHP `Storage::disk('public')`).

use std::path::PathBuf;

/// `PUBLIC_DISK_ROOT`, default `storage/app/public`.
#[must_use]
pub fn public_root() -> String {
    std::env::var("PUBLIC_DISK_ROOT")
        .ok()
        .filter(|root| !root.is_empty())
        .unwrap_or_else(|| "storage/app/public".to_owned())
}

/// The absolute path of a file on the public disk.
#[must_use]
pub fn public_path(relative: &str) -> PathBuf {
    let root = PathBuf::from(public_root());
    let root = if root.is_absolute() {
        root
    } else {
        std::env::current_dir().unwrap_or_default().join(root)
    };
    root.join(relative.trim_start_matches('/'))
}

/// The file's URL (`/storage/<path>`), as `Storage::disk('public')->url()`.
#[must_use]
pub fn public_url(relative: &str) -> String {
    format!("/storage/{}", relative.trim_start_matches('/'))
}

/// Deletes a file on the public disk if it's there.
pub async fn delete_public(relative: &str) {
    if !relative.is_empty() && !relative.contains("..") {
        let _ = tokio::fs::remove_file(public_path(relative)).await;
    }
}
