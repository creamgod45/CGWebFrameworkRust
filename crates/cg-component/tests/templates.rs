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
