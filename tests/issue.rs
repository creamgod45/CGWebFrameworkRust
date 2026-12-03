//! Feature tests for Issue (user-facing) and Issue Admin (role-guarded) modules.

use app::models::{Issue, User};
use cg_component::runtime::endpoints;
use laravel::db;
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

async fn grant_admin(user: &User) -> laravel::Result<()> {
    let role_id = db::table("roles")
        .insert_get_id(db::values! { name: "admin", guard_name: "web" }, "id")
        .await?;
    db::table("model_has_roles")
        .insert(db::values! {
            role_id: role_id,
            model_type: "App\\Models\\User",
            model_id: user.id,
        })
        .await?;
    Ok(())
}

fn attr(html: &str, marker: &str, name: &str) -> String {
    let start = html.find(marker).unwrap_or_else(|| panic!("{marker} not found"));
    let tag_start = html[..start].rfind('<').unwrap();
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>').unwrap()];
    let needle = format!("{name}=\"");
    let value = &tag[tag.find(&needle).unwrap_or_else(|| panic!("{name} not in {tag}")) + needle.len()..];
    value[..value.find('"').unwrap()].replace("&amp;", "&")
}

#[laravel::test]
async fn issue_lifecycle_revisions_comments_and_admin_workflow(app: Application) -> laravel::Result<()> {
    let reporter = make_user("iss_reporter", "iss_reporter@example.com").await?;
    let admin = make_user("iss_admin", "iss_admin@example.com").await?;
    let stranger = make_user("iss_stranger", "iss_stranger@example.com").await?;
    grant_admin(&admin).await?;

    // Guest redirected; non-admin gets 403 on /admin/issue.
    app.get("/issue/index").await.assert_redirect_to("/login");
    app.get("/admin/issue").acting_as(&reporter).await.assert_forbidden();

    // Reporter opens /issue/index and creates an issue via IssueLinker.
    let page = app.get("/issue/index").acting_as(&reporter).await;
    page.assert_ok();
    let instance = attr(&page.text(), r#"data-linker="issue""#, "data-linker-instance");

    let saved = app
        .post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/issue/index")
        .json(json!({
            "component": "issue",
            "instance": instance,
            "rev": 0,
            "method": "save",
            "args": {
                "subject": "Login page hangs on mobile",
                "description": "Reproduces on Safari 18.",
                "product": "mobile",
                "category": "bug",
            },
        }))
        .await;
    saved.assert_ok().assert_json_path_where("ok", |ok: bool| ok);

    let issue = Issue::query()
        .filter(Issue::user_id.eq(reporter.id))
        .first()
        .await?
        .expect("issue created");
    assert!(issue.code.starts_with("ISS-"));
    assert_eq!(issue.status, "open");

    // Reporter can view detail; stranger cannot.
    app.get(format!("/issue/view/{}", issue.id))
        .acting_as(&reporter)
        .await
        .assert_ok()
        .assert_see("Login page hangs on mobile");
    app.get(format!("/issue/view/{}", issue.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    // Reporter cannot post internal comment.
    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", format!("http://localhost/issue/view/{}", issue.id))
        .json(json!({
            "component": "issue",
            "instance": instance,
            "rev": 1,
            "method": "reply",
            "args": { "id": issue.id, "body": "Sneaky internal", "internal": true },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": false, "kind": "policy" }));

    // Reporter posts a normal public reply.
    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", format!("http://localhost/issue/view/{}", issue.id))
        .json(json!({
            "component": "issue",
            "instance": instance,
            "rev": 1,
            "method": "reply",
            "args": { "id": issue.id, "body": "Attached console log." },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "replied": true }, "rev": 2 }));

    // Admin accesses /admin/issue, assigns themselves, and moves status open -> progress -> resolved.
    let admin_page = app.get("/admin/issue").acting_as(&admin).await;
    admin_page.assert_ok().assert_see("Login page hangs on mobile");
    let admin_instance = attr(
        &admin_page.text(),
        r#"data-linker="issueAdmin""#,
        "data-linker-instance",
    );

    app.post(endpoints::linker_url())
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/issue")
        .json(json!({
            "component": "issueAdmin",
            "instance": admin_instance,
            "rev": 0,
            "method": "assign",
            "args": { "id": issue.id, "user": admin.id },
        }))
        .await
        .assert_ok()
        .assert_json_path_where("ok", |ok: bool| ok);

    let assigned = Issue::find_or_fail(issue.id).await?;
    assert_eq!(assigned.handler_id, Some(admin.id));

    app.post(endpoints::linker_url())
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/issue")
        .json(json!({
            "component": "issueAdmin",
            "instance": admin_instance,
            "rev": 1,
            "method": "status",
            "args": { "id": issue.id, "status": "resolved" },
        }))
        .await
        .assert_ok()
        .assert_json_path_where("ok", |ok: bool| ok);

    let resolved = Issue::find_or_fail(issue.id).await?;
    assert_eq!(resolved.status, "resolved");

    // Admin posts an internal comment; admin sees it on detail, reporter does NOT.
    let admin_detail = app.get(format!("/issue/view/{}", issue.id)).acting_as(&admin).await;
    admin_detail.assert_ok();
    let admin_issue_instance = attr(&admin_detail.text(), r#"data-linker="issue""#, "data-linker-instance");

    app.post(endpoints::linker_url())
        .acting_as(&admin)
        .header("referer", format!("http://localhost/issue/view/{}", issue.id))
        .json(json!({
            "component": "issue",
            "instance": admin_issue_instance,
            "rev": 0,
            "method": "reply",
            "args": { "id": issue.id, "body": "Internal triage note", "internal": true },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "replied": true }, "rev": 1 }));

    app.get(format!("/issue/view/{}", issue.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Internal triage note");
    app.get(format!("/issue/view/{}", issue.id))
        .acting_as(&reporter)
        .await
        .assert_ok()
        .assert_see("Attached console log.")
        .assert_dont_see("Internal triage note");

    // Reporter confirms closing a resolved issue.
    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", format!("http://localhost/issue/view/{}", issue.id))
        .json(json!({
            "component": "issue",
            "instance": instance,
            "rev": 2,
            "method": "changeStatus",
            "args": { "id": issue.id, "status": "closed" },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "status": "closed" }, "rev": 3 }));

    let closed = Issue::find_or_fail(issue.id).await?;
    assert!(closed.is_closed());
    assert!(closed.closed_at.is_some());

    Ok(())
}
