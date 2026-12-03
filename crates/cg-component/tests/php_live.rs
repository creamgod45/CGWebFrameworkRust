//! Cases the snapshots don't cover, rendered by the PHP package (`fixtures/php/live-cases.php`
//! writes `fixtures/php/live.json`). Each Rust builder mirrors the PHP chain of the same name.

mod support;

use cg_component::runtime::Allow;
use cg_component::runtime::render::RenderMethod;
use cg_component::{
    Actions, Button, Checkbox, Color, Component, Content, FieldSet, IconPosition, InputType, Label, Link, Modal,
    ModalVariant, SegmentedControl, Select, Size, TextArea, TextInput, Toggle, ToggleColor, Variant,
};
use cg_component::{Alert, Badge, Card, LinkerCall, ProgressBar, Stack};
use serde_json::json;
use support::assert_same_structure;

/// PHP's `data-render-name` is the controller class; Rust names fragments when registering them.
const CONTROLLER: &str = r"App\Component\Card\CardController";

fn php(case: &str) -> String {
    let path = format!("{}/tests/fixtures/php/live.json", env!("CARGO_MANIFEST_DIR"));
    let cases: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("live.json")).unwrap();
    cases[case]
        .as_str()
        .unwrap_or_else(|| panic!("no case {case}"))
        .to_owned()
}

fn check(case: &str, rust: &impl Component) {
    assert_same_structure(&php(case), rust.render().as_str());
}

#[test]
fn links() {
    check(
        "link_new_tab",
        &Link::new("Docs", "/docs")
            .variant(Variant::Ghost)
            .new_tab(true)
            .rel("help")
            .icon("info")
            .icon_position(IconPosition::After),
    );
    check(
        "link_disabled",
        &Link::new("Gone", "/x").disabled(true).state_set("a", 1),
    );
    check(
        "link_download_icon_only",
        &Link::new("Get", "https://x.test/f.pdf")
            .download(Some("f.pdf"))
            .icon("check")
            .icon_only(None),
    );
}

#[test]
fn text_inputs() {
    check(
        "text_input_full",
        &TextInput::new("user.email")
            .label("Email")
            .input_type(InputType::Email)
            .value("a@b.test")
            .placeholder("you@x")
            .autocomplete("email")
            .max_length(80)
            .required(true)
            .helper_text("We never share it")
            .error("Taken")
            .live("check"),
    );
    check(
        "text_input_number",
        &TextInput::new("qty")
            .input_type(InputType::Number)
            .min(1)
            .max(9)
            .step(0.5)
            .read_only(true)
            .id("qty-1")
            .class("w-20")
            .attribute("data-x", "y"),
    );
    check(
        "text_area",
        &TextArea::new("notes")
            .label("Notes")
            .rows(3)
            .value("<b>hi</b>")
            .disabled(true)
            .helper_text("Optional"),
    );
}

#[test]
fn selects() {
    check(
        "select_grouped",
        &Select::new("city")
            .label("City")
            .placeholder("Pick one")
            .required(true)
            .option("tpe", "Taipei")
            .group("Japan", [("tyo", "Tokyo"), ("osa", "Osaka")])
            .selected("osa"),
    );
    check(
        "select_placeholder",
        &Select::new("city").placeholder("Pick one").option("tpe", "Taipei"),
    );
    check(
        "select_multiple",
        &Select::new("tags")
            .label("Tags")
            .multiple(true)
            .options([("a", "A"), ("b", "B"), ("c", "C")])
            .selected("a")
            .selected("c")
            .error("Pick fewer"),
    );
}

#[test]
fn checkboxes_and_toggles() {
    check(
        "checkbox",
        &Checkbox::new("terms")
            .label("I agree")
            .checked(true)
            .required(true)
            .error("Required"),
    );
    check(
        "checkbox_plain",
        &Checkbox::new("flag").value("yes").unchecked_value(None).disabled(true),
    );
    check(
        "toggle",
        &Toggle::new("alerts")
            .label("Alerts")
            .color(ToggleColor::Success)
            .size(Size::Lg)
            .inline(true)
            .read_only(true)
            .helper_text("Push only"),
    );
}

#[test]
fn segmented_controls() {
    check(
        "segmented",
        &SegmentedControl::new("view")
            .label("View")
            .options([("grid", "Grid"), ("list", "List"), ("map", "Map")])
            .selected("list")
            .disable_options(["map"])
            .size(Size::Sm)
            .required(true)
            .error("Bad")
            .helper_text("How to show"),
    );
    check(
        "segmented_unlabelled",
        &SegmentedControl::new("mode").option("a", "A").disabled(true),
    );
}

#[test]
fn field_sets() {
    check(
        "field_set",
        &FieldSet::new("Account")
            .push(TextInput::new("name").label("Name"))
            .key("acct")
            .description("Basics")
            .columns(3)
            .disabled(true)
            .hide_legend(true),
    );
}

#[test]
fn modals() {
    check(
        "modal_full",
        &Modal::new("edit_user")
            .title("Edit user")
            .description("Change details")
            .variant(ModalVariant::Right)
            .is_static(true)
            .autofocus("#name")
            .push(TextInput::new("name").label("Name"))
            .action(Button::new("Cancel").closes_modal("edit_user"))
            .action(Link::new("Help", "/help")),
    );
    check(
        "modal_label_only",
        &Modal::new("peek.panel")
            .label("Preview")
            .close_button(false)
            .push(Content::from("Hello")),
    );
}

#[test]
fn labels_and_action_groups() {
    check("label_hidden", &Label::new("Search").for_id("q").visually_hidden(true));
    check(
        "actions_with_link",
        &Actions::new()
            .push(Button::new("Save"))
            .push(Link::new("Cancel", "/back").variant(Variant::Outline)),
    );
}

#[test]
fn hidden_nodes_render_nothing() {
    assert_eq!(php("node_hidden_badge").trim(), "");
    assert_eq!(Badge::new("Gone").hidden(true).render().as_str(), "");

    check(
        "node_stack_skips_hidden",
        &Stack::new()
            .push(Badge::new("A"))
            .push(Badge::new("B").visible(false))
            .push(Badge::new("C")),
    );
}

#[test]
fn render_fragments_mount_on_the_root() {
    check(
        "node_render_blade_button",
        &Button::new("Reload")
            .render_object("panel", &[Allow::Render, Allow::StateRead])
            .render_blade(
                CONTROLLER,
                RenderMethod::Components,
                &[("pageSize", "10"), ("user_id", "3")],
                Some("#out"),
            ),
    );
    check(
        "node_render_auto_stack",
        &Stack::new()
            .push(Badge::new("Loading"))
            .attribute("id", "report")
            .render_auto(CONTROLLER, RenderMethod::Components, &[("id", "3")]),
    );
}

#[test]
fn attribute_tokens_are_appended_once() {
    let badge = Badge::new("T")
        .attribute("aria-describedby", "a")
        .attribute_tokens("aria-describedby", "b a c");

    assert_eq!(
        badge.get_attribute("aria-describedby"),
        Some(&cg_component::AttributeValue::from("a b c"))
    );
    check("node_attribute_tokens", &badge);
}

#[test]
fn linker_calls_follow_php() {
    check(
        "node_linker_call_full",
        &Button::new("Save").linker_call(
            LinkerCall::new("save")
                .args(json!({ "id": 3 }))
                .extra(json!({ "x": 1 }))
                .confirm("Sure?")
                .debounce(200)
                .prevent(false),
        ),
    );
    check(
        "node_linker_call_link",
        &Link::new("Open", "/x")
            .linker_call("open")
            .render_object("nav", &[Allow::Render]),
    );
    check(
        "node_disabled_link_drops_interactions",
        &Link::new("Off", "/x")
            .disabled(true)
            .render_object("nav", &[Allow::Render])
            .linker_call("open"),
    );
    check(
        "node_select_linker_call",
        &Select::new("sort")
            .option("a", "A")
            .linker_call(LinkerCall::new("sort").on("change").prevent(false))
            .render_object("list", &[Allow::Render]),
    );
}

#[test]
fn every_component_has_the_node_methods() {
    check(
        "node_toggle_field_methods",
        &Toggle::new("dark")
            .label("Dark mode")
            .required(true)
            .error("Pick")
            .state("theme.dark")
            .value("on")
            .unchecked_value(Some("off".into()))
            .class("x")
            .render_object("prefs", &[Allow::Render]),
    );
    check(
        "node_label_attributes",
        &Label::new("Name")
            .for_id("n")
            .attribute("data-x", "1")
            .class("big")
            .render_object("lbl", &[Allow::Render]),
    );
    check(
        "node_card_key_title_body",
        &Card::untitled()
            .title("Later")
            .key("c-1")
            .components([Badge::new("X"), Badge::new("Y")])
            .render_object("card-obj", &[Allow::Render]),
    );
    check(
        "node_alert_key_render_object",
        &Alert::new("Hi")
            .key("a-9")
            .render_object("mine", &[Allow::Render])
            .attribute("data-q", "1"),
    );
    check(
        "node_alert_dismissible_overrides_object",
        &Alert::new("Hi")
            .key("a-9")
            .render_object("mine", &[Allow::Render])
            .dismissible("關閉通知"),
    );
    check(
        "node_field_set_render_object",
        &FieldSet::new("L")
            .push(TextInput::new("a"))
            .key("fs")
            .render_object("form-1", &[Allow::Render])
            .attribute_tokens("aria-label", "x"),
    );
    check(
        "node_modal_components",
        &Modal::new("m1")
            .title("T")
            .components([Badge::new("A"), Badge::new("B")])
            .render_object("modal-obj", &[Allow::Render]),
    );
    check(
        "node_progress_label",
        &ProgressBar::default()
            .label("Sync")
            .value(5.0)
            .render_object("p", &[Allow::Render]),
    );
}

#[test]
fn every_php_case_has_a_rust_counterpart() {
    let source = include_str!("php_live.rs");
    let path = format!("{}/tests/fixtures/php/live.json", env!("CARGO_MANIFEST_DIR"));
    let cases: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

    for case in cases.keys() {
        assert!(source.contains(&format!("\"{case}\"")), "{case} has no Rust check");
    }
    let _ = Color::Primary;
    let _ = Content::from("");
}
