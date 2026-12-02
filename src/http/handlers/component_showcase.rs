use cg_component::{Badge, Button, ButtonType, Color, Component, Variant};
use laravel::prelude::*;
use laravel::view::{Html, View};

#[laravel::query]
pub struct ShowcaseQuery {
    color: Option<String>,
}

/// Renders the same components from Rust (`with_html`) and from the template (`cg_badge`,
/// `cg_button`). The selected color lives in the query string, so the page works without JavaScript.
pub async fn show(Query(query): Query<ShowcaseQuery>) -> View {
    let selected = query
        .color
        .and_then(|color| color.parse().ok())
        .unwrap_or(Color::Primary);

    view("showcase", data! { selected => selected.as_str() })
        .with_html("color_badges", color_badges(selected))
        .with_html("color_picker", color_picker(selected))
}

fn color_badges(selected: Color) -> Html {
    let mut html = String::new();
    for color in Color::ALL {
        let badge = Badge::new(color.as_str()).color(*color).rounded(*color == selected);
        badge.write_html(&mut html);
    }
    Html::raw(html)
}

fn color_picker(selected: Color) -> Html {
    let mut html = String::new();
    for color in Color::ALL {
        let variant = if *color == selected {
            Variant::Solid
        } else {
            Variant::Outline
        };
        Button::new(color.as_str())
            .color(*color)
            .variant(variant)
            .button_type(ButtonType::Submit)
            .name("color")
            .value(color.as_str())
            .write_html(&mut html);
    }
    Html::raw(html)
}
