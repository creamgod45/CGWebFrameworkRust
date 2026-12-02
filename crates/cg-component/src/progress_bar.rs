use std::fmt::Write;

use crate::Component;
use crate::attributes::{AttributeValue, Attributes};
use crate::html::escape;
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
    attributes: Attributes,
}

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
            attributes: Attributes::default(),
        }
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

    #[must_use]
    pub fn attributes(mut self, attributes: Attributes) -> Self {
        self.attributes.merge(attributes);
        self
    }

    #[must_use]
    pub fn attribute(mut self, name: &str, value: impl Into<AttributeValue>) -> Self {
        self.attributes.set(name, value);
        self
    }

    #[must_use]
    pub fn class(mut self, classes: &str) -> Self {
        self.attributes.add_classes(classes.split_whitespace());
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
    /// # Panics
    ///
    /// Panics when [`validate`](ProgressBar::validate) fails, as the PHP view throws.
    fn write_html(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }

        let reading = self.reading();
        let label = escape(&self.label);

        html.push_str("<div");
        html.push_str(&self.attributes.render(&["cg-progress-bar-shell"]));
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
