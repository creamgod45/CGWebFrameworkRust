//! Feature tests for the Customer module (CRUD, search, authorization, render fragments, Linker).

use app::models::{Customer, User};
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
async fn customer_crud_search_and_authorization(app: Application) -> laravel::Result<()> {
    let owner = make_user("owner", "owner@example.com").await?;
    let other = make_user("other", "other@example.com").await?;

    // Guest is redirected to login.
    app.get("/customer/index").await.assert_redirect_to("/login");

    // Validation rejects missing name/email.
    app.post("/customer/create")
        .acting_as(&owner)
        .form([("name", ""), ("email", "not-an-email")])
        .await
        .assert_invalid(&["name", "email"]);

    // Create customer.
    app.post("/customer/create")
        .acting_as(&owner)
        .form([
            ("name", "Acme Corp"),
            ("email", "sales@acme.test"),
            ("phone", "02-1234-5678"),
            ("city", "Taipei"),
        ])
        .await
        .assert_redirect_to("/customer/index");

    let customer = Customer::query()
        .filter(Customer::email.eq("sales@acme.test"))
        .first()
        .await?
        .expect("customer created");
    assert_eq!(customer.user_id, owner.id);

    // Index & search.
    app.get("/customer/index?keyword=Acme")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("Acme Corp")
        .assert_see("sales@acme.test");

    app.get("/customer/index?keyword=NoMatch")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_dont_see("Acme Corp");

    // View detail.
    app.get(format!("/customer/view/{}", customer.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("Acme Corp");

    // Cross-user isolation: another user cannot view, update, or delete.
    app.get(format!("/customer/view/{}", customer.id))
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post(format!("/customer/update/{}", customer.id))
        .acting_as(&other)
        .form([("name", "Hacked"), ("email", "hacked@example.com")])
        .await
        .assert_forbidden();
    app.post(format!("/customer/delete/{}", customer.id))
        .acting_as(&other)
        .await
        .assert_forbidden();

    // Owner updates customer.
    app.post(format!("/customer/update/{}", customer.id))
        .acting_as(&owner)
        .form([("name", "Acme Global"), ("email", "global@acme.test")])
        .await
        .assert_redirect();

    let updated = Customer::find_or_fail(customer.id).await?;
    assert_eq!(updated.name, "Acme Global");
    assert_eq!(updated.email, "global@acme.test");

    // Render fragments (results & detail) work for owner, forbidden for other.
    app.post(endpoints::render_url())
        .acting_as(&owner)
        .with_session(json!({ "cg_render_before": ["c1"] }))
        .form(json!({
            "name": "customer",
            "method": "components",
            "key": "c1",
            "params[mode]": "results",
            "params[keyword]": "Global",
        }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("Acme Global"));

    app.post(endpoints::render_url())
        .acting_as(&other)
        .with_session(json!({ "cg_render_before": ["c2"] }))
        .form(json!({
            "name": "customer",
            "method": "components",
            "key": "c2",
            "params[mode]": "detail",
            "params[id]": customer.id.to_string(),
        }))
        .await
        .assert_forbidden();

    // Owner deletes customer.
    app.post(format!("/customer/delete/{}", customer.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/customer/index");
    assert!(Customer::find(customer.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn customer_linker_filters_and_edits(app: Application) -> laravel::Result<()> {
    let owner = make_user("linker_owner", "linker_owner@example.com").await?;
    let customer = create!(Customer {
        name: "Beta Co",
        email: "beta@example.com",
        user_id: owner.id,
        phone: None::<String>,
        address: None::<String>,
        city: None::<String>,
        state: None::<String>,
        country: None::<String>,
        zip_code: None::<String>,
        avatar: None::<String>,
    })
    .await?;

    let page = app.get("/customer/index").acting_as(&owner).await;
    page.assert_ok();
    let instance = attr(&page.text(), r#"data-linker="customer""#, "data-linker-instance");

    app.post(endpoints::linker_url())
        .acting_as(&owner)
        .header("referer", "http://localhost/customer/index")
        .json(json!({
            "component": "customer",
            "instance": instance,
            "rev": 0,
            "method": "search",
            "args": { "keyword": "Beta" },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "matchCount": 1 }, "rev": 1 }));

    app.post(endpoints::linker_url())
        .acting_as(&owner)
        .header("referer", "http://localhost/customer/index")
        .json(json!({
            "component": "customer",
            "instance": instance,
            "rev": 1,
            "method": "edit",
            "args": { "id": customer.id },
        }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "editing": customer.id }, "rev": 2 }));

    Ok(())
}
