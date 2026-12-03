//! Feature tests for the Ticket module (list, detail, auth, server/local wizard, seeder).

use app::models::{Ticket, User};
use app::seeders;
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

fn attr(html: &str, marker: &str, name: &str) -> String {
    let start = html.find(marker).unwrap_or_else(|| panic!("{marker} not found"));
    let tag_start = html[..start].rfind('<').unwrap();
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>').unwrap()];
    let needle = format!("{name}=\"");
    let value = &tag[tag.find(&needle).unwrap_or_else(|| panic!("{name} not in {tag}")) + needle.len()..];
    value[..value.find('"').unwrap()].replace("&amp;", "&")
}

#[laravel::test]
async fn ticket_wizard_server_and_local_flows_and_authorization(app: Application) -> laravel::Result<()> {
    let reporter = make_user("reporter", "reporter@example.com").await?;
    let assignee = make_user("assignee", "assignee@example.com").await?;
    let stranger = make_user("stranger", "stranger@example.com").await?;

    // Guest is redirected to login.
    app.get("/ticket/index").await.assert_redirect_to("/login");

    let page = app.get("/ticket/index").acting_as(&reporter).await;
    page.assert_ok();
    let instance = attr(&page.text(), r#"data-linker="ticket""#, "data-linker-instance");

    // Skipping straight to step 2 without completing step 1 is a conflict.
    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/ticket/index")
        .json(json!({
            "component": "ticket",
            "instance": instance,
            "rev": 0,
            "method": "next",
            "args": { "step": 2, "title": "Skip attempt" },
        }))
        .await
        .assert_status(409)
        .assert_json(json!({ "ok": false, "kind": "conflict" }));

    // Server wizard step 1 -> step 2 -> submit.
    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/ticket/index")
        .json(json!({
            "component": "ticket",
            "instance": instance,
            "rev": 0,
            "method": "next",
            "args": { "step": 1, "product": "core", "category": "bug", "enable": true },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "step": 2, "maxStep": 2 }, "rev": 1 }));

    app.post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/ticket/index")
        .json(json!({
            "component": "ticket",
            "instance": instance,
            "rev": 1,
            "method": "next",
            "args": { "step": 2, "title": "Server Wizard Bug", "description": "Details here." },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "step": 3, "maxStep": 3 }, "rev": 2 }));

    let submitted = app
        .post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/ticket/index")
        .json(json!({
            "component": "ticket",
            "instance": instance,
            "rev": 2,
            "method": "submit",
            "args": {},
        }))
        .await;
    submitted
        .assert_ok()
        .assert_json_path_where("data.savedCode", |code: String| code.starts_with("TICKET-"));

    // Local wizard quickSubmit creates a second ticket in one round trip.
    let quick = app
        .post(endpoints::linker_url())
        .acting_as(&reporter)
        .header("referer", "http://localhost/ticket/index")
        .json(json!({
            "component": "ticket",
            "instance": instance,
            "rev": 3,
            "method": "quickSubmit",
            "args": {
                "product": "portal",
                "category": "feature",
                "title": "Quick Submit Feature",
                "description": "Fast path.",
            },
        }))
        .await;
    quick
        .assert_ok()
        .assert_json_path_where("data.savedCode", |code: String| code.starts_with("TICKET-"));

    let mut ticket = Ticket::query()
        .filter(Ticket::title.eq("Server Wizard Bug"))
        .first()
        .await?
        .expect("ticket created");
    assert_eq!(ticket.user_id, reporter.id);

    // Reporter can view; stranger gets 403; assignee gets 200 after assignment.
    app.get(format!("/ticket/view/{}", ticket.id))
        .acting_as(&reporter)
        .await
        .assert_ok()
        .assert_see("Server Wizard Bug");
    app.get(format!("/ticket/view/{}", ticket.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    laravel::model::update!(ticket {
        assign_user_id: Some(assignee.id)
    })
    .await?;
    app.get(format!("/ticket/view/{}", ticket.id))
        .acting_as(&assignee)
        .await
        .assert_ok()
        .assert_see("Server Wizard Bug");

    Ok(())
}

#[laravel::test]
async fn ticket_seeder_populates_tickets(app: Application) -> laravel::Result<()> {
    let _user = make_user("seeder_user", "seeder_user@example.com").await?;
    app.seed(seeders::ticket).await;

    let count = Ticket::query().count().await?;
    assert_eq!(count, 100);

    Ok(())
}
