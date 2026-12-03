//! Column summaries (PHP `Table\Summaries`), rendered in `tfoot` and group subtotal rows.
//!
//! Scope `all` covers every record that passes the search and filters; `page` only this page.

use std::sync::Arc;

use serde_json::Value;

use super::formula::{Expression, FormulaError, Val, numeric_text};
use crate::html::Content;
use crate::php;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummaryScope {
    All,
    Page,
}

#[derive(Clone, Debug)]
enum Kind {
    Sum,
    Average,
    Min,
    Max,
    Count,
    Formula(Box<Expression>),
}

type Formatter = Arc<dyn Fn(&Val) -> Option<Content> + Send + Sync>;

/// One summary of a column.
///
/// ```
/// use cg_component::table::Summarizer;
///
/// let total = Summarizer::sum();
/// let page_total = Summarizer::sum().label("本頁").page();
/// let with_tax = Summarizer::formula("=ROUND(SUM(subtotal) * 1.05, 0)", "含稅");
/// ```
#[derive(Clone)]
pub struct Summarizer {
    kind: Kind,
    label: Option<String>,
    scope: SummaryScope,
    formatter: Option<Formatter>,
    use_column_format: bool,
}

impl std::fmt::Debug for Summarizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Summarizer")
            .field("kind", &self.kind)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Summarizer {
    const fn of(kind: Kind, scope: SummaryScope) -> Self {
        Self {
            kind,
            label: None,
            scope,
            formatter: None,
            use_column_format: true,
        }
    }

    #[must_use]
    pub const fn sum() -> Self {
        Self::of(Kind::Sum, SummaryScope::All)
    }

    #[must_use]
    pub const fn average() -> Self {
        Self::of(Kind::Average, SummaryScope::All)
    }

    #[must_use]
    pub const fn min() -> Self {
        Self::of(Kind::Min, SummaryScope::All)
    }

    #[must_use]
    pub const fn max() -> Self {
        Self::of(Kind::Max, SummaryScope::All)
    }

    /// Counts the non-empty values.
    #[must_use]
    pub const fn count() -> Self {
        Self::of(Kind::Count, SummaryScope::All)
    }

    /// A formula whose references resolve to the whole column in scope (default scope `page`).
    ///
    /// # Panics
    ///
    /// Panics when the formula doesn't parse.
    #[must_use]
    pub fn formula(formula: &str, label: &str) -> Self {
        let expression = Expression::parse(formula).unwrap_or_else(|error| panic!("{error}"));
        Self::of(Kind::Formula(Box::new(expression)), SummaryScope::Page).label(label)
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub const fn page(mut self) -> Self {
        self.scope = SummaryScope::Page;
        self
    }

    #[must_use]
    pub const fn all(mut self) -> Self {
        self.scope = SummaryScope::All;
        self
    }

    #[must_use]
    pub fn format_using(mut self, formatter: impl Fn(&Val) -> Option<Content> + Send + Sync + 'static) -> Self {
        self.formatter = Some(Arc::new(formatter));
        self
    }

    /// Whether the value is formatted like the column's cells (numeric, money, prefix …).
    #[must_use]
    pub const fn use_column_format(mut self, enabled: bool) -> Self {
        self.use_column_format = enabled;
        self
    }

    #[must_use]
    pub const fn scope(&self) -> SummaryScope {
        self.scope
    }

    #[must_use]
    pub fn get_label(&self) -> &str {
        self.label.as_deref().unwrap_or(match self.kind {
            Kind::Sum => "合計",
            Kind::Average => "平均",
            Kind::Min => "最小",
            Kind::Max => "最大",
            Kind::Count => "筆數",
            Kind::Formula(_) => "計算",
        })
    }

    /// `values` are the column's values in scope; `column` resolves another column's values for
    /// formulas.
    pub(crate) fn compute(
        &self,
        values: &[Value],
        column: &mut dyn FnMut(&str) -> Result<Val, FormulaError>,
    ) -> Result<Val, FormulaError> {
        if let Kind::Formula(expression) = &self.kind {
            return expression.evaluate(column);
        }
        if let Kind::Count = self.kind {
            let count = values.iter().filter(|v| !v.is_null() && v.as_str() != Some("")).count();
            return Ok(Val::Int(i64::try_from(count).unwrap_or(i64::MAX)));
        }

        let numbers: Vec<Val> = values
            .iter()
            .filter_map(|value| match value {
                Value::Number(_) => Some(Val::from_json(value)),
                Value::String(text) => numeric_text(text),
                Value::Bool(b) => Some(Val::Int(i64::from(*b))),
                _ => None,
            })
            .collect();

        Ok(match self.kind {
            Kind::Sum => sum(&numbers),
            Kind::Average if numbers.is_empty() => Val::Null,
            Kind::Average => divide(&sum(&numbers), numbers.len()),
            Kind::Min | Kind::Max if numbers.is_empty() => Val::Null,
            Kind::Min | Kind::Max => {
                let want_max = matches!(self.kind, Kind::Max);
                numbers
                    .into_iter()
                    .reduce(|a, b| {
                        let replace = if want_max {
                            as_f64(&b) > as_f64(&a)
                        } else {
                            as_f64(&b) < as_f64(&a)
                        };
                        if replace { b } else { a }
                    })
                    .unwrap_or(Val::Null)
            }
            Kind::Count | Kind::Formula(_) => Val::Null,
        })
    }

    /// The summary's HTML, or `None` for `—`.
    pub(crate) fn format(&self, value: &Val, column: &super::Column) -> Option<String> {
        if let Some(formatter) = &self.formatter {
            return formatter(value).map(|content| content.to_markup().into_owned());
        }
        if let Kind::Count = self.kind {
            return Some(php::number_format(as_f64(value).trunc(), 0, ".", ","));
        }
        if matches!(value, Val::Null) {
            return None;
        }
        let value = match value {
            Val::Float(f) if f.floor() != *f => Val::Float(php::round(*f, 4)),
            other => other.clone(),
        };
        let json = value.to_json();
        if self.use_column_format {
            column.format_summary_value(&json)
        } else {
            Some(crate::html::escape(&super::column::stringify(&json)).into_owned())
        }
    }
}

fn as_f64(value: &Val) -> f64 {
    match value {
        Val::Int(i) => *i as f64,
        Val::Float(f) => *f,
        Val::Bool(b) => f64::from(u8::from(*b)),
        _ => 0.0,
    }
}

fn sum(numbers: &[Val]) -> Val {
    numbers.iter().fold(Val::Int(0), |total, n| match (total, n) {
        (Val::Int(t), Val::Int(i)) => t.checked_add(*i).map_or(Val::Float(t as f64 + *i as f64), Val::Int),
        (total, n) => Val::Float(as_f64(&total) + as_f64(n)),
    })
}

/// PHP `/`: an int when it divides exactly.
fn divide(total: &Val, count: usize) -> Val {
    let count_i = i64::try_from(count).unwrap_or(i64::MAX);
    match total {
        Val::Int(t) if t % count_i == 0 => Val::Int(t / count_i),
        other => Val::Float(as_f64(other) / count as f64),
    }
}
