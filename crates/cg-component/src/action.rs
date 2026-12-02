use std::fmt::Write;

use crate::attributes::Attributes;
use crate::html::{Content, escape};
use crate::icon::Icon;
use crate::options::{Color, IconPosition, Size, Variant};

/// What [`Button`](crate::Button) and [`Link`](crate::Link) share, as PHP's abstract `Action`.
#[derive(Clone, Debug)]
pub(crate) struct ActionParts {
    pub label: Content,
    pub color: Color,
    pub size: Size,
    pub variant: Variant,
    pub icon: Option<Icon>,
    pub icon_position: IconPosition,
    pub disabled: bool,
    pub icon_only: bool,
    pub accessible_label: Option<String>,
    pub attributes: Attributes,
}

impl ActionParts {
    pub fn new(label: Content) -> Self {
        Self {
            label,
            color: Color::Primary,
            size: Size::Md,
            variant: Variant::Solid,
            icon: None,
            icon_position: IconPosition::Before,
            disabled: false,
            icon_only: false,
            accessible_label: None,
            attributes: Attributes::default(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.icon_only && self.icon.is_none() {
            return Err("iconOnly Action 必須設定 icon。".to_owned());
        }
        if self.icon_only && self.resolved_accessible_label().is_none() {
            return Err("iconOnly Action 需要純文字 accessible label。".to_owned());
        }
        Ok(())
    }

    pub fn resolved_accessible_label(&self) -> Option<&str> {
        self.accessible_label
            .as_deref()
            .filter(|label| !label.trim().is_empty())
            .or_else(|| self.label.as_text())
            .filter(|label| !label.trim().is_empty())
    }

    /// `cg-action <kind> cg-action--<variant> --<color> --<size> [--icon-only]`.
    pub fn classes(&self, kind: &'static str) -> Vec<String> {
        let mut classes = vec![
            "cg-action".to_owned(),
            kind.to_owned(),
            format!("cg-action--{}", self.variant),
            format!("cg-action--{}", self.color),
            format!("cg-action--{}", self.size),
        ];
        if self.icon_only {
            classes.push("cg-action--icon-only".to_owned());
        }
        classes
    }

    /// ` aria-label="…"` for an icon-only action.
    pub fn write_accessible_label(&self, html: &mut String) {
        if self.icon_only {
            let label = self.resolved_accessible_label().unwrap_or_default();
            let _ = write!(html, " aria-label=\"{}\"", escape(label));
        }
    }

    /// The icon(s) and the label span.
    pub fn write_content(&self, html: &mut String) {
        use crate::Component;

        let icon = |position| self.icon.as_ref().filter(|_| self.icon_position == position);
        if let Some(icon) = icon(IconPosition::Before) {
            icon.write_html(html);
        }
        let label_class = if self.icon_only {
            "cg-action__label cg-visually-hidden"
        } else {
            "cg-action__label"
        };
        let _ = write!(html, "<span class=\"{label_class}\">{}</span>", self.label.to_markup());
        if let Some(icon) = icon(IconPosition::After) {
            icon.write_html(html);
        }
    }
}

/// Builder methods every action has. `$parts` names the [`ActionParts`] field.
macro_rules! action_builders {
    ($type:ty) => {
        impl $type {
            #[must_use]
            pub const fn color(mut self, color: $crate::Color) -> Self {
                self.parts.color = color;
                self
            }

            #[must_use]
            pub const fn size(mut self, size: $crate::Size) -> Self {
                self.parts.size = size;
                self
            }

            #[must_use]
            pub const fn variant(mut self, variant: $crate::Variant) -> Self {
                self.parts.variant = variant;
                self
            }

            /// A registered icon name (rendered small, as in PHP) or a configured [`Icon`](crate::Icon).
            #[must_use]
            pub fn icon(mut self, icon: impl Into<$crate::IconInput>) -> Self {
                self.parts.icon = Some(icon.into().into_icon());
                self
            }

            #[must_use]
            pub const fn icon_position(mut self, position: $crate::IconPosition) -> Self {
                self.parts.icon_position = position;
                self
            }

            /// Shows only the icon and hides the label visually. The accessible label defaults to
            /// the text label; an `Html` label needs an explicit one.
            #[must_use]
            pub fn icon_only(mut self, accessible_label: Option<&str>) -> Self {
                self.parts.icon_only = true;
                self.parts.accessible_label = accessible_label.map(str::to_owned);
                self
            }

            #[must_use]
            pub const fn disabled(mut self, disabled: bool) -> Self {
                self.parts.disabled = disabled;
                self
            }

            /// Sets a client state key when clicked (`data-state-set="key=<json>"`), as PHP's
            /// `stateSet`.
            ///
            /// # Panics
            ///
            /// Panics when the key isn't a valid state key.
            #[must_use]
            pub fn state_set(self, key: &str, value: impl Into<serde_json::Value>) -> Self {
                $crate::button::assert_state_key(key);
                let encoded = format!("{key}={}", value.into());
                self.attribute("data-state-set", encoded)
            }

            /// Toggles a boolean client state key when clicked.
            ///
            /// # Panics
            ///
            /// Panics when the key isn't a valid state key.
            #[must_use]
            pub fn state_toggle(self, key: &str) -> Self {
                $crate::button::assert_state_key(key);
                self.attribute("data-state-toggle", key)
            }

            #[must_use]
            pub fn opens_modal(self, key: &str) -> Self {
                self.state_set(key, true)
            }

            #[must_use]
            pub fn closes_modal(self, key: &str) -> Self {
                self.state_set(key, false)
            }

            /// Merges a set of extra attributes, as PHP's `attributes([...])`.
            #[must_use]
            pub fn attributes(mut self, attributes: $crate::Attributes) -> Self {
                self.parts.attributes.merge(attributes);
                self
            }

            #[must_use]
            pub fn attribute(mut self, name: &str, value: impl Into<$crate::AttributeValue>) -> Self {
                self.parts.attributes.set(name, value);
                self
            }

            #[must_use]
            pub fn class(mut self, classes: &str) -> Self {
                self.parts.attributes.add_classes(classes.split_whitespace());
                self
            }
        }
    };
}

pub(crate) use action_builders;
