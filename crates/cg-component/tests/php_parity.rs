//! Rust components must produce the same HTML structure as the PHP package, so the shared CSS and
//! JavaScript keep working. The fixtures are copies of the PHP repository's visual snapshots
//! (`tests/Snapshots/ComponentShowcase/`); refresh them with `scripts/sync-php-assets.sh`.
//!
//! "Same structure" means the same element tree, tag names, attribute names and values, class
//! lists and text. Whitespace between tags and attribute order are ignored: Blade indents its
//! output, and neither affects CSS selectors or the JavaScript runtime.

use cg_component::{Badge, Button, Color, Component, Size, Variant};
use scraper::{ElementRef, Html, Node, Selector};

#[test]
fn badges_match_the_php_overview_snapshot() {
    let cases = [
        ("Component", Color::Primary),
        ("Form / Actions / Entries", Color::Info),
        ("Page", Color::Warning),
        ("Cluster", Color::Success),
    ];

    for (label, color) in cases {
        let rust = Badge::new(label).color(color).render();

        assert_same_structure(&php_component("overview", "badge", label), rust.as_str());
    }
}

#[test]
fn the_default_badge_matches_the_php_catalog_snapshot() {
    let rust = Badge::new("Badge").render();

    assert_same_structure(&php_component("catalog", "badge", "Badge"), rust.as_str());
}

#[test]
fn an_icon_button_matches_the_php_fields_snapshot() {
    let rust = Button::new("儲存設定").icon("check").render();

    assert_same_structure(&php_component("fields", "button", "儲存設定"), rust.as_str());
}

#[test]
fn a_state_button_matches_the_php_interactions_snapshot() {
    let rust = Button::new("查看互動邊界")
        .icon("info")
        .opens_modal("catalog-architecture")
        .render();

    assert_same_structure(&php_component("interactions", "button", "查看互動邊界"), rust.as_str());
}

#[test]
fn an_icon_only_button_matches_the_php_interactions_snapshot() {
    let rust = Button::new("關閉")
        .variant(Variant::Ghost)
        .color(Color::Neutral)
        .size(Size::Sm)
        .icon("x")
        .icon_only(None)
        .class("cg-modal-close")
        .closes_modal("catalog-architecture")
        .render();

    assert_same_structure(&php_component("interactions", "button", "關閉"), rust.as_str());
}

#[test]
fn the_comparison_catches_differences() {
    let php = normalize(&php_component("catalog", "badge", "Badge"));

    for rust in [
        Badge::new("Badge").color(Color::Primary).render(),
        Badge::new("Badge").rounded(false).render(),
        Badge::new("Badge").icon("check").render(),
        Badge::new("Badges").render(),
        Badge::new("Badge").attribute("data-x", "1").render(),
    ] {
        assert_ne!(normalize(rust.as_str()), php, "{}", rust.as_str());
    }
}

#[test]
fn the_fixtures_are_the_snapshots_the_manifest_describes() {
    let manifest = std::fs::read_to_string(fixture_path("manifest.json")).expect("manifest.json");

    for page in ["overview", "fields", "interactions", "catalog"] {
        assert!(
            manifest.contains(&format!("\"{page}.html\"")),
            "manifest lists {page}.html"
        );
    }
}

/// The outer HTML of the first `data-component` element in a PHP snapshot whose label is `label`.
fn php_component(page: &str, component: &str, label: &str) -> String {
    let source = std::fs::read_to_string(fixture_path(&format!("{page}.html"))).expect("snapshot page");
    let document = Html::parse_fragment(&source);
    let selector = Selector::parse(&format!(r#"[data-component="{component}"]"#)).unwrap();

    document
        .select(&selector)
        .find(|element| {
            element
                .text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                == label
        })
        .unwrap_or_else(|| panic!("no {component} labelled {label:?} in {page}.html"))
        .html()
}

fn assert_same_structure(php: &str, rust: &str) {
    let php = normalize(php);
    let rust = normalize(rust);

    assert_eq!(rust, php, "\nRust output differs from the PHP snapshot\n");
}

fn normalize(markup: &str) -> String {
    let fragment = Html::parse_fragment(markup);
    let root = fragment
        .root_element()
        .children()
        .find_map(ElementRef::wrap)
        .expect("markup has a root element");

    let mut lines = Vec::new();
    write_element(root, 0, &mut lines);
    lines.join("\n")
}

fn write_element(element: ElementRef<'_>, depth: usize, lines: &mut Vec<String>) {
    let mut attributes: Vec<(String, String)> = element
        .value()
        .attrs()
        .map(|(name, value)| {
            let value = if name == "class" {
                value.split_whitespace().collect::<Vec<_>>().join(" ")
            } else {
                value.to_owned()
            };
            (name.to_owned(), value)
        })
        .collect();
    attributes.sort();

    let attributes: String = attributes
        .iter()
        .map(|(name, value)| format!(" {name}={value:?}"))
        .collect();
    lines.push(format!(
        "{}<{}{attributes}>",
        "  ".repeat(depth),
        element.value().name()
    ));

    for child in element.children() {
        match child.value() {
            Node::Element(_) => write_element(ElementRef::wrap(child).unwrap(), depth + 1, lines),
            Node::Text(text) => {
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    lines.push(format!("{}{text:?}", "  ".repeat(depth + 1)));
                }
            }
            _ => {}
        }
    }
}

fn fixture_path(name: &str) -> String {
    format!("{}/tests/fixtures/php/{name}", env!("CARGO_MANIFEST_DIR"))
}
