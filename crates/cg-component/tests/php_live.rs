//! Cases the snapshots don't cover, rendered by the PHP package (`fixtures/php/live-cases.php`
//! writes `fixtures/php/live.json`). Each Rust builder mirrors the PHP chain of the same name.

mod support;

use cg_component::{
    Actions, Button, Checkbox, Color, Component, Content, FieldSet, IconPosition, InputType, Label, Link, Modal,
    ModalVariant, SegmentedControl, Select, Size, TextArea, TextInput, Toggle, ToggleColor, Variant,
};
use support::assert_same_structure;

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
            .with(|checkbox| checkbox.read_only(true).helper_text("Push only")),
    );
}

#[test]
fn segmented_controls() {
    check(
        "segmented",
        &SegmentedControl::new("view")
            .label("View")
            .option("grid", "Grid")
            .option("list", "List")
            .option("map", "Map")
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
fn every_php_case_has_a_rust_counterpart() {
    let source = include_str!("php_live.rs");
    let path = format!("{}/tests/fixtures/php/live.json", env!("CARGO_MANIFEST_DIR"));
    let cases: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

    for case in cases.keys() {
        assert!(source.contains(&format!("\"{case}\"")), "{case} has no Rust check");
    }
    let _ = Color::Primary;
}
