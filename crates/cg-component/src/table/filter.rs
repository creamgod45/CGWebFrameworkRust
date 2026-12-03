//! Table filters (PHP `Table\Filters`): a checkbox, a dropdown, a yes/no/all choice, and date or
//! date-time ranges.
//!
//! A filter's value goes: raw query value → validate (errors are shown and the filter isn't
//! applied) → parse (whitelisted and normalized, `None` = inactive) → applied to the records →
//! shown as an indicator.

use std::fmt::Write;
use std::sync::Arc;

use laravel::time::ZonedDateTime;
use serde_json::Value;

use super::column::{data_get, stringify, truthy};
use super::dates::{DateSegment, Grain, RelativePeriod, display, floor, half_width, parse_bound, step};
use crate::html::escape;
use crate::php;
use crate::query::QueryValue;

/// A filter's active value.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterValue {
    Bool(bool),
    One(String),
    Many(Vec<String>),
    Dates(Vec<DateSegment>),
}

type RecordFn = Arc<dyn Fn(&Value, &FilterValue) -> bool + Send + Sync>;
type IndicatorFn = Arc<dyn Fn(&FilterValue) -> Vec<String> + Send + Sync>;

#[derive(Clone)]
enum Indicator {
    Default,
    Text(String),
    Using(IndicatorFn),
}

#[derive(Clone, Debug)]
struct DateOptions {
    grain: Grain,
    between: bool,
    validate_order: bool,
    max_segments: usize,
    range: Option<QueryValue>,
    presets: Vec<(String, String)>,
    from_label: String,
    to_label: String,
    custom_label: String,
}

#[derive(Clone, Debug)]
enum Kind {
    Check,
    Select {
        options: Vec<(String, String)>,
        multiple: bool,
        placeholder: String,
    },
    Ternary {
        true_label: String,
        false_label: String,
        placeholder: String,
        nullable: bool,
    },
    Date(Box<DateOptions>),
}

/// ```
/// use cg_component::table::Filter;
///
/// let status = Filter::select("status", "狀態").options([("paid", "已付款"), ("pending", "待付款")]).multiple(true);
/// let paid = Filter::ternary("paid", "已確認");
/// let created = Filter::date("created_at", "建立日期").range("-30d").presets([("-7d", "最近 7 天")]);
/// ```
#[derive(Clone)]
pub struct Filter {
    name: String,
    label: String,
    field: Option<String>,
    default: Option<QueryValue>,
    record_callback: Option<RecordFn>,
    indicator: Indicator,
    pub(crate) visible: bool,
    kind: Kind,
}

impl std::fmt::Debug for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Filter")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Filter {
    fn make(name: &str, label: &str, kind: Kind) -> Self {
        let mut chars = name.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        assert!(valid, "Filter name 不合法 [{name}]，只接受英數與底線。");
        Self {
            name: name.to_owned(),
            label: label.to_owned(),
            field: None,
            default: None,
            record_callback: None,
            indicator: Indicator::Default,
            visible: true,
            kind,
        }
    }

    /// Active when ticked: records whose field is truthy (PHP `Filter`).
    #[must_use]
    pub fn checkbox(name: &str, label: &str) -> Self {
        Self::make(name, label, Kind::Check)
    }

    /// Only option keys are accepted, so a tampered query string can't compare anything else
    /// (PHP `SelectFilter`).
    #[must_use]
    pub fn select(name: &str, label: &str) -> Self {
        Self::make(
            name,
            label,
            Kind::Select {
                options: Vec::new(),
                multiple: false,
                placeholder: "全部".to_owned(),
            },
        )
    }

    /// All / yes / no (PHP `TernaryFilter`).
    #[must_use]
    pub fn ternary(name: &str, label: &str) -> Self {
        Self::make(
            name,
            label,
            Kind::Ternary {
                true_label: "是".to_owned(),
                false_label: "否".to_owned(),
                placeholder: "全部".to_owned(),
                nullable: false,
            },
        )
    }

    /// A day range (PHP `DateFilter`).
    #[must_use]
    pub fn date(name: &str, label: &str) -> Self {
        Self::date_kind(name, label, Grain::Day, "自訂日期")
    }

    /// A minute range with `datetime-local` inputs (PHP `DateTimeFilter`); see
    /// [`with_seconds`](Self::with_seconds).
    #[must_use]
    pub fn date_time(name: &str, label: &str) -> Self {
        Self::date_kind(name, label, Grain::Minute, "自訂時間")
    }

    fn date_kind(name: &str, label: &str, grain: Grain, custom: &str) -> Self {
        Self::make(
            name,
            label,
            Kind::Date(Box::new(DateOptions {
                grain,
                between: true,
                validate_order: true,
                max_segments: 1,
                range: None,
                presets: Vec::new(),
                from_label: "起".to_owned(),
                to_label: "迄".to_owned(),
                custom_label: custom.to_owned(),
            })),
        )
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }

    /// The compared field (default: the name), dotted paths allowed.
    ///
    /// # Panics
    ///
    /// Panics on an invalid field name.
    #[must_use]
    pub fn field(mut self, field: &str) -> Self {
        let mut chars = field.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        assert!(valid, "Filter field 不合法 [{field}]。");
        self.field = Some(field.to_owned());
        self
    }

    /// The raw value used before any filter was submitted.
    ///
    /// # Panics
    ///
    /// Panics on a date filter default that doesn't parse.
    #[must_use]
    pub fn default(mut self, value: impl Into<QueryValue>) -> Self {
        let value = value.into();
        if let Kind::Date(options) = &self.kind {
            let errors = evaluate(options, &value, false, false, usize::MAX).1;
            assert!(
                errors.is_empty(),
                "DateFilter default() 的值不合法 [{}]：{}",
                self.name,
                errors.join(" ")
            );
        }
        self.default = Some(value);
        self
    }

    /// Matches records yourself (PHP `filterRecordsUsing`).
    #[must_use]
    pub fn filter_records_using(
        mut self,
        callback: impl Fn(&Value, &FilterValue) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.record_callback = Some(Arc::new(callback));
        self
    }

    #[must_use]
    pub fn indicator(mut self, text: &str) -> Self {
        self.indicator = Indicator::Text(text.to_owned());
        self
    }

    #[must_use]
    pub fn indicator_using(mut self, indicator: impl Fn(&FilterValue) -> Vec<String> + Send + Sync + 'static) -> Self {
        self.indicator = Indicator::Using(Arc::new(indicator));
        self
    }

    #[must_use]
    pub const fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    // ---- select ----

    /// Select: `(value, label)` options.
    ///
    /// # Panics
    ///
    /// Panics on another kind of filter.
    #[must_use]
    pub fn options<V: ToString, L: ToString>(mut self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        match &mut self.kind {
            Kind::Select { options: current, .. } => {
                *current = options
                    .into_iter()
                    .map(|(v, l)| (v.to_string(), l.to_string()))
                    .collect();
            }
            _ => panic!("Filter [{}] 不是 SelectFilter。", self.name),
        }
        self
    }

    /// Select: several values at once.
    ///
    /// # Panics
    ///
    /// Panics on another kind of filter.
    #[must_use]
    pub fn multiple(mut self, enabled: bool) -> Self {
        match &mut self.kind {
            Kind::Select { multiple, .. } => *multiple = enabled,
            _ => panic!("Filter [{}] 不是 SelectFilter。", self.name),
        }
        self
    }

    /// Select and ternary: the "all" option's label.
    ///
    /// # Panics
    ///
    /// Panics on another kind of filter.
    #[must_use]
    pub fn placeholder(mut self, text: &str) -> Self {
        match &mut self.kind {
            Kind::Select { placeholder, .. } | Kind::Ternary { placeholder, .. } => *placeholder = text.to_owned(),
            _ => panic!("Filter [{}] 沒有 placeholder。", self.name),
        }
        self
    }

    // ---- ternary ----

    /// Ternary: the yes and no labels.
    ///
    /// # Panics
    ///
    /// Panics on another kind of filter.
    #[must_use]
    pub fn ternary_labels(mut self, yes: &str, no: &str) -> Self {
        match &mut self.kind {
            Kind::Ternary {
                true_label,
                false_label,
                ..
            } => {
                *true_label = yes.to_owned();
                *false_label = no.to_owned();
            }
            _ => panic!("Filter [{}] 不是 TernaryFilter。", self.name),
        }
        self
    }

    /// Ternary: "is the field null" instead of a boolean (`shipped_at`, `deleted_at`).
    ///
    /// # Panics
    ///
    /// Panics on another kind of filter.
    #[must_use]
    pub fn nullable(mut self, enabled: bool) -> Self {
        match &mut self.kind {
            Kind::Ternary { nullable, .. } => *nullable = enabled,
            _ => panic!("Filter [{}] 不是 TernaryFilter。", self.name),
        }
        self
    }

    // ---- dates ----

    fn date_options(&mut self) -> &mut DateOptions {
        match &mut self.kind {
            Kind::Date(options) => options,
            _ => panic!("Filter [{}] 不是 DateFilter。", self.name),
        }
    }

    /// Date: `false` picks a single day instead of a from–to range.
    #[must_use]
    pub fn between(mut self, enabled: bool) -> Self {
        self.date_options().between = enabled;
        self
    }

    /// Date: reject a start after the end (`false` swaps them instead).
    #[must_use]
    pub fn validate_order(mut self, enabled: bool) -> Self {
        self.date_options().validate_order = enabled;
        self
    }

    /// Date: up to `max` segments at once (a record in any of them matches).
    ///
    /// # Panics
    ///
    /// Panics outside 1–20.
    #[must_use]
    pub fn date_segments(mut self, max: usize) -> Self {
        assert!(
            (1..=20).contains(&max),
            "DateFilter multiple() 的段數上限必須介於 1 到 20。"
        );
        self.date_options().max_segments = max;
        self
    }

    /// Date: the selectable window — a period (`-30d`), a range (`2026-11-12~2026-12-12`), or a
    /// list of them.
    ///
    /// # Panics
    ///
    /// Panics when the range doesn't parse.
    #[must_use]
    pub fn range(mut self, range: impl Into<QueryValue>) -> Self {
        let range = range.into();
        let errors = evaluate(self.date_options(), &range, false, false, usize::MAX).1;
        assert!(
            errors.is_empty(),
            "DateFilter range() 的值不合法 [{}]：{}",
            self.name,
            errors.join(" ")
        );
        self.date_options().range = Some(range);
        self
    }

    /// Date: quick period choices, `(period, label)`.
    ///
    /// # Panics
    ///
    /// Panics on a key that isn't a period.
    #[must_use]
    pub fn presets<P: ToString, L: ToString>(mut self, presets: impl IntoIterator<Item = (P, L)>) -> Self {
        let presets: Vec<(String, String)> = presets
            .into_iter()
            .map(|(p, l)| (p.to_string(), l.to_string()))
            .collect();
        for (period, _) in &presets {
            assert!(
                RelativePeriod::is_period(period),
                "DateFilter preset 不是有效的時間週期 [{period}]。"
            );
        }
        self.date_options().presets = presets;
        self
    }

    /// Date: the from and to labels.
    #[must_use]
    pub fn bound_labels(mut self, from: &str, to: &str) -> Self {
        let options = self.date_options();
        options.from_label = from.to_owned();
        options.to_label = to.to_owned();
        self
    }

    /// Date-time: second precision.
    #[must_use]
    pub fn with_seconds(mut self, enabled: bool) -> Self {
        let options = self.date_options();
        if options.grain != Grain::Day {
            options.grain = if enabled { Grain::Second } else { Grain::Minute };
        }
        self
    }

    // ---- lifecycle ----

    pub(crate) const fn get_default(&self) -> Option<&QueryValue> {
        self.default.as_ref()
    }

    pub(crate) fn get_field(&self) -> &str {
        self.field.as_deref().unwrap_or(&self.name)
    }

    pub(crate) fn validate(&self, raw: Option<&QueryValue>) -> Vec<String> {
        match (&self.kind, raw) {
            (Kind::Date(options), Some(raw)) => evaluate(options, raw, true, true, options.max_segments).1,
            _ => Vec::new(),
        }
    }

    /// The active value, `None` when inactive.
    pub(crate) fn parse(&self, raw: Option<&QueryValue>) -> Option<FilterValue> {
        let raw = raw?;
        match &self.kind {
            Kind::Check => matches!(raw.as_text(), Some("1" | "true" | "on")).then_some(FilterValue::Bool(true)),
            Kind::Ternary { .. } => match raw.as_text()? {
                "1" | "true" => Some(FilterValue::Bool(true)),
                "0" | "false" => Some(FilterValue::Bool(false)),
                _ => None,
            },
            Kind::Select { options, multiple, .. } => {
                let candidates: Vec<&str> = match raw {
                    QueryValue::Text(text) => vec![text.as_str()],
                    QueryValue::Map(entries) => entries.iter().filter_map(|(_, v)| v.as_text()).collect(),
                };
                let mut values: Vec<String> = Vec::new();
                for candidate in candidates {
                    if options.iter().any(|(value, _)| value == candidate) && !values.iter().any(|v| v == candidate) {
                        values.push(candidate.to_owned());
                    }
                }
                match (values.is_empty(), multiple) {
                    (true, _) => None,
                    (false, true) => Some(FilterValue::Many(values)),
                    (false, false) => Some(FilterValue::One(values.swap_remove(0))),
                }
            }
            Kind::Date(options) => {
                let (segments, errors) = evaluate(options, raw, true, true, options.max_segments);
                (errors.is_empty() && !segments.is_empty()).then_some(FilterValue::Dates(segments))
            }
        }
    }

    /// Whether a record passes.
    pub(crate) fn matches(&self, record: &Value, value: &FilterValue) -> bool {
        if let Some(callback) = &self.record_callback {
            return callback(record, value);
        }
        let state = data_get(record, self.get_field());
        match (&self.kind, value) {
            (Kind::Check, _) => truthy(&state),
            (Kind::Ternary { nullable, .. }, FilterValue::Bool(expected)) => {
                let actual = if *nullable { !state.is_null() } else { truthy(&state) };
                actual == *expected
            }
            (Kind::Select { .. }, FilterValue::One(_) | FilterValue::Many(_)) => {
                let state = match &state {
                    Value::Null | Value::Array(_) | Value::Object(_) => return false,
                    Value::Bool(b) => if *b { "1" } else { "0" }.to_owned(),
                    other => stringify(other),
                };
                match value {
                    FilterValue::One(one) => *one == state,
                    FilterValue::Many(many) => many.contains(&state),
                    _ => false,
                }
            }
            (Kind::Date(options), FilterValue::Dates(segments)) => {
                let moment = match &state {
                    Value::String(text) if !text.is_empty() => php::parse_moment(text),
                    Value::Number(_) => php::parse_moment(&stringify(&state)),
                    _ => None,
                };
                moment.is_some_and(|moment| {
                    let moment = floor(&moment, options.grain);
                    segments.iter().any(|segment| segment.contains(&moment))
                })
            }
            _ => false,
        }
    }

    pub(crate) fn indicators(&self, value: &FilterValue) -> Vec<String> {
        let indicators = match &self.indicator {
            Indicator::Text(text) => vec![text.clone()],
            Indicator::Using(resolver) => resolver(value),
            Indicator::Default => vec![self.default_indicator(value)],
        };
        indicators.into_iter().filter(|text| !text.is_empty()).collect()
    }

    fn default_indicator(&self, value: &FilterValue) -> String {
        match (&self.kind, value) {
            (Kind::Select { options, .. }, FilterValue::One(_) | FilterValue::Many(_)) => {
                let values = match value {
                    FilterValue::One(one) => vec![one.clone()],
                    FilterValue::Many(many) => many.clone(),
                    _ => Vec::new(),
                };
                let labels: Vec<String> = values
                    .iter()
                    .map(|v| {
                        options
                            .iter()
                            .find(|(o, _)| o == v)
                            .map_or_else(|| v.clone(), |(_, l)| l.clone())
                    })
                    .collect();
                format!("{}：{}", self.label, labels.join("、"))
            }
            (
                Kind::Ternary {
                    true_label,
                    false_label,
                    ..
                },
                FilterValue::Bool(b),
            ) => {
                format!("{}：{}", self.label, if *b { true_label } else { false_label })
            }
            (Kind::Date(_), FilterValue::Dates(segments)) => format!(
                "{}：{}",
                self.label,
                segments.iter().map(|s| s.label.as_str()).collect::<Vec<_>>().join("、")
            ),
            _ => self.label.clone(),
        }
    }

    // ---- control ----

    /// The filter's control inside the table toolbar (PHP `renderControl`).
    pub(crate) fn control(
        &self,
        input_name: &str,
        input_id: &str,
        value: Option<&FilterValue>,
        raw: Option<&QueryValue>,
        errors: &[String],
    ) -> String {
        if !self.visible {
            return String::new();
        }
        let mut html = String::new();
        let name = escape(&self.name);
        let label = escape(&self.label);
        match &self.kind {
            Kind::Check => {
                let _ = write!(
                    html,
                    "<div class=\"cg-field cg-choice-field cg-table-filter\" data-component=\"table-filter\" data-filter=\"{name}\"><div class=\"cg-choice-field__row\"><input type=\"checkbox\" class=\"cg-choice-field__control cg-checkbox\" id=\"{}\" name=\"{}\" value=\"1\"{}><label class=\"cg-field__label\" for=\"{}\">{label}</label></div></div>",
                    escape(input_id),
                    escape(input_name),
                    if value == Some(&FilterValue::Bool(true)) {
                        " checked"
                    } else {
                        ""
                    },
                    escape(input_id)
                );
            }
            Kind::Select {
                options,
                multiple,
                placeholder,
            } => {
                let selected: Vec<&str> = match value {
                    Some(FilterValue::One(one)) => vec![one.as_str()],
                    Some(FilterValue::Many(many)) => many.iter().map(String::as_str).collect(),
                    _ => Vec::new(),
                };
                let _ = write!(
                    html,
                    "<div class=\"cg-field cg-table-filter\" data-component=\"table-filter\" data-filter=\"{name}\"><label class=\"cg-field__label\" for=\"{id}\">{label}</label><select class=\"cg-field__control cg-select\" id=\"{id}\" name=\"{}{}\"{}>",
                    escape(input_name),
                    if *multiple { "[]" } else { "" },
                    if *multiple { " multiple" } else { "" },
                    id = escape(input_id)
                );
                if !multiple {
                    let _ = write!(
                        html,
                        "<option value=\"\"{}>{}</option>",
                        if selected.is_empty() { " selected" } else { "" },
                        escape(placeholder)
                    );
                }
                for (option, option_label) in options {
                    let _ = write!(
                        html,
                        "<option value=\"{}\"{}>{}</option>",
                        escape(option),
                        if selected.contains(&option.as_str()) {
                            " selected"
                        } else {
                            ""
                        },
                        escape(option_label)
                    );
                }
                html.push_str("</select></div>");
            }
            Kind::Ternary {
                true_label,
                false_label,
                placeholder,
                ..
            } => {
                let current = match value {
                    Some(FilterValue::Bool(true)) => "1",
                    Some(FilterValue::Bool(false)) => "0",
                    _ => "",
                };
                let _ = write!(
                    html,
                    "<div class=\"cg-field cg-table-filter\" data-component=\"table-filter\" data-filter=\"{name}\"><label class=\"cg-field__label\" for=\"{id}\">{label}</label><select class=\"cg-field__control cg-select\" id=\"{id}\" name=\"{}\">",
                    escape(input_name),
                    id = escape(input_id)
                );
                for (option, option_label) in [("", placeholder), ("1", true_label), ("0", false_label)] {
                    let _ = write!(
                        html,
                        "<option value=\"{option}\"{}>{}</option>",
                        if option == current { " selected" } else { "" },
                        escape(option_label)
                    );
                }
                html.push_str("</select></div>");
            }
            Kind::Date(options) => date_control(
                &mut html,
                options,
                &self.name,
                &self.label,
                input_name,
                input_id,
                raw,
                errors,
            ),
        }
        html
    }
}

// ---------------------------------------------------------------- date filter internals

/// One row of input: a period, or from/to bounds (raw strings).
#[derive(Clone, Debug)]
struct Row {
    period: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

/// Flattens the accepted input shapes into rows; `None` when the shape itself is invalid.
fn rows_from(raw: &QueryValue) -> Option<Vec<Row>> {
    match raw {
        QueryValue::Text(text) if text.is_empty() => Some(Vec::new()),
        QueryValue::Map(entries) if entries.is_empty() => Some(Vec::new()),
        QueryValue::Map(_) if raw.is_list() => {
            let mut rows = Vec::new();
            for (_, item) in raw.entries() {
                if item.is_map() && item.is_list() && !item.entries().is_empty() {
                    return None;
                }
                match single_row(item) {
                    Err(()) => return None,
                    Ok(Some(row)) => rows.push(row),
                    Ok(None) => {}
                }
            }
            Some(rows)
        }
        _ => match single_row(raw) {
            Err(()) => None,
            Ok(row) => Some(row.into_iter().collect()),
        },
    }
}

fn single_row(item: &QueryValue) -> Result<Option<Row>, ()> {
    match item {
        QueryValue::Text(text) => {
            let text = half_width(text).trim().to_owned();
            if text.is_empty() {
                return Ok(None);
            }
            if RelativePeriod::is_period(&text) {
                return Ok(Some(Row {
                    period: Some(text),
                    from: None,
                    to: None,
                }));
            }
            if let Some((from, to)) = text.split_once('~') {
                let (from, to) = (from.trim(), to.trim());
                return Ok(Some(Row {
                    period: None,
                    from: (!from.is_empty()).then(|| from.to_owned()),
                    to: (!to.is_empty()).then(|| to.to_owned()),
                }));
            }
            Ok(Some(Row {
                period: None,
                from: Some(text.clone()),
                to: Some(text),
            }))
        }
        QueryValue::Map(entries) => {
            if entries
                .iter()
                .any(|(key, _)| !matches!(key.as_str(), "period" | "from" | "to"))
            {
                return Err(());
            }
            let text = |key: &str| -> Result<Option<String>, ()> {
                match item.get(key) {
                    None => Ok(None),
                    Some(QueryValue::Text(text)) => Ok((!text.is_empty()).then(|| text.clone())),
                    Some(QueryValue::Map(_)) => Err(()),
                }
            };
            let (period, from, to) = (text("period")?, text("from")?, text("to")?);
            let period = period
                .map(|p| half_width(&p).trim().to_owned())
                .filter(|p| !p.is_empty());
            if period.is_some() {
                return Ok(Some(Row {
                    period,
                    from: None,
                    to: None,
                }));
            }
            Ok((from.is_some() || to.is_some()).then_some(Row { period: None, from, to }))
        }
    }
}

fn noun(options: &DateOptions) -> &'static str {
    if options.grain == Grain::Day {
        "日期"
    } else {
        "時間"
    }
}

fn clip(text: &str) -> String {
    if text.chars().count() > 40 {
        text.chars().take(40).collect::<String>() + "…"
    } else {
        text.to_owned()
    }
}

/// A single moment, aligned to the filter's grain (or finer when the input is finer).
fn bound(options: &DateOptions, value: &str) -> Result<(ZonedDateTime, Grain), String> {
    let text = half_width(value).trim().to_owned();
    let invalid = format!("「{}」不是有效的{}。", clip(&text), noun(options));
    if text.len() > 100 {
        return Err(invalid);
    }
    let (moment, precision) = parse_bound(&text).ok_or(invalid)?;
    // 取輸入精度與篩選器精度中較粗的一個：只寫日期的 2026-11-12 在日期時間篩選器代表整天。
    let effective = precision.max(options.grain);
    Ok((floor(&moment, effective), effective))
}

fn segment_from_row(
    options: &DateOptions,
    row: &Row,
    now: &ZonedDateTime,
    enforce_order: bool,
) -> Result<Option<DateSegment>, String> {
    let grain = options.grain;
    if let Some(period_text) = &row.period {
        let Some(period) = RelativePeriod::parse(period_text) else {
            return Err(format!("無法辨識的時間週期「{}」。", clip(period_text)));
        };
        let (start, end) = period.bounds(now);
        let label = options
            .presets
            .iter()
            .find(|(p, _)| p == period_text || *p == period.source)
            .map_or_else(|| period.describe(), |(_, l)| l.clone());
        return Ok(Some(DateSegment {
            from: Some(floor(&start, grain)),
            until: Some(step(&floor(&end, grain), grain, true)),
            label,
        }));
    }

    let mut from = row.from.as_deref().map(|v| bound(options, v)).transpose()?;
    let mut to = row.to.as_deref().map(|v| bound(options, v)).transpose()?;
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    if let (Some(f), Some(t)) = (&from, &to)
        && f.0 > t.0
    {
        if enforce_order && options.validate_order {
            return Err(format!("起始{0}不能晚於結束{0}。", noun(options)));
        }
        std::mem::swap(&mut from, &mut to);
    }

    let from_text = from.as_ref().map(|(m, g)| display(m, *g));
    let to_text = to.as_ref().map(|(m, g)| display(m, *g));
    let label = match (&from_text, &to_text) {
        (Some(f), Some(t)) if f == t => f.clone(),
        (Some(f), Some(t)) => format!("{f} ～ {t}"),
        (Some(f), None) => format!("{f} 起"),
        (None, Some(t)) => format!("至 {t}"),
        (None, None) => String::new(),
    };
    Ok(Some(DateSegment {
        from: from.map(|(m, _)| m),
        until: to.map(|(m, g)| step(&m, g, true)),
        label,
    }))
}

/// Segments and errors for raw input. `limit` applies the range; `order` enforces from <= to.
fn evaluate(
    options: &DateOptions,
    raw: &QueryValue,
    limit: bool,
    order: bool,
    max: usize,
) -> (Vec<DateSegment>, Vec<String>) {
    let Some(rows) = rows_from(raw) else {
        return (Vec::new(), vec!["篩選值的格式不正確。".to_owned()]);
    };
    if rows.len() > max {
        let message = if max == 1 {
            "只能輸入一段時間。".to_owned()
        } else {
            format!("最多只能輸入 {max} 段時間。")
        };
        return (Vec::new(), vec![message]);
    }

    let now = php::now();
    let mut segments = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for row in &rows {
        match segment_from_row(options, row, &now, order) {
            Err(error) => {
                if !errors.contains(&error) {
                    errors.push(error);
                }
            }
            Ok(Some(segment)) => segments.push(segment),
            Ok(None) => {}
        }
    }

    if errors.is_empty() && limit && options.range.is_some() {
        let windows = windows(options);
        for segment in &mut segments {
            match limit_segment(segment, &windows) {
                Some(limited) => *segment = limited,
                None => {
                    errors.push(format!(
                        "只能選擇 {} 之間的{}。",
                        describe_windows(options, &windows),
                        noun(options)
                    ));
                    break;
                }
            }
        }
    }

    if errors.is_empty() {
        (segments, errors)
    } else {
        (Vec::new(), errors)
    }
}

/// The selectable windows now (periods recalculated against the current time).
fn windows(options: &DateOptions) -> Vec<DateSegment> {
    let Some(range) = &options.range else { return Vec::new() };
    let (segments, errors) = evaluate(options, range, false, true, usize::MAX);
    assert!(errors.is_empty(), "DateFilter range() 不合法：{}", errors.join(" "));
    segments
}

/// Pulls open ends into the windows; `None` when the segment fits none of them.
fn limit_segment(segment: &DateSegment, windows: &[DateSegment]) -> Option<DateSegment> {
    for window in windows {
        match (&segment.from, &segment.until) {
            (None, Some(until)) => {
                let inside = window.from.as_ref().is_none_or(|from| until > from)
                    && window.until.as_ref().is_none_or(|w_until| until <= w_until);
                if inside {
                    return Some(segment.with_bounds(window.from.clone(), Some(until.clone())));
                }
            }
            (Some(from), None) => {
                if window.contains(from) {
                    return Some(segment.with_bounds(Some(from.clone()), window.until.clone()));
                }
            }
            _ => {
                if window.covers(segment) {
                    return Some(segment.clone());
                }
            }
        }
    }
    None
}

fn describe_windows(options: &DateOptions, windows: &[DateSegment]) -> String {
    windows
        .iter()
        .map(|window| {
            let from = window.from.as_ref().map(|f| display(f, options.grain));
            let to = window
                .until
                .as_ref()
                .map(|u| display(&step(u, options.grain, false), options.grain));
            match (from, to) {
                (Some(f), Some(t)) => format!("{f} ～ {t}"),
                (Some(f), None) => format!("{f} 之後"),
                (None, Some(t)) => format!("{t} 之前"),
                (None, None) => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("、")
}

fn input_format(options: &DateOptions) -> &'static str {
    match options.grain {
        Grain::Day => "Y-m-d",
        Grain::Minute => "Y-m-d\\TH:i",
        Grain::Second => "Y-m-d\\TH:i:s",
    }
}

fn input_value(options: &DateOptions, value: Option<&str>) -> String {
    let Some(value) = value else { return String::new() };
    match bound(options, value) {
        Ok((moment, _)) => php::date_format(&moment, input_format(options)),
        Err(_) => clip(value),
    }
}

#[allow(clippy::too_many_arguments)]
fn date_control(
    html: &mut String,
    options: &DateOptions,
    name: &str,
    label: &str,
    input_name: &str,
    input_id: &str,
    raw: Option<&QueryValue>,
    errors: &[String],
) {
    let mut rows = raw.and_then(rows_from).unwrap_or_default();
    let multiple = options.max_segments > 1;
    if rows.is_empty() || (multiple && rows.len() < options.max_segments) {
        rows.push(Row {
            period: None,
            from: None,
            to: None,
        });
    }

    let mut period_options = options.presets.clone();
    for row in &rows {
        if let Some(period) = &row.period
            && !period_options.iter().any(|(p, _)| p == period)
        {
            let label = RelativePeriod::parse(period).map_or_else(|| period.clone(), |p| p.describe());
            period_options.push((period.clone(), label));
        }
    }

    let windows = windows(options);
    let (min, max) = if windows.is_empty() {
        (None, None)
    } else {
        let min = windows
            .iter()
            .map(|w| w.from.clone())
            .collect::<Option<Vec<_>>>()
            .and_then(|froms| froms.into_iter().min());
        let max = windows
            .iter()
            .map(|w| w.until.clone())
            .collect::<Option<Vec<_>>>()
            .and_then(|untils| untils.into_iter().max());
        (
            min.map(|m| php::date_format(&m, input_format(options))),
            max.map(|m| php::date_format(&step(&m, options.grain, false), input_format(options))),
        )
    };

    let now = php::now();
    let disabled_periods: Vec<String> = if windows.is_empty() {
        Vec::new()
    } else {
        options
            .presets
            .iter()
            .filter(|(period, _)| {
                let row = Row { period: Some(period.clone()), from: None, to: None };
                !matches!(segment_from_row(options, &row, &now, true), Ok(Some(segment)) if limit_segment(&segment, &windows).is_some())
            })
            .map(|(period, _)| period.clone())
            .collect()
    };

    let has_error = !errors.is_empty();
    let hint_id = format!("{input_id}-hint");
    let error_id = format!("{input_id}-error");
    let range_hint = (!windows.is_empty()).then(|| format!("可選範圍：{}", describe_windows(options, &windows)));
    let described_by = [
        range_hint.as_ref().map(|_| hint_id.clone()),
        has_error.then(|| error_id.clone()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let input_type = if options.grain == Grain::Day {
        "date"
    } else {
        "datetime-local"
    };
    let input_extra = {
        let mut extra = String::new();
        if let Some(min) = &min {
            let _ = write!(extra, " min=\"{}\"", escape(min));
        }
        if let Some(max) = &max {
            let _ = write!(extra, " max=\"{}\"", escape(max));
        }
        if options.grain == Grain::Second {
            extra.push_str(" step=\"1\"");
        }
        if has_error {
            extra.push_str(" aria-invalid=\"true\"");
        }
        if !described_by.is_empty() {
            let _ = write!(extra, " aria-describedby=\"{}\"", escape(&described_by));
        }
        extra
    };

    let _ = write!(
        html,
        "<fieldset class=\"cg-field cg-table-filter cg-table-date-filter{}\" data-component=\"table-filter\" data-filter=\"{}\"><legend class=\"cg-field__label\">{}</legend>",
        if has_error { " has-error" } else { "" },
        escape(name),
        escape(label)
    );

    for (index, row) in rows.iter().enumerate() {
        let from = input_value(options, row.from.as_deref());
        let to = input_value(options, row.to.as_deref());
        let show_to = options.between || (!to.is_empty() && to != from);
        let structured = multiple || show_to || !period_options.is_empty();
        let base = if multiple {
            format!("{input_name}[{index}]")
        } else {
            input_name.to_owned()
        };
        let id_prefix = format!("{input_id}-{index}");
        let period = row.period.clone().unwrap_or_default();

        html.push_str("<div class=\"cg-table-date-filter__row\">");
        if !period_options.is_empty() {
            let _ = write!(
                html,
                "<label class=\"cg-visually-hidden\" for=\"{id}-period\">{label}：時間週期</label><select class=\"cg-field__control cg-select cg-table-date-filter__period\" id=\"{id}-period\" name=\"{}\"><option value=\"\"{}>{}</option>",
                escape(&format!("{base}[period]")),
                if period.is_empty() { " selected" } else { "" },
                escape(&options.custom_label),
                id = escape(&id_prefix),
                label = escape(label)
            );
            for (value, option_label) in &period_options {
                let out_of_range = disabled_periods.contains(value);
                let selected = period == *value;
                let _ = write!(
                    html,
                    "<option value=\"{}\"{}{}>{}{}</option>",
                    escape(value),
                    if selected { " selected" } else { "" },
                    if out_of_range && !selected { " disabled" } else { "" },
                    escape(option_label),
                    if out_of_range { "（超出可選範圍）" } else { "" }
                );
            }
            html.push_str("</select>");
        }

        if show_to {
            let _ = write!(
                html,
                "<label class=\"cg-table-date-filter__bound\" for=\"{}-from\"><span class=\"cg-visually-hidden\">{}：</span>{}</label>",
                escape(&id_prefix),
                escape(label),
                escape(&options.from_label)
            );
        } else {
            let _ = write!(
                html,
                "<label class=\"cg-visually-hidden\" for=\"{}-from\">{}</label>",
                escape(&id_prefix),
                escape(label)
            );
        }
        let from_name = if structured {
            format!("{base}[from]")
        } else {
            input_name.to_owned()
        };
        let _ = write!(
            html,
            "<input type=\"{input_type}\" class=\"cg-field__control cg-date-input\" id=\"{}-from\" name=\"{}\" value=\"{}\"{input_extra}>",
            escape(&id_prefix),
            escape(&from_name),
            escape(&from)
        );

        if show_to {
            let _ = write!(
                html,
                "<label class=\"cg-table-date-filter__bound\" for=\"{id}-to\"><span class=\"cg-visually-hidden\">{}：</span>{}</label><input type=\"{input_type}\" class=\"cg-field__control cg-date-input\" id=\"{id}-to\" name=\"{}\" value=\"{}\"{input_extra}>",
                escape(label),
                escape(&options.to_label),
                escape(&format!("{base}[to]")),
                escape(&to),
                id = escape(&id_prefix)
            );
        }
        html.push_str("</div>");
    }

    if let Some(hint) = &range_hint {
        let _ = write!(
            html,
            "<p id=\"{}\" class=\"cg-field__help\">{}</p>",
            escape(&hint_id),
            escape(hint)
        );
    }
    if has_error {
        let _ = write!(
            html,
            "<p id=\"{}\" class=\"cg-field__error\" role=\"alert\">{}</p>",
            escape(&error_id),
            escape(&errors.join(" "))
        );
    }
    html.push_str("</fieldset>");
}
