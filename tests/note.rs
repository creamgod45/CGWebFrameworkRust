//! Feature tests for the Note / Notebook module (CRUD, archive, tags, filters, auth, fragments).

use app::models::{Note, Notebook, User};
use cg_component::runtime::endpoints;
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
async fn note_crud_archive_filters_and_authorization(app: Application) -> laravel::Result<()> {
    let owner = make_user("note_owner", "note_owner@example.com").await?;
    let other = make_user("note_other", "note_other@example.com").await?;

    // Guest is redirected to login.
    app.get("/note/index").await.assert_redirect_to("/login");

    let notebook = create!(Notebook {
        user_id: owner.id,
        name: "Work",
        color: "blue",
    })
    .await?;

    // Create note with notebook, tags, and pinned flag.
    app.post("/note/create")
        .acting_as(&owner)
        .form([
            ("title", "Release Checklist"),
            ("body", "Verify migrations and run cargo test."),
            ("notebook_id", &notebook.id.to_string()),
            ("tags", "rust, release, rust"),
            ("pinned", "1"),
        ])
        .await
        .assert_redirect_to("/note/index");

    let note = Note::query()
        .filter(Note::user_id.eq(owner.id))
        .first()
        .await?
        .expect("note created");
    assert_eq!(note.title, "Release Checklist");
    assert!(note.pinned);
    assert_eq!(note.notebook_id, Some(notebook.id));

    // Index, notebook filter, keyword filter, and detail view.
    app.get(format!("/note/index?notebook={}&keyword=Checklist", notebook.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("Release Checklist");

    app.get(format!("/note/view/{}", note.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("Verify migrations and run cargo test.");

    // Cross-user isolation.
    app.get(format!("/note/view/{}", note.id))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post(format!("/note/update/{}", note.id))
        .acting_as(&other)
        .form([("title", "Hijacked")])
        .await
        .assert_forbidden();
    app.post(format!("/note/archive/{}", note.id))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post(format!("/note/delete/{}", note.id))
        .acting_as(&other)
        .await
        .assert_forbidden();

    // Update note.
    app.post(format!("/note/update/{}", note.id))
        .acting_as(&owner)
        .form([
            ("title", "Updated Checklist"),
            ("body", "Updated body content."),
            ("notebook_id", &notebook.id.to_string()),
            ("tags", "backend"),
        ])
        .await
        .assert_redirect();

    let updated = Note::find_or_fail(note.id).await?;
    assert_eq!(updated.title, "Updated Checklist");
    assert!(!updated.pinned);

    // Archive toggles archived_at on, hides from default list, shows in archived=1.
    app.post(format!("/note/archive/{}", note.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    let archived = Note::find_or_fail(note.id).await?;
    assert!(archived.is_archived());

    app.get("/note/index")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_dont_see("Updated Checklist");
    app.get("/note/index?archived=1")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("Updated Checklist");

    // Render fragment works via PHP class alias as well.
    app.post(endpoints::render_url())
        .acting_as(&owner)
        .with_session(json!({ "cg_render_before": ["n1"] }))
        .form(json!({
            "name": "App\\Http\\Controllers\\NoteController",
            "method": "components",
            "key": "n1",
            "params[mode]": "results",
            "params[archived]": "1",
        }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("Updated Checklist"));

    // Delete note.
    app.post(format!("/note/delete/{}", note.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/note/index");
    assert!(Note::find(note.id).await?.is_none());

    Ok(())
}
