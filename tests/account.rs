//! Feature tests for auth, registration, profile, email verification, locale switching, and menu.

use app::menu;
use app::models::User;
use cg_component::runtime::endpoints;
use laravel::db;
use laravel::model::create;
use laravel::notification;
use laravel::testing::prelude::*;

async fn make_user(username: &str, email: &str) -> laravel::Result<User> {
    create!(User {
        name: username,
        username: Some(username),
        email,
        email_verified_at: Some(laravel::now()),
        password: laravel::hash::make("password123").await?,
    })
    .await
}

#[laravel::test]
async fn users_can_register_login_and_logout(app: Application) -> laravel::Result<()> {
    let _notifications = notification::fake();

    app.get("/register").await.assert_ok();

    let register = app
        .post("/register")
        .form([
            ("username", "alice_dev"),
            ("email", "alice@example.com"),
            ("password", "secret123"),
            ("password_confirmation", "secret123"),
        ])
        .await;
    register.assert_redirect_to("/customer/index");

    let user = User::query()
        .filter(User::email.eq("alice@example.com"))
        .first()
        .await?
        .expect("registered user should exist");
    assert_eq!(user.username.as_deref(), Some("alice_dev"));
    assert!(user.email_verified_at.is_none());

    // Duplicate registration fails validation.
    app.post("/register")
        .form([
            ("username", "alice_dev"),
            ("email", "other@example.com"),
            ("password", "secret123"),
            ("password_confirmation", "secret123"),
        ])
        .await
        .assert_invalid(&["username"]);

    // Logout redirects to login.
    app.get("/logout").acting_as(&user).await.assert_redirect_to("/login");

    // Login with username succeeds.
    app.post("/login")
        .form([("username", "alice_dev"), ("password", "secret123")])
        .await
        .assert_redirect_to("/customer/index");

    // Login with wrong password fails with error on username.
    app.post("/login")
        .form([("username", "alice_dev"), ("password", "wrongpass")])
        .await
        .assert_invalid(&["username"]);

    Ok(())
}

#[laravel::test]
async fn users_can_view_and_update_profile_and_email_verification(app: Application) -> laravel::Result<()> {
    let _notifications = notification::fake();
    let user = make_user("bob_user", "bob@example.com").await?;

    // Guest redirected to login.
    app.get("/profile").await.assert_redirect_to("/login");

    // Authenticated user views profile and updates display name.
    app.get("/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("bob@example.com");

    app.post("/profile")
        .acting_as(&user)
        .form([("name", "Bob Updated"), ("email", "bob@example.com")])
        .await
        .assert_redirect_to("/profile");

    let refreshed = User::find_or_fail(user.id).await?;
    assert_eq!(refreshed.name, "Bob Updated");

    // Profile render fragment requires authentication.
    app.post(endpoints::render_url())
        .with_session(json!({ "cg_render_before": ["tok1"] }))
        .form(json!({ "name": "profile", "method": "components", "key": "tok1" }))
        .await
        .assert_forbidden();

    app.post(endpoints::render_url())
        .acting_as(&user)
        .with_session(json!({ "cg_render_before": ["tok2"] }))
        .form(json!({ "name": "profile", "method": "components", "key": "tok2" }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("Bob Updated"));

    // Verified user visiting /email/verify is redirected home; unverified sees the notice.
    app.get("/email/verify")
        .acting_as(&user)
        .await
        .assert_redirect_to("/customer/index");

    let unverified = create!(User {
        name: "unverified_bob",
        username: Some("unverified_bob"),
        email: "unverified_bob@example.com",
        email_verified_at: None::<laravel::time::Timestamp>,
        password: "password",
    })
    .await?;
    app.get("/email/verify").acting_as(&unverified).await.assert_ok();
    app.post("/verification/send")
        .acting_as(&unverified)
        .await
        .assert_redirect();
    app.get("/demo-email-invite").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn locale_switching_and_menu_generation_work(app: Application) -> laravel::Result<()> {
    app.get("/locale/en")
        .header("referer", "http://localhost/login")
        .await
        .assert_redirect();

    let guest_menu = menu::build("en", "/login", false, false, None);
    assert!(guest_menu.iter().any(|item| item.url == "/login"));
    assert!(!guest_menu.iter().any(|item| item.url == "/admin/issue"));

    let user_menu = menu::build("zh_TW", "/customer/view/5", true, false, Some("王小明"));
    let customer_group = user_menu
        .iter()
        .find(|item| item.url == "/customer/index")
        .expect("customer menu group");
    assert!(customer_group.is_active);
    assert!(
        customer_group
            .children
            .iter()
            .any(|child| child.name.contains("王小明"))
    );
    assert!(!user_menu.iter().any(|item| item.url == "/admin/issue"));

    let admin_menu = menu::build("zh_TW", "/admin/issue", true, true, None);
    assert!(
        admin_menu
            .iter()
            .any(|item| item.url == "/admin/issue" && item.is_active)
    );

    // Role table integration with policies::is_admin.
    let admin = make_user("admin_one", "admin@example.com").await?;
    assert!(!app::policies::is_admin(&admin).await?);

    let role_id = db::table("roles")
        .insert_get_id(db::values! { name: "admin", guard_name: "web" }, "id")
        .await?;
    db::table("model_has_roles")
        .insert(db::values! {
            role_id: role_id,
            model_type: "App\\Models\\User",
            model_id: admin.id,
        })
        .await?;
    assert!(app::policies::is_admin(&admin).await?);

    Ok(())
}
