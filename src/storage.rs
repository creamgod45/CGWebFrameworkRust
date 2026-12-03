//! The public disk the ported modules write uploads to (PHP `Storage::disk('public')`).

use std::path::PathBuf;
use std::sync::OnceLock;

static PUBLIC_ROOT: OnceLock<String> = OnceLock::new();

pub(crate) fn configure_public_root(root: String) {
    let _ = PUBLIC_ROOT.set(root);
}

/// `PUBLIC_DISK_ROOT`, default `storage/app/public`.
#[must_use]
pub fn public_root() -> String {
    PUBLIC_ROOT
        .get()
        .cloned()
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
        if let Ok(disk) = laravel::storage::disk("public") {
            let _ = disk.delete(relative).await;
        }
    }
}
