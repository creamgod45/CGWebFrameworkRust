//! Rust components must produce the same HTML structure as the PHP package, so the shared CSS and
//! JavaScript keep working. The fixtures are copies of the PHP repository's visual snapshots
//! (`tests/Snapshots/ComponentShowcase/`); refresh them with `scripts/sync-php-assets.sh`.
//!
//! "Same structure" means the same element tree, tag names, attribute names and values, class
//! lists and text. Whitespace between tags and attribute order are ignored: Blade indents its
//! output, and neither affects CSS selectors or the JavaScript runtime.

use cg_component::{
    Alert, Badge, Button, Card, Color, Component, Content, Direction, FieldSet, Gap, Modal, ProgressBar, ProgressColor,
    SegmentedControl, Select, Size, Stack, TextArea, TextInput, Toggle, Variant,
};
mod support;

use scraper::{Html, Selector};
use support::{assert_same_structure, normalize};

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

fn badge_row(labels: &[(&str, Color)]) -> Stack {
    labels.iter().fold(
        Stack::new().direction(Direction::Row).gap(Gap::Sm).wrap(true),
        |stack, (label, color)| stack.push(Badge::new(*label).color(*color)),
    )
}

#[test]
fn a_card_with_a_badge_stack_matches_the_php_overview_snapshot() {
    let rust = Card::new("成熟框架的組合邊界")
        .description("最小元件保持單一職責，上層集合只負責型別、排序與生命週期。")
        .push(badge_row(&[
            ("Component", Color::Primary),
            ("Form / Actions / Entries", Color::Info),
            ("Page", Color::Warning),
            ("Cluster", Color::Success),
        ]))
        .render();

    assert_same_structure(&php_nth("overview", "card", 0), rust.as_str());
}

#[test]
fn a_catalog_group_card_matches_the_php_catalog_snapshot() {
    let names = ["Badge", "Heading", "Icon", "Image", "Label", "Separator", "Stack"];
    let rust = Card::new("基礎呈現")
        .description("7 components · primitive")
        .push(badge_row(&names.map(|name| (name, Color::Neutral))))
        .render();

    assert_same_structure(&php_nth("catalog", "card", 0), rust.as_str());
}

#[test]
fn a_card_with_actions_matches_the_php_interactions_snapshot() {
    let rust = Card::new("漸進增強互動")
        .description("Modal 開關使用原生按鈕與本地狀態。")
        .action(
            Button::new("查看互動邊界")
                .icon("info")
                .opens_modal("catalog-architecture"),
        )
        .render();

    assert_same_structure(&php_nth("interactions", "card", 0), rust.as_str());
}

#[test]
fn a_titled_alert_matches_the_php_overview_snapshot() {
    let rust = Alert::new("Catalog 已顯式註冊 61 個公開元件。")
        .title("Component → Schema → Page → Cluster")
        .success()
        .render();

    assert_same_structure(&php_nth("overview", "alert", 0), rust.as_str());
}

#[test]
fn a_progress_bar_matches_the_php_overview_snapshot() {
    let rust = ProgressBar::new("公開元件註冊完整度")
        .value(100.0)
        .color(ProgressColor::Success)
        .show_label(true)
        .render();

    assert_same_structure(&php_nth("overview", "progress-bar", 0), rust.as_str());
}

#[test]
fn the_project_settings_fieldset_matches_the_php_fields_snapshot() {
    let rust = FieldSet::new("專案設定")
        .key("project-settings")
        .description("同一個 Form 可自由堆疊任意數量的 Field Component。")
        .columns(2)
        .push(
            TextInput::new("project_name")
                .label("專案名稱")
                .placeholder("例如：Customer Portal")
                .required(true),
        )
        .push(
            Select::new("locale")
                .label("預設語系")
                .options([("zh-TW", "繁體中文"), ("en", "English")])
                .selected("zh-TW"),
        )
        .push(
            SegmentedControl::new("density")
                .label("介面密度")
                .option("comfortable", "舒適")
                .option("compact", "緊湊")
                .selected("comfortable")
                .block(true),
        )
        .push(Toggle::new("notifications").label("啟用狀態通知").checked(true))
        .push(TextArea::new("notes").label("備註").rows(3))
        .render();

    assert_same_structure(&php_nth("fields", "field-set", 0), rust.as_str());
}

#[test]
fn the_architecture_modal_matches_the_php_interactions_snapshot() {
    let rust = Modal::new("catalog-architecture")
        .title("互動仍是 opt-in")
        .description("只有明確宣告的元件才會掛載客戶端 state、Linker 或 renderBlade。")
        .push(Content::from(
            "靜態 Component 預設不建立伺服器 instance，也不產生額外請求。",
        ))
        .render();

    assert_same_structure(&php_nth("interactions", "modal", 0), rust.as_str());
}

// Cases the snapshots don't cover, rendered with `php artisan tinker` in the PHP repository.

#[test]
fn a_collapsible_card_matches_php() {
    // Card::make("Billing")->collapsible(true, true)->body("x")
    let php = r#"<article class="cg-card cg-card--default" data-state-init="collapsed=true" data-component="card" data-component-key="card-58dcc9a908" data-render-blade-object="card-58dcc9a908" data-render-allow="state:read state:write"><div class="cg-card__header"><div class="cg-card__heading"><h3 class="cg-card__title">Billing</h3></div><button type="button" class="cg-card__toggle" data-state-toggle="collapsed" aria-label="切換內容">⌄</button></div><div class="cg-card__content" data-state-show="!collapsed">x</div></article>"#;
    let rust = Card::new("Billing")
        .collapsible(true, true)
        .push(Content::from("x"))
        .render();

    assert_same_structure(php, rust.as_str());
}

#[test]
fn a_dismissible_alert_matches_php() {
    // Alert::make("Bye")->danger()->key("a1")->dismissible(true, "Close")
    let php = r#"<div class="cg-feedback cg-alert cg-feedback--danger" data-state-init="visible=true" data-component="alert" role="alert" aria-live="assertive" aria-atomic="true" data-state-show="visible" data-render-blade-object="alert-a4ccefc60d0b" data-render-allow="state:read state:write"><span class="cg-feedback__icon"><svg class="cg-icon cg-icon--md" data-component="icon" data-icon="x" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" focusable="false" aria-hidden="true"><path d="M6 6l12 12" /><path d="M18 6 6 18" /></svg></span><div class="cg-feedback__body"><div class="cg-feedback__message">Bye</div></div><button type="button" class="cg-feedback__close" data-state-set="visible=false" aria-label="Close">×</button></div>"#;
    let rust = Alert::new("Bye").danger().key("a1").dismissible("Close").render();

    assert_same_structure(php, rust.as_str());
}

#[test]
fn a_fractional_progress_bar_matches_php() {
    // ProgressBar::make("Files")->range(0, 3)->value(2)->showValue()
    let php = r#"<div class="cg-progress-bar-shell" data-component="progress-bar"><div class="cg-progress__heading"><span class="cg-progress__value">66.6666666667%</span></div><div class="cg-progress-bar cg-progress-bar--primary cg-progress-bar--md " role="progressbar" aria-label="Files" aria-valuemin="0" aria-valuemax="3" aria-valuenow="2" aria-valuetext="66.6666666667%"><span class="cg-progress-bar__fill" style="width: 66.666666666667%"></span></div></div>"#;
    let rust = ProgressBar::new("Files")
        .range(0.0, 3.0)
        .value(2.0)
        .show_value(true)
        .render();

    assert_same_structure(php, rust.as_str());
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

/// The outer HTML of the `index`th `data-component` element in a PHP snapshot.
fn php_nth(page: &str, component: &str, index: usize) -> String {
    let source = std::fs::read_to_string(fixture_path(&format!("{page}.html"))).expect("snapshot page");
    let document = Html::parse_fragment(&source);
    let selector = Selector::parse(&format!(r#"[data-component="{component}"]"#)).unwrap();

    document
        .select(&selector)
        .nth(index)
        .unwrap_or_else(|| panic!("no {component} #{index} in {page}.html"))
        .html()
}

fn fixture_path(name: &str) -> String {
    format!("{}/tests/fixtures/php/{name}", env!("CARGO_MANIFEST_DIR"))
}
