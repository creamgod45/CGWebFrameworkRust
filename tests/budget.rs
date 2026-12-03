//! Feature tests for the Budget module (dashboard page, stateless BudgetLinker CRUD, isolation).

use app::models::{Budget, User};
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
async fn budget_stateless_linker_crud_validation_and_isolation(app: Application) -> laravel::Result<()> {
    let owner = make_user("budget_owner", "budget_owner@example.com").await?;
    let other = make_user("budget_other", "budget_other@example.com").await?;

    // Guest redirected to login.
    app.get("/budget/index").await.assert_redirect_to("/login");

    let page = app.get("/budget/index").acting_as(&owner).await;
    page.assert_ok();
    let url = attr(&page.text(), r#"data-linker="budget""#, "data-linker-url");

    // Validation failure on bad month format and non-numeric value.
    app.post(&url)
        .acting_as(&owner)
        .header("referer", "http://localhost/budget/index")
        .json(json!({
            "method": "create",
            "args": { "mouth": "2026-99", "budget_threshold": "abc", "budget_value": "" },
        }))
        .await
        .assert_ok()
        .assert_json_path_where("ok", |ok: bool| !ok)
        .assert_json_path_where("kind", |kind: String| kind == "validation");

    // Create budget.
    let created = app
        .post(&url)
        .acting_as(&owner)
        .header("referer", "http://localhost/budget/index")
        .json(json!({
            "method": "create",
            "args": { "mouth": "2026-04", "budget_threshold": "50000", "budget_value": "32000" },
        }))
        .await;
    created.assert_ok().assert_json_path_where("ok", |ok: bool| ok);

    let budget = Budget::query()
        .filter(Budget::user_id.eq(owner.id))
        .first()
        .await?
        .expect("budget created");
    assert_eq!(budget.year, "2026");
    assert_eq!(budget.mouth, "04");
    assert_eq!(budget.threshold, "50000");
    assert_eq!(budget.value, "32000");

    // Another user cannot edit or delete owner's budget.
    let other_page = app.get("/budget/index").acting_as(&other).await;
    let other_url = attr(&other_page.text(), r#"data-linker="budget""#, "data-linker-url");
    app.post(&other_url)
        .acting_as(&other)
        .header("referer", "http://localhost/budget/index")
        .json(json!({ "method": "delete", "args": { "id": budget.id } }))
        .await
        .assert_ok()
        .assert_json_path_where("ok", |ok: bool| !ok);
    assert!(Budget::find(budget.id).await?.is_some());

    // Owner updates budget.
    let renewed = created.json()["url"].as_str().unwrap().to_owned();
    let updated = app
        .post(&renewed)
        .acting_as(&owner)
        .header("referer", "http://localhost/budget/index")
        .json(json!({
            "method": "update",
            "args": {
                "id": budget.id,
                "mouth": "2026-05",
                "budget_threshold": "60000",
                "budget_value": "41000",
            },
        }))
        .await;
    updated.assert_ok().assert_json_path_where("ok", |ok: bool| ok);

    let refreshed = Budget::find_or_fail(budget.id).await?;
    assert_eq!(refreshed.mouth, "05");
    assert_eq!(refreshed.threshold, "60000");

    // Owner deletes budget.
    let renewed2 = updated.json()["url"].as_str().unwrap().to_owned();
    app.post(&renewed2)
        .acting_as(&owner)
        .header("referer", "http://localhost/budget/index")
        .json(json!({ "method": "delete", "args": { "id": budget.id } }))
        .await
        .assert_ok()
        .assert_json_path_where("ok", |ok: bool| ok);
    assert!(Budget::find(budget.id).await?.is_none());

    Ok(())
}
