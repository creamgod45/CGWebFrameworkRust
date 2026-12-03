//! renderBlade 的實測頁，PHP `RenderDemoController`。

use cg_component::runtime::render::RenderInput;
use laravel::prelude::*;
use laravel::view::{Html, View};

/// `data-render-name`（PHP 版是 Controller 類別名稱）
pub const NAME: &str = "render-demo";

pub async fn index() -> View {
    view("pages.render-demo", data! {})
}

/// 被 render 端點呼叫時渲染的片段（PHP `renderCallSafely`）
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    view(
        "pages.render-fragment",
        data! {
            // 每次渲染都給一組唯一 id，四種 method 同時存在時才不會互相搶
            uid => format!("frag-{}", laravel::str::random(6)),
            method => input.method.as_str(),
            // params 是不可信輸入，只挑要的鍵，其餘丟掉
            title => input.param("title").unwrap_or("(no title)"),
            rendered_at => crate::support::now().strftime("%H:%M:%S").to_string(),
        },
    )
    .render()
}
