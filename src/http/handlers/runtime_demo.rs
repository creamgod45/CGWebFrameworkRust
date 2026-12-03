use cg_component::runtime::render::RenderMethod;
use cg_component::runtime::{self, Allow, linker};
use cg_component::{Badge, Button, ButtonType, Card, CardLinker, Color, Component, Variant};
use laravel::auth::Auth;
use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;
use serde_json::json;

use crate::cg::{Counter, Greeter};
use crate::models::User;

const DEMO_EMAIL: &str = "demo@cg-component.test";

/// Render fragments and Linker, the PHP runtime's server side ported to Rust.
pub async fn show(auth: Auth<User>) -> laravel::Result<View> {
    let clock = runtime::render_auto("clock", RenderMethod::Components, &[]).render(&[]);
    let refresh = Button::new("重新渲染")
        .variant(Variant::Outline)
        .attributes(runtime::render_trigger(
            "clock",
            RenderMethod::Components,
            Some("#clock"),
            &[("label", "手動重畫")],
        ))
        .render();
    let toast = Button::new("用 toast 渲染")
        .variant(Variant::Ghost)
        .attributes(runtime::render_trigger("clock", RenderMethod::Toast, None, &[]))
        .render();

    let mut page = view("runtime-demo", data! { debug => laravel::config().app.debug })
        .with_html("clock_attrs", laravel::view::Html::raw(clock))
        .with_html(
            "render_object",
            laravel::view::Html::raw(runtime::render_object("clockDemo", &[Allow::Render]).render(&[])),
        )
        .with_html("refresh_button", refresh)
        .with_html("toast_button", toast);

    if let Some(user) = auth.user().await? {
        let counter =
            linker::mount::<Counter, User>(&user, json!({ "start": 0 }).as_object().cloned().unwrap_or_default())
                .await?;
        let greeter = linker::mount::<Greeter, User>(&user, linker::Args::new()).await?;
        let card = CardLinker::mount(&user, false).await?;
        let objects =
            |name| runtime::render_object(name, &[Allow::Render, Allow::StateRead, Allow::StateWrite]).render(&[]);

        page = page
            .with_html(
                "user_name",
                laravel::view::Html::raw(cg_component::escape(&user.name).into_owned()),
            )
            .with_html(
                "counter_attrs",
                laravel::view::Html::raw(counter.html() + &objects("counter")),
            )
            .with_html(
                "greeter_attrs",
                laravel::view::Html::raw(greeter.html() + &objects("greeter")),
            )
            .with_html(
                "increment",
                Button::new("+ 步長")
                    .attribute("data-linker-call", "increment")
                    .render(),
            )
            .with_html(
                "reset",
                Button::new("歸零")
                    .variant(Variant::Ghost)
                    .color(Color::Danger)
                    .attribute("data-linker-call", "reset")
                    .attribute("data-linker-confirm", "確定歸零？")
                    .render(),
            )
            .with_html(
                "server_card",
                Card::new("Stateful：伺服器保存收合狀態的 Card")
                    .description("收合鈕呼叫 CardLinker::toggle，狀態存在伺服器。")
                    .server_collapsible(false, &card)
                    .key("runtime-card")
                    .push(Badge::new("CardLinker"))
                    .render(),
            )
            // On the submit button, not the form: `args="form"` dispatches a synthetic submit
            // to let guards cancel it, which a submit binding on the form itself would catch.
            .with_html(
                "greet",
                Button::new("打招呼")
                    .button_type(ButtonType::Submit)
                    .attribute("data-linker-call", "greet")
                    .attribute("data-linker-args", "form")
                    .render(),
            );
    }

    Ok(page)
}

/// Logs in a demo user. Only in debug mode: the demo has no real login page.
pub async fn login(auth: Auth<User>) -> laravel::Result<Redirect> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;

    let user = match User::query().filter(User::email.eq(DEMO_EMAIL)).first().await? {
        Some(user) => user,
        None => {
            create!(User {
                name: "Demo",
                email: DEMO_EMAIL,
                password: laravel::str::random(32)
            })
            .await?
        }
    };
    auth.login(&user).await?;

    Ok(redirect!(show))
}
