use std::collections::HashMap;
use std::fmt::Write;
use std::sync::{OnceLock, RwLock};

use crate::Component;
use crate::attributes::Attributes;
use crate::html::escape;
use crate::options::IconSize;

/// An SVG icon from the registry, rendering like `Icon/IconView.blade.php`.
#[derive(Clone, Debug)]
pub struct Icon {
    name: String,
    size: IconSize,
    label: Option<String>,
    attributes: Attributes,
}

impl Icon {
    /// # Panics
    ///
    /// Panics when no icon is registered under `name`, as the PHP registry throws.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();

        if let Err(message) = IconDefinition::find(&name) {
            panic!("{message}");
        }

        Self {
            name,
            size: IconSize::Md,
            label: None,
            attributes: Attributes::default(),
        }
    }

    #[must_use]
    pub const fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// A label makes the icon meaningful (`role="img"`); without one it is decorative.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Merges a set of extra attributes, as PHP's `attributes([...])`.
    #[must_use]
    pub fn attributes(mut self, attributes: Attributes) -> Self {
        self.attributes.merge(attributes);
        self
    }

    #[must_use]
    pub fn attribute(mut self, name: &str, value: impl Into<crate::AttributeValue>) -> Self {
        self.attributes.set(name, value);
        self
    }

    #[must_use]
    pub fn class(mut self, classes: &str) -> Self {
        self.attributes.add_classes(classes.split_whitespace());
        self
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Component for Icon {
    fn write_html(&self, html: &mut String) {
        let definition = IconDefinition::find(&self.name).expect("icon was checked when it was created");
        let size_class = format!("cg-icon--{}", self.size);

        let _ = write!(
            html,
            "<svg{} data-component=\"icon\" data-icon=\"{}\" viewBox=\"{}\" fill=\"none\" stroke=\"currentColor\" \
             stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\" focusable=\"false\"",
            self.attributes.render(&["cg-icon", &size_class]),
            escape(&self.name),
            escape(&definition.view_box),
        );

        match &self.label {
            None => html.push_str(" aria-hidden=\"true\""),
            Some(label) => {
                let _ = write!(html, " role=\"img\" aria-label=\"{}\"", escape(label));
            }
        }

        html.push('>');
        for path in &definition.paths {
            let _ = write!(html, "<path d=\"{}\" />", escape(path));
        }
        html.push_str("</svg>");
    }
}

/// An icon argument: a name becomes a small icon (as PHP's string shortcut does), an [`Icon`]
/// is used as configured.
pub struct IconInput(Icon);

impl IconInput {
    #[must_use]
    pub fn into_icon(self) -> Icon {
        self.0
    }
}

impl From<&str> for IconInput {
    fn from(name: &str) -> Self {
        Self(Icon::new(name).size(IconSize::Sm))
    }
}

impl From<Icon> for IconInput {
    fn from(icon: Icon) -> Self {
        Self(icon)
    }
}

/// The registry's entry for one icon: a `viewBox` and its stroke paths.
#[derive(Clone, Debug)]
pub struct IconDefinition {
    pub view_box: String,
    pub paths: Vec<String>,
}

impl IconDefinition {
    /// Registers or replaces an application icon. Icons are whitelisted by name so business data
    /// can never inject arbitrary SVG markup...
    ///
    /// # Errors
    ///
    /// Fails when the name isn't kebab-case, there are no paths, or the `viewBox` isn't four numbers.
    pub fn register(name: &str, paths: &[&str], view_box: &str) -> Result<(), String> {
        validate_name(name)?;

        let paths: Vec<String> = paths
            .iter()
            .filter(|path| !path.is_empty())
            .map(|path| (*path).to_owned())
            .collect();
        if paths.is_empty() {
            return Err(format!("Icon [{name}] 至少需要一條 SVG path。"));
        }

        let numbers: Vec<&str> = view_box.split_whitespace().collect();
        if numbers.len() != 4 || numbers.iter().any(|number| number.parse::<f64>().is_err()) {
            return Err(format!("Icon [{name}] 的 viewBox 不合法。"));
        }

        custom_icons().write().expect("icon registry lock").insert(
            name.to_owned(),
            Self {
                view_box: numbers.join(" "),
                paths,
            },
        );

        Ok(())
    }

    /// # Errors
    ///
    /// Fails when the name is invalid or not registered.
    pub fn find(name: &str) -> Result<Self, String> {
        validate_name(name)?;

        if let Some(definition) = custom_icons().read().expect("icon registry lock").get(name) {
            return Ok(definition.clone());
        }

        BUILT_INS
            .iter()
            .find(|(built_in, _)| *built_in == name)
            .map(|(_, paths)| Self {
                view_box: "0 0 24 24".to_owned(),
                paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            })
            .ok_or_else(|| format!("沒有註冊的 Icon [{name}]；可用：{}。", Self::names().join(", ")))
    }

    #[must_use]
    pub fn names() -> Vec<String> {
        let mut names: Vec<String> = BUILT_INS.iter().map(|(name, _)| (*name).to_owned()).collect();
        for name in custom_icons().read().expect("icon registry lock").keys() {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }
}

fn custom_icons() -> &'static RwLock<HashMap<String, IconDefinition>> {
    static CUSTOM: OnceLock<RwLock<HashMap<String, IconDefinition>>> = OnceLock::new();
    CUSTOM.get_or_init(RwLock::default)
}

fn validate_name(name: &str) -> Result<(), String> {
    let mut characters = name.chars();
    let valid = characters.next().is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');

    if valid {
        Ok(())
    } else {
        Err(format!("Icon 名稱要用 kebab-case：[{name}]。"))
    }
}

/// Kept in sync with `App\Component\Icon\IconRegistry::BUILT_INS` (all use `0 0 24 24`).
const BUILT_INS: &[(&str, &[&str])] = &[
    ("check", &["M5 12.5l4 4L19 6.5"]),
    ("chevron-down", &["m6 9 6 6 6-6"]),
    ("chevron-right", &["m9 18 6-6-6-6"]),
    ("copy", &["M9 9h10v10H9z", "M5 15V5h10"]),
    (
        "grip",
        &[
            "M9 6h.01",
            "M15 6h.01",
            "M9 12h.01",
            "M15 12h.01",
            "M9 18h.01",
            "M15 18h.01",
        ],
    ),
    ("search", &["m21 21-4.35-4.35", "M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z"]),
    ("menu", &["M4 6h16", "M4 12h16", "M4 18h16"]),
    (
        "info",
        &["M12 16v-4", "M12 8h.01", "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z"],
    ),
    (
        "warning",
        &[
            "M12 9v4",
            "M12 17h.01",
            "M10.3 3.7 2.6 17a2 2 0 0 0 1.7 3h15.4a2 2 0 0 0 1.7-3L13.7 3.7a2 2 0 0 0-3.4 0Z",
        ],
    ),
    ("x", &["M6 6l12 12", "M18 6 6 18"]),
    (
        "user",
        &["M20 21a8 8 0 0 0-16 0", "M12 13a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z"],
    ),
    ("image", &["M4 5h16v14H4z", "m4 16 4-4 3 3 3-3 6 6", "M15.5 9h.01"]),
    ("file", &["M6 2h8l4 4v16H6z", "M14 2v5h5"]),
    ("download", &["M12 3v12", "m7 10 5 5 5-5", "M5 21h14"]),
    (
        "audio",
        &["M9 18V5l10-2v13", "M9 18a3 3 0 1 1-3-3h3", "M19 16a3 3 0 1 1-3-3h3"],
    ),
];
