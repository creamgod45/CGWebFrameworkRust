//! Ownership operations for uploaded files.

/// Takes over a FileDrop upload (PHP `ClaimsUploadedFiles`): moves it under `directory` on the
/// public disk and drops the `file` row, so the calling column owns the file from now on.
///
/// # Errors
///
/// 404 for an unknown file, 403 for someone else's, 422 for a type outside `mime_prefix`.
pub async fn claim_uploaded_file(
    file_id: i64,
    directory: &str,
    owner: i64,
    mime_prefix: &str,
) -> laravel::Result<String> {
    let file = crate::models::File::find(file_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    // 前端送的 id 不可信：必須是自己上傳的
    laravel::abort_unless(file.user_id == owner, 403)?;
    if !mime_prefix.is_empty() {
        laravel::abort_unless(file.mime_type.starts_with(mime_prefix), 422)?;
    }
    let directory = directory.trim_matches('/');
    let name = file.path.rsplit('/').next().unwrap_or_default().to_owned();
    let target = format!("{directory}/{name}");
    laravel::storage::disk(&file.disk)?.move_to(&file.path, &target).await?;
    file.delete().await?;
    Ok(target)
}
