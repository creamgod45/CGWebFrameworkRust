use cg_component::{Badge, Button, ButtonType, Color, Component};
use laravel::view::minijinja::Environment;

fn render(template: &str) -> String {
    let mut environment = Environment::new();
    environment.set_auto_escape_callback(|_| laravel::view::minijinja::AutoEscape::Html);
    cg_component::jinja::add_functions(&mut environment);

    environment.render_str(template, ()).expect("template renders")
}

#[test]
fn template_functions_render_the_same_markup_as_the_builders() {
    assert_eq!(
        render(r#"{{ cg_badge("Draft", color="warning") }}"#),
        Badge::new("Draft").color(Color::Warning).render().into_string()
    );

    assert_eq!(
        render(r#"{{ cg_button("Save", icon="check", type="submit", attrs={"class": "w-full", "data-x": 1}) }}"#),
        Button::new("Save")
            .icon("check")
            .button_type(ButtonType::Submit)
            .class("w-full")
            .attribute("data-x", "1")
            .render()
            .into_string(),
    );
}

#[test]
fn template_labels_are_escaped_unless_marked_safe() {
    assert!(render(r#"{{ cg_badge("<b>x</b>") }}"#).contains("&lt;b&gt;x&lt;/b&gt;"));
    assert!(render(r#"{{ cg_badge("<b>x</b>"|safe) }}"#).contains("<b>x</b>"));
}

#[test]
fn invalid_options_fail_with_the_php_message() {
    let mut environment = Environment::new();
    cg_component::jinja::add_functions(&mut environment);

    let error = environment
        .render_str(r#"{{ cg_badge("x", color="pink") }}"#, ())
        .unwrap_err();
    assert!(error.to_string().contains("color 不支援 [pink]"), "{error}");

    let error = environment
        .render_str(r#"{{ cg_button("x", icon_only=true) }}"#, ())
        .unwrap_err();
    assert!(error.to_string().contains("iconOnly Action 必須設定 icon"), "{error}");

    let error = environment
        .render_str(r#"{{ cg_badge("x", colour="red") }}"#, ())
        .unwrap_err();
    assert!(error.to_string().contains("colour"), "{error}");
}

#[test]
fn boolean_button_values_follow_php() {
    assert!(render(r#"{{ cg_button("x", name="flag", value=true) }}"#).contains(r#"name="flag" value="1""#));
}

#[test]
fn container_templates_take_their_body_from_a_call_block() {
    let html = render(
        r#"{% call cg_card("Billing", description="Invoices") %}{% call cg_stack(direction="row", gap="sm", wrap=true) %}{{ cg_badge("Paid") }}{% endcall %}{% endcall %}"#,
    );

    assert_eq!(
        html,
        cg_component::Card::new("Billing")
            .description("Invoices")
            .push(
                cg_component::Stack::new()
                    .direction(cg_component::Direction::Row)
                    .gap(cg_component::Gap::Sm)
                    .wrap(true)
                    .push(Badge::new("Paid"))
            )
            .render()
            .into_string()
    );
}

#[test]
fn alert_and_progress_templates_match_the_builders() {
    assert_eq!(
        render(r#"{{ cg_alert("Saved", title="Done", type="success", dismissible="Close", key="k") }}"#),
        cg_component::Alert::new("Saved")
            .title("Done")
            .success()
            .key("k")
            .dismissible("Close")
            .render()
            .into_string()
    );

    assert_eq!(
        render(r#"{{ cg_progress_bar("Files", value=2, max=3, show_value=true, color="success") }}"#),
        cg_component::ProgressBar::new("Files")
            .range(0.0, 3.0)
            .value(2.0)
            .show_value(true)
            .color(cg_component::ProgressColor::Success)
            .render()
            .into_string()
    );
}

#[test]
fn template_card_bodies_escape_text_from_the_call_block() {
    let html = render(r#"{% call cg_card("T") %}{{ "<b>" }}{% endcall %}"#);

    assert!(html.contains("&lt;b&gt;"), "{html}");
}

mod support;

#[test]
fn the_fields_snapshot_renders_from_a_template() {
    let html = render(
        r#"{% call cg_field_set("專案設定", key="project-settings", description="同一個 Form 可自由堆疊任意數量的 Field Component。", columns=2) %}
            {{ cg_text_input("project_name", label="專案名稱", placeholder="例如：Customer Portal", required=true) }}
            {{ cg_select("locale", label="預設語系", options=[["zh-TW", "繁體中文"], ["en", "English"]], selected="zh-TW") }}
            {{ cg_segmented_control("density", label="介面密度", options=[["comfortable", "舒適"], ["compact", "緊湊"]], selected="comfortable", block=true) }}
            {{ cg_toggle("notifications", label="啟用狀態通知", checked=true) }}
            {{ cg_text_area("notes", label="備註", rows=3) }}
        {% endcall %}"#,
    );
    let source =
        std::fs::read_to_string(format!("{}/tests/fixtures/php/fields.html", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let document = scraper::Html::parse_fragment(&source);
    let php = document
        .select(&scraper::Selector::parse(r#"[data-component="field-set"]"#).unwrap())
        .next()
        .unwrap()
        .html();

    support::assert_same_structure(&php, &html);
}

#[test]
fn modal_link_and_field_templates_match_the_builders() {
    assert_eq!(
        render(
            r#"{% call cg_modal("edit", title="Edit", variant="right") %}{{ cg_link("Help", "/help", variant="ghost", new_tab=true) }}{% endcall %}"#
        ),
        cg_component::Modal::new("edit")
            .title("Edit")
            .variant(cg_component::ModalVariant::Right)
            .push(
                cg_component::Link::new("Help", "/help")
                    .variant(cg_component::Variant::Ghost)
                    .new_tab(true)
            )
            .render()
            .into_string()
    );

    assert_eq!(
        render(
            r#"{{ cg_select("tags", multiple=true, options={"a": "A", "Group": {"b": "B"}}, selected=["a", "b"], error="Bad", live="check") }}"#
        ),
        cg_component::Select::new("tags")
            .multiple(true)
            .option("a", "A")
            .group("Group", [("b", "B")])
            .selected("a")
            .selected("b")
            .error("Bad")
            .live("check")
            .render()
            .into_string()
    );

    assert_eq!(
        render(r#"{{ cg_checkbox("terms", label="OK", unchecked_value=none, value="yes") }}"#),
        cg_component::Checkbox::new("terms")
            .label("OK")
            .unchecked_value(None)
            .value("yes")
            .render()
            .into_string()
    );
}

#[test]
fn invalid_field_input_fails_instead_of_panicking() {
    let mut environment = Environment::new();
    cg_component::jinja::add_functions(&mut environment);

    for (template, message) in [
        (r#"{{ cg_text_input("1bad") }}"#, "Field name 不合法"),
        (r#"{{ cg_text_input("ok", id="9") }}"#, "Field id 不合法"),
        (r#"{{ cg_link("x", "javascript:alert(1)") }}"#, "Link url"),
        (r#"{% call cg_modal("m") %}x{% endcall %}"#, "title 或 accessible label"),
        (r#"{{ cg_segmented_control("s") }}"#, "至少需要一個 option"),
        (r#"{% call cg_field_set("L") %}{% endcall %}"#, "至少需要一個 Component"),
    ] {
        let error = environment.render_str(template, ()).unwrap_err();
        assert!(error.to_string().contains(message), "{template}: {error}");
    }
}
