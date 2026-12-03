use std::fmt::Write;

use crate::Component;
use crate::html::escape;
use crate::node::{NodeParts, node_builders};
use crate::options::{ProgressColor, Size};

/// A determinate or indeterminate progress bar, rendering like
/// `ProgressBar/ProgressBarView.blade.php` (with PHP's `HasProgressValue`).
///
/// ```
/// use cg_component::{Component, ProgressBar};
///
/// let html = ProgressBar::new("Upload").value(40.0).render();
/// assert!(html.as_str().contains(r#"aria-valuetext="40%""#));
/// ```
#[derive(Clone, Debug)]
pub struct ProgressBar {
    label: String,
    value: Option<f64>,
    min: f64,
    max: f64,
    show_value: bool,
    show_label: bool,
    prefix: String,
    suffix: String,
    color: ProgressColor,
    size: Size,
    node: NodeParts,
}

node_builders!(ProgressBar, node);

impl Default for ProgressBar {
    fn default() -> Self {
        Self::new("處理進度")
    }
}

impl ProgressBar {
    /// `label` is the accessible name; [`show_label`](Self::show_label) also prints it.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: None,
            min: 0.0,
            max: 100.0,
            show_value: false,
            show_label: false,
            prefix: String::new(),
            suffix: String::new(),
            color: ProgressColor::Primary,
            size: Size::Md,
            node: NodeParts::default(),
        }
    }

    /// The accessible name (PHP `label()`).
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The current value; without one the bar is indeterminate.
    #[must_use]
    pub const fn value(mut self, value: f64) -> Self {
        self.value = Some(value);
        self
    }

    #[must_use]
    pub const fn indeterminate(mut self) -> Self {
        self.value = None;
        self
    }

    /// # Panics
    ///
    /// Panics unless both are finite and `min < max`.
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        assert!(min.is_finite(), "Progress min 必須是有限數字。");
        assert!(max.is_finite(), "Progress max 必須是有限數字。");
        assert!(min < max, "Progress min 必須小於 max。");
        self.min = min;
        self.max = max;
        self
    }

    #[must_use]
    pub const fn show_value(mut self, show: bool) -> Self {
        self.show_value = show;
        self
    }

    #[must_use]
    pub const fn show_label(mut self, show: bool) -> Self {
        self.show_label = show;
        self
    }

    /// Shows the raw value with a unit (`3 / 5 files`) instead of a percentage.
    #[must_use]
    pub fn unit(mut self, suffix: impl Into<String>, prefix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self.prefix = prefix.into();
        self
    }

    #[must_use]
    pub const fn color(mut self, color: ProgressColor) -> Self {
        self.color = color;
        self
    }

    #[must_use]
    pub const fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Checks the rules PHP enforces when rendering.
    ///
    /// # Errors
    ///
    /// Returns the PHP version's message for the broken rule.
    pub fn validate(&self) -> Result<(), String> {
        if self.label.trim().is_empty() {
            return Err("Progress accessible label 必須是非空字串。".to_owned());
        }
        if let Some(value) = self.value {
            if !value.is_finite() {
                return Err("Progress value 必須是有限數字或 null。".to_owned());
            }
            if value < self.min || value > self.max {
                return Err("Progress value 必須介於 min 與 max 之間。".to_owned());
            }
        }
        Ok(())
    }

    fn reading(&self) -> Option<Reading> {
        let value = self.value?;
        let percent = (value - self.min) / (self.max - self.min) * 100.0;
        let display = if self.prefix.is_empty() && self.suffix.is_empty() {
            format!("{}%", number(percent))
        } else {
            format!("{}{}{}", self.prefix, number(value), self.suffix)
        };

        Some(Reading {
            value: number(value),
            percent,
            display,
        })
    }
}

struct Reading {
    value: String,
    percent: f64,
    display: String,
}

impl Component for ProgressBar {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics when [`validate`](ProgressBar::validate) fails, as the PHP view throws.
    fn write_markup(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }

        let reading = self.reading();
        let label = escape(&self.label);

        html.push_str("<div");
        html.push_str(&self.node.render(&["cg-progress-bar-shell"]));
        html.push_str(" data-component=\"progress-bar\">");

        let shown_value = reading.as_ref().filter(|_| self.show_value);
        if self.show_label || self.show_value {
            html.push_str("<div class=\"cg-progress__heading\">");
            if self.show_label {
                let _ = write!(html, "<span class=\"cg-progress__label\">{label}</span>");
            }
            if let Some(reading) = shown_value {
                let _ = write!(
                    html,
                    "<span class=\"cg-progress__value\">{}</span>",
                    escape(&reading.display)
                );
            }
            html.push_str("</div>");
        }

        let indeterminate = if reading.is_none() { " is-indeterminate" } else { "" };
        let _ = write!(
            html,
            "<div class=\"cg-progress-bar cg-progress-bar--{} cg-progress-bar--{}{indeterminate}\" role=\"progressbar\" aria-label=\"{label}\" aria-valuemin=\"{}\" aria-valuemax=\"{}\"",
            self.color,
            self.size,
            number(self.min),
            number(self.max),
        );

        match &reading {
            Some(reading) => {
                let _ = write!(
                    html,
                    " aria-valuenow=\"{}\" aria-valuetext=\"{}\"><span class=\"cg-progress-bar__fill\" style=\"width: {}%\"></span>",
                    reading.value,
                    escape(&reading.display),
                    php_float(reading.percent),
                );
            }
            None => html.push_str("><span class=\"cg-progress-bar__fill\"></span>"),
        }

        html.push_str("</div></div>");
    }
}

/// A circular progress indicator (PHP `ProgressIndicator`, with `HasProgressValue`).
///
/// ```
/// use cg_component::{Component, ProgressIndicator};
///
/// let html = ProgressIndicator::new("結帳進度").value(66.0).show_value(true).render();
/// assert!(html.as_str().contains(r#"stroke-dashoffset="34""#));
/// ```
#[derive(Clone, Debug)]
pub struct ProgressIndicator {
    bar: ProgressBar,
    color: ProgressColor,
    size: &'static str,
}

impl ProgressIndicator {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            bar: ProgressBar::new(label),
            color: ProgressColor::Primary,
            size: "md",
        }
    }

    #[must_use]
    pub fn value(mut self, value: f64) -> Self {
        self.bar = self.bar.value(value);
        self
    }

    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.bar = self.bar.range(min, max);
        self
    }

    #[must_use]
    pub fn show_value(mut self, show: bool) -> Self {
        self.bar = self.bar.show_value(show);
        self
    }

    #[must_use]
    pub fn unit(mut self, suffix: impl Into<String>, prefix: impl Into<String>) -> Self {
        self.bar = self.bar.unit(suffix, prefix);
        self
    }

    #[must_use]
    pub const fn color(mut self, color: ProgressColor) -> Self {
        self.color = color;
        self
    }

    /// # Panics
    ///
    /// Panics unless `sm`, `md`, `lg` or `xl`.
    #[must_use]
    pub fn size(mut self, size: &str) -> Self {
        self.size = match size {
            "sm" => "sm",
            "md" => "md",
            "lg" => "lg",
            "xl" => "xl",
            _ => panic!("ProgressIndicator size 只接受 sm、md、lg 或 xl。"),
        };
        self
    }

    /// Extra classes on the root (PHP `class()`).
    #[must_use]
    pub fn class(mut self, classes: &str) -> Self {
        self.bar = self.bar.class(classes);
        self
    }
}

impl Component for ProgressIndicator {
    fn is_visible(&self) -> bool {
        self.bar.node.visible
    }

    /// # Panics
    ///
    /// Panics when the value is outside the range, as the PHP view throws.
    fn write_markup(&self, html: &mut String) {
        if let Err(message) = self.bar.validate() {
            panic!("{message}");
        }
        let reading = self.bar.reading();
        let color = format!("cg-progress-indicator--{}", self.color);
        let size = format!("cg-progress-indicator--{}", self.size);
        let mut classes = vec!["cg-progress-indicator", color.as_str(), size.as_str()];
        if reading.is_none() {
            classes.push("is-indeterminate");
        }
        let mut attributes = self.bar.node.attributes.clone();
        for name in [
            "data-component",
            "role",
            "aria-label",
            "aria-valuemin",
            "aria-valuemax",
            "aria-valuenow",
            "aria-valuetext",
        ] {
            attributes.remove(name);
        }
        let label = escape(&self.bar.label);
        html.push_str("<div");
        html.push_str(&attributes.render(&classes));
        let _ = write!(
            html,
            " data-component=\"progress-indicator\" role=\"progressbar\" aria-label=\"{label}\" aria-valuemin=\"{}\" aria-valuemax=\"{}\"",
            number(self.bar.min),
            number(self.bar.max)
        );
        if let Some(reading) = &reading {
            let _ = write!(
                html,
                " aria-valuenow=\"{}\" aria-valuetext=\"{}\"",
                reading.value,
                escape(&reading.display)
            );
        }
        html.push_str(&self.bar.node.interaction_html());
        html.push_str(
            "><svg class=\"cg-progress-indicator__svg\" viewBox=\"0 0 36 36\" aria-hidden=\"true\">\
             <circle class=\"cg-progress-indicator__track\" cx=\"18\" cy=\"18\" r=\"15.9155\" fill=\"none\" stroke-width=\"3\"></circle>\
             <circle class=\"cg-progress-indicator__value\" cx=\"18\" cy=\"18\" r=\"15.9155\" fill=\"none\" stroke-width=\"3\" stroke-dasharray=\"100\"",
        );
        if let Some(reading) = &reading {
            let _ = write!(html, " stroke-dashoffset=\"{}\"", php_float(100.0 - reading.percent));
        }
        html.push_str("></circle></svg>");
        match reading.filter(|_| self.bar.show_value) {
            Some(reading) => {
                let _ = write!(
                    html,
                    "<span class=\"cg-progress-indicator__text\">{}</span>",
                    escape(&reading.display)
                );
            }
            None => {
                let _ = write!(html, "<span class=\"cg-visually-hidden\">{label}</span>");
            }
        }
        html.push_str("</div>");
    }
}

/// PHP's `progressNumber`: `sprintf('%.10F')` with trailing zeros and dot trimmed.
fn number(value: f64) -> String {
    let fixed = format!("{value:.10}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// How Blade's `{{ $percent }}` prints a float: PHP's `precision = 14` significant digits, with
/// trailing zeros dropped.
fn php_float(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    #[allow(clippy::cast_possible_truncation)]
    let integer_digits = value.abs().log10().floor() as i32 + 1;
    let decimals = usize::try_from(14 - integer_digits).unwrap_or(0);
    let fixed = format!("{value:.decimals$}");
    if fixed.contains('.') {
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        fixed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_like_php() {
        assert_eq!(number(100.0), "100");
        assert_eq!(number(12.5), "12.5");
        assert_eq!(number(1.0 / 3.0), "0.3333333333");
        assert_eq!(php_float(100.0), "100");
        assert_eq!(php_float(12.5), "12.5");
        assert_eq!(php_float(0.1 + 0.2), "0.3");
        assert_eq!(php_float(200.0 / 3.0), "66.666666666667");
    }

    #[test]
    fn units_replace_the_percentage() {
        let html = ProgressBar::new("Files")
            .range(0.0, 5.0)
            .value(3.0)
            .unit(" / 5", "")
            .show_value(true)
            .render();

        assert!(
            html.as_str()
                .contains(r#"<span class="cg-progress__value">3 / 5</span>"#)
        );
        assert!(html.as_str().contains(r#"style="width: 60%""#));
    }

    #[test]
    fn without_a_value_the_bar_is_indeterminate() {
        let html = ProgressBar::default().render();

        assert!(html.as_str().contains("is-indeterminate"));
        assert!(!html.as_str().contains("aria-valuenow"));
    }

    #[test]
    #[should_panic(expected = "介於 min 與 max")]
    fn rejects_values_outside_the_range() {
        let _ = ProgressBar::new("x").value(120.0).render();
    }
}
