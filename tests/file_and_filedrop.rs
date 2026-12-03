//! Feature tests for FileDrop chunked uploads, File management, and `filedrop:prune`.

use std::time::{Duration, SystemTime};

use app::console::filedrop_prune::prune_stale_uploads;
use app::models::{File, User};
use laravel::model::create;
use laravel::testing::prelude::*;

async fn make_user(name: &str, email: &str) -> laravel::Result<User> {
    create!(User {
        name,
        username: Some(name),
        email,
        email_verified_at: Some(laravel::now()),
        password: "password",
    })
    .await
}

#[laravel::test]
async fn file_management_and_filedrop_status_abort_and_remove(app: Application) -> laravel::Result<()> {
    let owner = make_user("file_owner", "file_owner@example.com").await?;
    let other = make_user("file_other", "file_other@example.com").await?;

    // Guest redirected.
    app.get("/file/index").await.assert_redirect_to("/login");

    // FileDrop status endpoint reports capacity.
    app.get("/file-drop/status")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path_where("capacity", |cap: u64| cap >= 1);

    // Init an upload, then abort it cleanly.
    let init = app
        .post("/file-drop/init")
        .acting_as(&owner)
        .json(json!({
            "name": "report.txt",
            "size": 11,
            "mime": "text/plain",
        }))
        .await;
    init.assert_ok()
        .assert_json_path_where("uploadId", |id: String| !id.is_empty())
        .assert_json_path_where("token", |tok: String| !tok.is_empty());

    let init_json = init.json();
    let upload_id = init_json["uploadId"].as_str().unwrap().to_owned();
    let token = init_json["token"].as_str().unwrap().to_owned();

    app.post("/file-drop/abort")
        .acting_as(&owner)
        .with_cookies_from(&init)
        .json(json!({ "uploadId": upload_id, "token": token }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true }));

    // Create a File record + backing file on public disk to verify index/view/update/delete/remove.
    let rel_path = format!("filedrop/files/test-{}.txt", laravel::str::random(8));
    let full_path = app::storage::public_path(&rel_path);
    if let Some(parent) = full_path.parent() {
        tokio::fs::create_dir_all(parent).await.unwrap();
    }
    tokio::fs::write(&full_path, b"hello world").await.unwrap();

    let file = create!(File {
        r#type: "document",
        disk: "public",
        path: rel_path.clone(),
        filename: "hello.txt",
        extension: "txt",
        store_name: "test.txt",
        original_name: "hello.txt",
        size: "11",
        mime_type: "text/plain",
        user_id: owner.id,
    })
    .await?;

    // Owner lists and views file.
    app.get("/file/index")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("hello.txt");
    app.get(format!("/file/view/{}", file.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("hello.txt");

    // Another user cannot view, rename, delete, or filedrop-remove.
    app.get(format!("/file/view/{}", file.id))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post(format!("/file/update/{}", file.id))
        .acting_as(&other)
        .form([("original_name", "stolen.txt")])
        .await
        .assert_forbidden();
    app.post(format!("/file/delete/{}", file.id))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post("/file-drop/remove")
        .acting_as(&other)
        .json(json!({ "id": file.id }))
        .await
        .assert_forbidden();

    // Owner renames file.
    app.post(format!("/file/update/{}", file.id))
        .acting_as(&owner)
        .form([("original_name", "renamed.txt")])
        .await
        .assert_redirect_to("/file/index");
    let updated = File::find_or_fail(file.id).await?;
    assert_eq!(updated.original_name, "renamed.txt");

    // Owner deletes file (removes both DB record and file on disk).
    app.post(format!("/file/delete/{}", file.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/file/index");
    assert!(File::find(file.id).await?.is_none());
    assert!(!tokio::fs::try_exists(&full_path).await.unwrap_or(true));

    Ok(())
}

#[laravel::test]
async fn filedrop_prune_removes_only_stale_part_files(_app: Application) -> laravel::Result<()> {
    let dir = app::storage::public_path("filedrop/tmp");
    tokio::fs::create_dir_all(&dir).await.unwrap();

    let suffix = laravel::str::random(8);
    let stale_part = dir.join(format!("stale-{suffix}.part"));
    let keep_other = dir.join(format!("keep-{suffix}.txt"));

    tokio::fs::write(&stale_part, b"1234567890").await.unwrap();
    tokio::fs::write(&keep_other, b"keep-me").await.unwrap();

    // Ask prune with `now` shifted 4 hours into the future so `stale_part` looks older than 180m.
    let future = SystemTime::now() + Duration::from_secs(4 * 3600);
    let report = prune_stale_uploads(180, future).await?;

    assert!(!report.dir_missing);
    assert!(report.removed >= 1);
    assert!(report.bytes >= 10);
    assert!(!tokio::fs::try_exists(&stale_part).await.unwrap_or(true));
    assert!(tokio::fs::try_exists(&keep_other).await.unwrap_or(false));

    let _ = tokio::fs::remove_file(&keep_other).await;
    Ok(())
}
