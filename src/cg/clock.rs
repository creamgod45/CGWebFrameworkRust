//! A render fragment: the server time, re-rendered on demand (`data-render-name="clock"`).

use cg_component::runtime::render::RenderInput;
use cg_component::{Badge, Color, Component, escape};
use laravel::view::Html;

pub const NAME: &str = "clock";

pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let label = input.param("label").unwrap_or("伺服器時間");
    let now = laravel::now().strftime("%H:%M:%S").to_string();
    let badge = Badge::new(input.method.as_str()).color(Color::Info).render();

    Ok(Html::raw(format!(
        r#"<p class="flex items-center gap-2"><span>{}：<time>{}</time></span>{}</p>"#,
        escape(label),
        escape(&now),
        badge.as_str()
    )))
}
