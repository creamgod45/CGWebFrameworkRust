//! The structural comparison the parity tests share.
//!
//! "Same structure" means the same element tree, tag names, attribute names and values, class
//! lists and text. Whitespace between tags and attribute order are ignored: Blade indents its
//! output, and neither affects CSS selectors or the JavaScript runtime.

#![allow(dead_code)]

use scraper::{ElementRef, Html, Node};

pub fn assert_same_structure(php: &str, rust: &str) {
    let php = normalize(php);
    let rust = normalize(rust);

    assert_eq!(rust, php, "\nRust output differs from the PHP snapshot\n");
}

pub fn normalize(markup: &str) -> String {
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
