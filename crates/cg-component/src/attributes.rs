use std::fmt::Write;

use crate::html::escape;

/// An attribute value: text, or a boolean where `true` renders `name=""` and `false` omits it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttributeValue {
    Text(String),
    Flag(bool),
}

impl From<&str> for AttributeValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for AttributeValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<bool> for AttributeValue {
    fn from(value: bool) -> Self {
        Self::Flag(value)
    }
}

macro_rules! numeric_attribute_values {
    ($($type:ty),*) => {
        $(impl From<$type> for AttributeValue {
            fn from(value: $type) -> Self {
                Self::Text(value.to_string())
            }
        })*
    };
}

numeric_attribute_values!(i32, i64, u32, u64, usize, f64);

/// Extra HTML attributes on a component's root element, mirroring the PHP `HasAttributes` trait:
/// the component's own classes come first, then caller classes, then other attributes in the
/// order they were set...
#[derive(Clone, Debug, Default)]
pub struct Attributes {
    classes: Vec<String>,
    entries: Vec<(String, AttributeValue)>,
}

impl Attributes {
    /// Sets an attribute, keeping its position if it was already set. `class` appends classes.
    ///
    /// # Panics
    ///
    /// Panics when the name isn't a valid HTML attribute name, as the PHP version throws.
    pub fn set(&mut self, name: &str, value: impl Into<AttributeValue>) {
        if let Err(message) = validate_name(name) {
            panic!("{message}");
        }

        let value = value.into();

        if name == "class" {
            if let AttributeValue::Text(classes) = value {
                self.add_classes(classes.split_whitespace());
            }
            return;
        }

        match self.entries.iter_mut().find(|(existing, _)| existing == name) {
            Some((_, existing)) => *existing = value,
            None => self.entries.push((name.to_owned(), value)),
        }
    }

    pub fn add_classes<I, S>(&mut self, classes: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.classes
            .extend(classes.into_iter().map(Into::into).filter(|class| !class.is_empty()));
    }

    /// Adds another set's classes and attributes; its attributes replace ones with the same name.
    pub fn merge(&mut self, other: Self) {
        self.classes.extend(other.classes);
        for (name, value) in other.entries {
            match self.entries.iter_mut().find(|(existing, _)| *existing == name) {
                Some((_, existing)) => *existing = value,
                None => self.entries.push((name, value)),
            }
        }
    }

    /// Drops an attribute (PHP `attributesHtml`'s `$except`).
    pub fn remove(&mut self, name: &str) {
        self.entries.retain(|(existing, _)| existing != name);
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&AttributeValue> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, value)| value)
    }

    /// Renders ` class="defaults extra" other="…"` (with a leading space when anything renders).
    #[must_use]
    pub fn render(&self, default_classes: &[&str]) -> String {
        let mut html = String::new();

        let classes: Vec<&str> = default_classes
            .iter()
            .copied()
            .chain(self.classes.iter().map(String::as_str))
            .filter(|class| !class.is_empty())
            .collect();

        if !classes.is_empty() {
            let _ = write!(html, " class=\"{}\"", escape(&classes.join(" ")));
        }

        for (name, value) in &self.entries {
            match value {
                AttributeValue::Flag(false) => {}
                AttributeValue::Flag(true) => {
                    let _ = write!(html, " {}=\"\"", escape(name));
                }
                AttributeValue::Text(text) => {
                    let _ = write!(html, " {}=\"{}\"", escape(name), escape(text));
                }
            }
        }

        html
    }
}

/// Accepts the names the PHP version accepts: `^[A-Za-z_:][A-Za-z0-9:._-]*$`.
///
/// # Errors
///
/// Returns a message naming the invalid attribute.
pub fn validate_name(name: &str) -> Result<(), String> {
    let mut characters = name.chars();

    let valid_start = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == ':');
    let valid_rest = characters.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '_' | '-'));

    if valid_start && valid_rest {
        Ok(())
    } else {
        Err(format!("不合法的 HTML 屬性名稱 [{name}]。"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_defaults_then_custom_classes_then_attributes_in_order() {
        let mut attributes = Attributes::default();
        attributes.set("data-x", "1");
        attributes.set("class", "extra more");
        attributes.set("hidden", true);
        attributes.set("data-x", "2");
        attributes.set("skipped", false);

        assert_eq!(
            attributes.render(&["base"]),
            r#" class="base extra more" data-x="2" hidden="""#
        );
    }

    #[test]
    fn escapes_values_like_php() {
        let mut attributes = Attributes::default();
        attributes.set("title", "\"<a href='x'>&</a>\"");

        assert_eq!(
            attributes.render(&[]),
            r#" title="&quot;&lt;a href=&#039;x&#039;&gt;&amp;&lt;/a&gt;&quot;""#
        );
    }

    #[test]
    #[should_panic(expected = "不合法的 HTML 屬性名稱")]
    fn rejects_invalid_names() {
        Attributes::default().set("on click", "x");
    }
}
