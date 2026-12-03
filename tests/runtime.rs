//! The render and Linker endpoints answer the PHP JavaScript runtime with the PHP wire format.

use app::models::User;
use cg_component::runtime::endpoints;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn user() -> laravel::Result<User> {
    create!(User {
        name: "Taylor",
        email: "taylor@laravel.com",
        password: "password"
    })
    .await
}

/// The value of `name="…"` in the first tag of `html` that has `marker`.
fn attribute(html: &str, marker: &str, name: &str) -> String {
    let start = html.find(marker).unwrap_or_else(|| panic!("{marker} not in page"));
    let tag_start = html[..start].rfind('<').unwrap();
    let tag = &html[tag_start..tag_start + html[tag_start..].find('>').unwrap()];
    let needle = format!("{name}=\"");
    let value = &tag[tag.find(&needle).unwrap_or_else(|| panic!("{name} not in {tag}")) + needle.len()..];
    value[..value.find('"').unwrap()].replace("&amp;", "&")
}

#[laravel::test]
async fn pages_carry_the_endpoint_and_token_meta_tags(app: Application) {
    let page = app.get("/runtime").await;
    page.assert_ok()
        .assert_see_html(&endpoints::html_attribute())
        .assert_see_html(r#"<meta name="render-token" content=""#)
        .assert_see_html(&format!(r#"<meta name="{}" content=""#, endpoints::meta_name()))
        .assert_see_html(r#"data-render-auto="" data-render-name="clock" data-render-method="components""#)
        .assert_see("Linker 端點需要登入");

    let payload = attribute(
        &page.text(),
        &format!(r#"name="{}""#, endpoints::meta_name()),
        "content",
    );
    let urls: serde_json::Value = serde_json::from_str(&payload.replace("&quot;", "\"")).unwrap();
    assert_eq!(urls["r"], format!("/{}/render", endpoints::prefix()));
    assert_eq!(urls["t"], format!("/{}/render/token", endpoints::prefix()));
    assert_eq!(urls["l"], format!("/{}/linker", endpoints::prefix()));
}

#[laravel::test]
async fn a_render_token_renders_once_and_is_replaced(app: Application) {
    let url = endpoints::render_url();
    let form = json!({ "name": "clock", "method": "components", "key": "first", "params[label]": "現在" });

    let first = app
        .post(&url)
        .with_session(json!({ "cg_render_before": ["first"] }))
        .form(&form)
        .await;
    first
        .assert_ok()
        .assert_json(json!({ "method": "components", "name": "clock", "target": null }))
        .assert_json_path_where("html", |html: String| html.contains("現在："))
        .assert_json_path_where("key", |key: String| key.len() == 64)
        .assert_json_path_where("fingerprint", |fingerprint: String| !fingerprint.is_empty());

    // The same token again: consumed.
    app.post(&url)
        .with_cookies_from(&first)
        .form(&form)
        .await
        .assert_status(419);

    // The replacement token works, and an unchanged fragment comes back without html.
    let body = first.json();
    let again = json!({
        "name": "clock", "method": "components", "params[label]": "現在",
        "key": body["key"], "fingerprint": body["fingerprint"],
    });
    let second = app.post(&url).with_cookies_from(&first).form(&again).await;
    second.assert_ok();
    // The clock shows seconds: unchanged only when both requests fall in the same second.
    if second.json()["unchanged"] == true {
        second.assert_json_missing_path("html");
    }
}

#[laravel::test]
async fn render_requests_are_validated(app: Application) {
    app.post(endpoints::render_url())
        .with_session(json!({ "cg_render_before": ["k"] }))
        .form(json!({ "name": "nope", "method": "eval", "key": "k" }))
        .await
        .assert_status(422)
        .assert_json_path_where("errors", |errors: serde_json::Value| {
            errors.get("name").is_some() && errors.get("method").is_some()
        });
}

#[laravel::test]
async fn the_token_endpoint_issues_a_fresh_token(app: Application) {
    app.post(endpoints::render_token_url())
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store, private")
        .assert_json_path_where("key", |key: String| key.len() == 64);
}

#[laravel::test]
async fn endpoints_under_another_prefix_do_not_exist(app: Application) {
    app.post("/0123456789abcdef/render/token").await.assert_not_found();
}

#[laravel::test]
async fn a_stateful_linker_keeps_its_state_and_revision(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    let page = app.get("/runtime").acting_as(&user).await;
    page.assert_ok().assert_see_html(r#"data-linker="counter""#);
    let instance = attribute(&page.text(), r#"data-linker="counter""#, "data-linker-instance");

    let call = |rev: u64, method: &str, args: serde_json::Value| json!({ "component": "counter", "instance": instance, "rev": rev, "method": method, "args": args });

    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(0, "increment", json!({})))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "count": 1 }, "pipeline": [], "instance": instance, "rev": 1 }));

    // A stale revision is a conflict that reports the stored revision.
    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(0, "increment", json!({})))
        .await
        .assert_status(409)
        .assert_json(json!({ "ok": false, "kind": "conflict", "rev": 1 }));

    // Validation failures keep the revision.
    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(1, "setStep", json!({ "step": "0" })))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": false, "kind": "validation", "errors": { "step": ["步長必須是 1 到 100 的整數。"] }, "rev": 1 }));

    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(1, "setStep", json!({ "step": "5" })))
        .await
        .assert_json(json!({ "ok": true, "data": { "step": 5 }, "rev": 2 }));

    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(2, "reset", json!({})))
        .await
        .assert_json(json!({
            "ok": true, "data": { "count": 0 }, "rev": 3,
            "pipeline": [{ "fn": "ui.toast", "args": { "level": "info", "message": "已歸零" }, "on": "then" }],
        }));

    // Methods the component doesn't expose are refused.
    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(call(3, "drop", json!({})))
        .await
        .assert_json(json!({ "ok": false, "kind": "policy", "message": "不支援的操作。" }));

    Ok(())
}

#[laravel::test]
async fn a_server_collapsible_card_toggles_on_the_server(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    let page = app.get("/runtime").acting_as(&user).await;
    page.assert_ok()
        .assert_see_html(r#"data-linker="card""#)
        .assert_see_html(r#"data-linker-call="toggle""#);
    let instance = attribute(&page.text(), r#"data-linker="card""#, "data-linker-instance");

    let toggle =
        |rev: u64| json!({ "component": "card", "instance": instance, "rev": rev, "method": "toggle", "args": {} });

    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(toggle(0))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true, "data": { "collapsed": true }, "rev": 1 }));
    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(toggle(1))
        .await
        .assert_json(json!({ "ok": true, "data": { "collapsed": false }, "rev": 2 }));

    Ok(())
}

#[laravel::test]
async fn another_users_instance_is_expired(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let other = create!(User {
        name: "Abigail",
        email: "abigail@laravel.com",
        password: "password"
    })
    .await?;
    let page = app.get("/runtime").acting_as(&owner).await;
    let instance = attribute(&page.text(), r#"data-linker="counter""#, "data-linker-instance");

    app.post(endpoints::linker_url())
        .acting_as(&other)
        .json(json!({ "component": "counter", "instance": instance, "rev": 0, "method": "increment" }))
        .await
        .assert_status(409)
        .assert_json(json!({ "ok": false, "kind": "expired" }));

    Ok(())
}

#[laravel::test]
async fn linker_calls_need_a_user_and_a_valid_body(app: Application) -> laravel::Result<()> {
    app.post(endpoints::linker_url())
        .json(json!({ "component": "counter", "instance": "x", "rev": 0, "method": "increment" }))
        .await
        .assert_status(401)
        .assert_json(json!({ "ok": false, "kind": "policy" }));

    let user = user().await?;
    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(json!({ "component": "Counter!", "instance": "x", "rev": -1, "method": "1x" }))
        .await
        .assert_status(422)
        .assert_json_path_where("errors", |errors: serde_json::Value| {
            ["component", "rev", "method"]
                .iter()
                .all(|field| errors.get(field).is_some())
        });

    app.post(endpoints::linker_url())
        .acting_as(&user)
        .json(json!({ "component": "missing", "instance": "x", "rev": 0, "method": "go" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_stateless_linker_calls_through_a_renewed_signed_url(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    let page = app.get("/runtime").acting_as(&user).await;
    let url = attribute(&page.text(), r#"data-linker="greeter""#, "data-linker-url");
    assert!(url.contains("/linker/stateless/greeter/call?"), "{url}");
    assert!(url.contains("signature="), "{url}");

    let response = app
        .post(&url)
        .acting_as(&user)
        .json(json!({ "method": "greet", "args": { "name": "Ada" } }))
        .await;
    response.assert_ok().assert_json(json!({
        "ok": true,
        "data": { "greeting": "你好，Ada！" },
        "pipeline": [
            { "fn": "ui.toast", "args": { "level": "success", "message": "你好，Ada！" }, "on": "then" },
            { "fn": "render.fragment", "args": { "target": "#greeter-clock", "name": "clock" }, "on": "then" },
        ],
    }));
    let renewed = response.json()["url"].as_str().unwrap().to_owned();
    assert!(renewed.contains("signature="));

    app.post(&renewed)
        .acting_as(&user)
        .json(json!({ "method": "greet", "args": { "name": " " } }))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": false, "kind": "validation", "errors": { "name": ["請輸入名字。"] } }))
        .assert_json_path_where("url", |url: String| url.contains("signature="));

    // Another user can't use the URL, and a tampered URL is refused.
    let other = create!(User {
        name: "Abigail",
        email: "abigail@laravel.com",
        password: "password"
    })
    .await?;
    app.post(&url)
        .acting_as(&other)
        .json(json!({ "method": "greet", "args": {} }))
        .await
        .assert_forbidden();
    app.post(url.replace("greeter/call", "counter/call"))
        .acting_as(&user)
        .json(json!({ "method": "greet", "args": {} }))
        .await
        .assert_forbidden();

    Ok(())
}
