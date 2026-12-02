use cg_component::{Badge, Button, Color, Component};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_showcase_renders_components_from_templates_and_rust(app: Application) {
    app.get("/components")
        .await
        .assert_ok()
        .assert_view_is("showcase")
        .assert_see("cg-component for Laravel Rust")
        .assert_see_html(Badge::new("Component").color(Color::Primary).render().as_str())
        .assert_see_html(Button::new("儲存設定").icon("check").render().as_str())
        .assert_see_html(r#"<span class="cg-badge cg-badge--success cg-badge--md" data-component="badge">"#);
}

#[laravel::test]
async fn the_selected_color_comes_from_the_query_string(app: Application) {
    app.get("/components?color=danger")
        .await
        .assert_ok()
        .assert_view_has("selected", "danger")
        .assert_see_html(r#"<span class="cg-badge cg-badge--danger cg-badge--md cg-badge--rounded" data-component="badge"><span class="cg-badge__label">danger</span></span>"#)
        .assert_see_html(r#"name="color" value="danger""#);
}

#[laravel::test]
async fn an_unknown_color_falls_back_to_primary(app: Application) {
    app.get("/components?color=pink")
        .await
        .assert_ok()
        .assert_view_has("selected", "primary");
}
