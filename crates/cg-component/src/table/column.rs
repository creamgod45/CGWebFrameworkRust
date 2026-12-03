//! Table columns (PHP `Table\Column`, `ColumnGroup`, `Columns\*`) and the per-render
//! [`ColumnSet`] that resolves formula references between them.

use std::cell::RefCell;
use std::fmt::{self, Write};
use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::formula::{Expression, FormulaError, Val};
use super::summary::Summarizer;
use crate::badge::Badge;
use crate::html::{Content, escape, xxh128};
use crate::icon::Icon;
use crate::options::{Breakpoint, CellAlign, CellInputType, Color, IconSize, ImageSize};
use crate::pagination::{linker_bind, valid_method};
use crate::{Component, php, safe_url};

/// A row's key: the record's key attribute, or its position.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowKey {
    Int(i64),
    Str(String),
}

impl fmt::Display for RowKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(i) => write!(f, "{i}"),
            Self::Str(s) => f.write_str(s),
        }
    }
}

impl RowKey {
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Int(i) => Value::from(*i),
            Self::Str(s) => Value::from(s.as_str()),
        }
    }
}

/// Laravel `data_get` on a JSON record: `customer.name`, `items.0.sku`.
#[must_use]
pub fn data_get(record: &Value, path: &str) -> Value {
    if let Some(value) = record.as_object().and_then(|map| map.get(path)) {
        return value.clone();
    }
    let mut current = record;
    for segment in path.split('.') {
        current = match current {
            Value::Object(map) => match map.get(segment) {
                Some(value) => value,
                None => return Value::Null,
            },
            Value::Array(items) => match segment.parse::<usize>().ok().and_then(|i| items.get(i)) {
                Some(value) => value,
                None => return Value::Null,
            },
            _ => return Value::Null,
        };
    }
    current.clone()
}

/// PHP's string cast of a cell value: `null` → ``, booleans → `1`/`0`, floats with 14 digits.
///
/// # Panics
///
/// Panics on arrays and objects, as PHP throws.
#[must_use]
pub fn stringify(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "1" } else { "0" }.to_owned(),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| php::float_string(n.as_f64().unwrap_or(0.0)), |i| i.to_string()),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => {
            panic!("Column 的 cell 值必須是 scalar、Stringable、Htmlable 或 null。")
        }
    }
}

/// PHP `(bool) $value`.
pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty() && s != "0",
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn is_numeric(value: &Value) -> bool {
    match value {
        Value::Number(_) => true,
        Value::String(s) => super::formula::is_numeric_text(s),
        _ => false,
    }
}

fn as_float(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn valid_attribute(attribute: &str) -> bool {
    let mut chars = attribute.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

type StateFn = Arc<dyn Fn(&Value) -> Value + Send + Sync>;
type FormatFn = Arc<dyn Fn(&Value, &Value) -> Option<Content> + Send + Sync>;
type RecordContentFn = Arc<dyn Fn(&Value) -> Option<Content> + Send + Sync>;
type ColorFn = Arc<dyn Fn(&Value, &Value) -> Color + Send + Sync>;
type RecordTextFn = Arc<dyn Fn(&Value) -> Option<String> + Send + Sync>;
type CopyFn = Arc<dyn Fn(&Value, &Value) -> Value + Send + Sync>;
type SpanFn = Arc<dyn Fn(&Value) -> u32 + Send + Sync>;
type BoolFn = Arc<dyn Fn(&Value) -> bool + Send + Sync>;
type SortUrlFn = Arc<dyn Fn(&str, &str) -> String + Send + Sync>;
type UrlFn = Arc<dyn Fn(&str, &Value) -> String + Send + Sync>;
type OptionsFn = Arc<dyn Fn(&Value) -> Vec<(String, String)> + Send + Sync>;

#[derive(Clone)]
enum Format {
    Date {
        format: String,
        timezone: Option<String>,
    },
    Numeric {
        decimals: usize,
        point: String,
        thousands: String,
    },
    Money {
        currency: String,
        decimals: usize,
    },
}

#[derive(Clone)]
enum BadgeColors {
    Off,
    Map(Vec<(String, Color)>),
    Using(ColorFn),
}

#[derive(Clone)]
enum Text {
    Plain(String),
    Using(RecordTextFn),
}

#[derive(Clone)]
enum CellDescription {
    Content(Content),
    Using(RecordContentFn),
}

#[derive(Clone)]
enum Copyable {
    Off,
    Raw,
    Using(CopyFn),
}

#[derive(Clone)]
enum Colspan {
    Fixed(u32),
    Using(SpanFn),
}

#[derive(Clone)]
struct Editable {
    linker: Option<(String, Map<String, Value>)>,
    input_name: Option<String>,
    disabled: Option<BoolFn>,
}

#[derive(Clone)]
enum Kind {
    Text,
    Toggle(Editable),
    TextInput {
        editable: Editable,
        input_type: CellInputType,
        placeholder: Option<String>,
        step: Option<String>,
        max_length: Option<u32>,
    },
    Select {
        editable: Editable,
        options: OptionsFn,
        empty_option: Option<String>,
    },
    Image {
        size: ImageSize,
        circular: bool,
        preview: bool,
        alt: Option<Text>,
        stack_limit: Option<usize>,
        url: Option<UrlFn>,
    },
}

/// A table column (PHP `Column`, plus the `Columns\*` kinds through [`Column::toggle`],
/// [`Column::text_input`], [`Column::select`] and [`Column::image`]).
///
/// ```
/// use cg_component::CellAlign;
/// use cg_component::table::{Column, Summarizer};
///
/// let price = Column::new("price", "單價").numeric(0).align(CellAlign::End).sortable();
/// let total = Column::new("subtotal", "小計").formula("=price * qty").summarize([Summarizer::sum()]);
/// ```
#[derive(Clone)]
pub struct Column {
    pub(crate) key: String,
    label: Content,
    state_resolver: Option<StateFn>,
    state_formatter: Option<FormatFn>,
    placeholder: Option<Content>,
    pub(crate) align: CellAlign,
    pub(crate) wrap: bool,
    sortable: bool,
    sort_url: Option<SortUrlFn>,
    sort_direction: Option<super::SortDirection>,
    sort_linker: Option<(String, Map<String, Value>)>,
    sort_attribute: Option<String>,
    searchable: bool,
    search_attributes: Option<Vec<String>>,
    toggleable: bool,
    toggled_hidden_by_default: bool,
    collapsible: bool,
    format: Option<Format>,
    limit: Option<(usize, String)>,
    prefix: Option<Text>,
    suffix: Option<Text>,
    badge: BadgeColors,
    boolean: Option<(String, String)>,
    description: Option<CellDescription>,
    formula: Option<Expression>,
    copyable: Copyable,
    copy_label: String,
    colspan: Colspan,
    pub(crate) visible_from: Option<Breakpoint>,
    pub(crate) summarizers: Vec<Summarizer>,
    pub(crate) visible: bool,
    kind: Kind,
}

impl fmt::Debug for Column {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Column").field("key", &self.key).finish_non_exhaustive()
    }
}

const fn plain_editable() -> Editable {
    Editable {
        linker: None,
        input_name: None,
        disabled: None,
    }
}

impl Column {
    /// # Panics
    ///
    /// Panics on a key outside `^[A-Za-z_][A-Za-z0-9_.-]*$`.
    #[must_use]
    pub fn new(key: &str, label: impl Into<Content>) -> Self {
        let mut chars = key.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
        assert!(valid, "Column key 不合法 [{key}]。");
        Self {
            key: key.to_owned(),
            label: label.into(),
            state_resolver: None,
            state_formatter: None,
            placeholder: None,
            align: CellAlign::Start,
            wrap: true,
            sortable: false,
            sort_url: None,
            sort_direction: None,
            sort_linker: None,
            sort_attribute: None,
            searchable: false,
            search_attributes: None,
            toggleable: false,
            toggled_hidden_by_default: false,
            collapsible: false,
            format: None,
            limit: None,
            prefix: None,
            suffix: None,
            badge: BadgeColors::Off,
            boolean: None,
            description: None,
            formula: None,
            copyable: Copyable::Off,
            copy_label: "複製".to_owned(),
            colspan: Colspan::Fixed(1),
            visible_from: None,
            summarizers: Vec::new(),
            visible: true,
            kind: Kind::Text,
        }
    }

    /// An editable on/off switch (PHP `ToggleColumn`).
    #[must_use]
    pub fn toggle(key: &str, label: impl Into<Content>) -> Self {
        Self {
            kind: Kind::Toggle(plain_editable()),
            ..Self::new(key, label)
        }
    }

    /// An editable input (PHP `TextInputColumn`).
    #[must_use]
    pub fn text_input(key: &str, label: impl Into<Content>) -> Self {
        Self {
            kind: Kind::TextInput {
                editable: plain_editable(),
                input_type: CellInputType::Text,
                placeholder: None,
                step: None,
                max_length: None,
            },
            ..Self::new(key, label)
        }
    }

    /// An editable dropdown (PHP `SelectColumn`): `(value, label)` options.
    #[must_use]
    pub fn select<V: ToString, L: ToString>(
        key: &str,
        label: impl Into<Content>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        let options: Vec<(String, String)> = options
            .into_iter()
            .map(|(v, l)| (v.to_string(), l.to_string()))
            .collect();
        Self {
            kind: Kind::Select {
                editable: plain_editable(),
                options: Arc::new(move |_| options.clone()),
                empty_option: None,
            },
            ..Self::new(key, label)
        }
    }

    /// Thumbnails from the state's URL (or list of URLs) (PHP `ImageColumn`).
    #[must_use]
    pub fn image(key: &str, label: impl Into<Content>) -> Self {
        Self {
            kind: Kind::Image {
                size: ImageSize::Md,
                circular: false,
                preview: false,
                alt: None,
                stack_limit: None,
                url: None,
            },
            ..Self::new(key, label)
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<Content>) -> Self {
        self.label = label.into();
        self
    }

    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    #[must_use]
    pub const fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    #[must_use]
    pub const fn hidden(self, hidden: bool) -> Self {
        self.visible(!hidden)
    }

    /// The state from the record instead of the key's attribute.
    #[must_use]
    pub fn state_using(mut self, resolver: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Self {
        self.state_resolver = Some(Arc::new(resolver));
        self
    }

    /// The cell content from `(state, record)`; `None` shows the placeholder.
    #[must_use]
    pub fn format_state_using(
        mut self,
        formatter: impl Fn(&Value, &Value) -> Option<Content> + Send + Sync + 'static,
    ) -> Self {
        self.state_formatter = Some(Arc::new(formatter));
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<Content>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    #[must_use]
    pub const fn align(mut self, align: CellAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    /// Sorted by the Table from the query string.
    #[must_use]
    pub const fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// An external sort link: `url(column_key, next_direction)`.
    ///
    /// # Panics
    ///
    /// Panics with [`linker_sort`](Self::linker_sort) set.
    #[must_use]
    pub fn sort_url(mut self, url: impl Fn(&str, &str) -> String + Send + Sync + 'static) -> Self {
        assert!(
            self.sort_linker.is_none(),
            "Column sortUrl 與 linkerSort 不可同時設定。"
        );
        self.sortable = true;
        self.sort_url = Some(Arc::new(url));
        self
    }

    /// Sorting calls a Linker method with `{column, direction}` plus `extra`.
    ///
    /// # Panics
    ///
    /// Panics with [`sort_url`](Self::sort_url) set, or on an invalid method name.
    #[must_use]
    pub fn linker_sort(mut self, method: &str, extra: Map<String, Value>) -> Self {
        assert!(self.sort_url.is_none(), "Column linkerSort 與 sortUrl 不可同時設定。");
        assert!(valid_method(method), "@linkerBind 第 0 組的 call 不合法：{method}");
        self.sortable = true;
        self.sort_linker = Some((method.to_owned(), extra));
        self
    }

    /// The direction an externally sorted column shows.
    #[must_use]
    pub const fn sort_direction(mut self, direction: Option<super::SortDirection>) -> Self {
        self.sort_direction = direction;
        self
    }

    /// Sorts by this attribute instead of the key.
    ///
    /// # Panics
    ///
    /// Panics on an invalid attribute name.
    #[must_use]
    pub fn sort_attribute(mut self, attribute: &str) -> Self {
        assert!(valid_attribute(attribute), "Column attribute 不合法 [{attribute}]。");
        self.sortable = true;
        self.sort_attribute = Some(attribute.to_owned());
        self
    }

    /// Included in the table's search.
    #[must_use]
    pub const fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// Searched by these attributes instead of the key.
    ///
    /// # Panics
    ///
    /// Panics on an empty list or an invalid attribute name.
    #[must_use]
    pub fn search_attributes(mut self, attributes: &[&str]) -> Self {
        assert!(
            !attributes.is_empty(),
            "Column [{}] searchable 欄位不可為空陣列。",
            self.key
        );
        for attribute in attributes {
            assert!(valid_attribute(attribute), "Column attribute 不合法 [{attribute}]。");
        }
        self.searchable = true;
        self.search_attributes = Some(attributes.iter().map(|a| (*a).to_owned()).collect());
        self
    }

    /// Lets the user show or hide the column from the 欄位 menu.
    #[must_use]
    pub const fn toggleable(mut self, hidden_by_default: bool) -> Self {
        self.toggleable = true;
        self.toggled_hidden_by_default = hidden_by_default;
        self
    }

    /// Moves into each row's expandable panel as `label: value`.
    #[must_use]
    pub const fn collapsible(mut self) -> Self {
        self.collapsible = true;
        self
    }

    /// Formats with PHP `date()` letters (default `Y-m-d`), in `timezone` or the app's.
    #[must_use]
    pub fn date(mut self, format: &str, timezone: Option<&str>) -> Self {
        self.format = Some(Format::Date {
            format: format.to_owned(),
            timezone: timezone.map(str::to_owned),
        });
        self
    }

    /// `date("Y-m-d H:i")`.
    #[must_use]
    pub fn date_time(self) -> Self {
        self.date("Y-m-d H:i", None)
    }

    /// `number_format` with `decimals` and `.`/`,`.
    #[must_use]
    pub fn numeric(self, decimals: usize) -> Self {
        self.numeric_with(decimals, ".", ",")
    }

    #[must_use]
    pub fn numeric_with(mut self, decimals: usize, point: &str, thousands: &str) -> Self {
        self.format = Some(Format::Numeric {
            decimals,
            point: point.to_owned(),
            thousands: thousands.to_owned(),
        });
        self
    }

    /// Laravel `Number::currency` (ICU `en`), such as `NT$1,234`.
    ///
    /// # Panics
    ///
    /// Panics unless `currency` is an ISO 4217 code.
    #[must_use]
    pub fn money(mut self, currency: &str, decimals: usize) -> Self {
        assert!(
            currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()),
            "Column money currency 必須是 ISO 4217 代碼 [{currency}]。"
        );
        self.format = Some(Format::Money {
            currency: currency.to_owned(),
            decimals,
        });
        self
    }

    /// Laravel `Str::limit`, measured in display width.
    ///
    /// # Panics
    ///
    /// Panics on 0.
    #[must_use]
    pub fn limit(mut self, length: usize, end: &str) -> Self {
        assert!(length >= 1, "Column limit 必須大於 0。");
        self.limit = Some((length, end.to_owned()));
        self
    }

    #[must_use]
    pub fn prefix(mut self, prefix: &str) -> Self {
        self.prefix = Some(Text::Plain(prefix.to_owned()));
        self
    }

    #[must_use]
    pub fn prefix_using(mut self, prefix: impl Fn(&Value) -> Option<String> + Send + Sync + 'static) -> Self {
        self.prefix = Some(Text::Using(Arc::new(prefix)));
        self
    }

    #[must_use]
    pub fn suffix(mut self, suffix: &str) -> Self {
        self.suffix = Some(Text::Plain(suffix.to_owned()));
        self
    }

    #[must_use]
    pub fn suffix_using(mut self, suffix: impl Fn(&Value) -> Option<String> + Send + Sync + 'static) -> Self {
        self.suffix = Some(Text::Using(Arc::new(suffix)));
        self
    }

    /// Shows the value as a Badge coloured by the raw value (unlisted values are neutral).
    #[must_use]
    pub fn badge<K: ToString>(mut self, colors: impl IntoIterator<Item = (K, Color)>) -> Self {
        self.badge = BadgeColors::Map(colors.into_iter().map(|(k, c)| (k.to_string(), c)).collect());
        self
    }

    /// A Badge coloured by `(state, record)`.
    #[must_use]
    pub fn badge_using(mut self, colors: impl Fn(&Value, &Value) -> Color + Send + Sync + 'static) -> Self {
        self.badge = BadgeColors::Using(Arc::new(colors));
        self
    }

    /// A check or x icon, labelled for screen readers.
    #[must_use]
    pub fn boolean(mut self, true_label: &str, false_label: &str) -> Self {
        self.boolean = Some((true_label.to_owned(), false_label.to_owned()));
        self
    }

    /// Secondary text below the value.
    #[must_use]
    pub fn description(mut self, description: impl Into<Content>) -> Self {
        self.description = Some(CellDescription::Content(description.into()));
        self
    }

    #[must_use]
    pub fn description_using(
        mut self,
        description: impl Fn(&Value) -> Option<Content> + Send + Sync + 'static,
    ) -> Self {
        self.description = Some(CellDescription::Using(Arc::new(description)));
        self
    }

    /// An Excel-like formula over the row's other columns (see [`Expression`]).
    ///
    /// # Panics
    ///
    /// Panics when the formula doesn't parse.
    #[must_use]
    pub fn formula(mut self, formula: &str) -> Self {
        self.formula = Some(Expression::parse(formula).unwrap_or_else(|error| panic!("{error}")));
        self
    }

    /// A copy button next to the value (shown once `table.js` binds it).
    #[must_use]
    pub fn copyable(mut self, label: &str) -> Self {
        self.copyable = Copyable::Raw;
        self.copy_label = label.to_owned();
        self
    }

    /// Copies `(record, state)`'s result instead of the state.
    #[must_use]
    pub fn copyable_using(
        mut self,
        label: &str,
        value: impl Fn(&Value, &Value) -> Value + Send + Sync + 'static,
    ) -> Self {
        self.copyable = Copyable::Using(Arc::new(value));
        self.copy_label = label.to_owned();
        self
    }

    /// The cell spans this many columns to the right.
    ///
    /// # Panics
    ///
    /// Panics on 0.
    #[must_use]
    pub fn colspan(mut self, span: u32) -> Self {
        assert!(span >= 1, "Column colspan 必須大於 0。");
        self.colspan = Colspan::Fixed(span);
        self
    }

    #[must_use]
    pub fn colspan_using(mut self, span: impl Fn(&Value) -> u32 + Send + Sync + 'static) -> Self {
        self.colspan = Colspan::Using(Arc::new(span));
        self
    }

    /// Hidden while the container is narrower than the breakpoint.
    #[must_use]
    pub const fn visible_from(mut self, breakpoint: Option<Breakpoint>) -> Self {
        self.visible_from = breakpoint;
        self
    }

    #[must_use]
    pub fn summarize(mut self, summarizers: impl IntoIterator<Item = Summarizer>) -> Self {
        self.summarizers = summarizers.into_iter().collect();
        self
    }

    // ---- editable kinds ----

    fn editable_mut(&mut self) -> &mut Editable {
        match &mut self.kind {
            Kind::Toggle(editable) | Kind::TextInput { editable, .. } | Kind::Select { editable, .. } => editable,
            _ => panic!("Column [{}] 不是編輯型欄位。", self.key),
        }
    }

    /// Editable kinds: calls a Linker method on change with `{row, column, value}` plus `extra`.
    ///
    /// # Panics
    ///
    /// Panics on a non-editable column or an invalid method name.
    #[must_use]
    pub fn linker_update(mut self, method: &str, extra: Map<String, Value>) -> Self {
        assert!(valid_method(method), "@linkerBind 第 0 組的 call 不合法：{method}");
        self.editable_mut().linker = Some((method.to_owned(), extra));
        self
    }

    /// Editable kinds: the input name, `{key}` replaced by the row key (default `column[key]`).
    ///
    /// # Panics
    ///
    /// Panics on a non-editable column.
    #[must_use]
    pub fn input_name(mut self, name: &str) -> Self {
        self.editable_mut().input_name = Some(name.to_owned());
        self
    }

    /// Editable kinds: disabled for records where `condition` is true.
    ///
    /// # Panics
    ///
    /// Panics on a non-editable column.
    #[must_use]
    pub fn disabled_when(mut self, condition: impl Fn(&Value) -> bool + Send + Sync + 'static) -> Self {
        self.editable_mut().disabled = Some(Arc::new(condition));
        self
    }

    /// Text inputs: the input type.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn input_type(mut self, kind: CellInputType) -> Self {
        match &mut self.kind {
            Kind::TextInput { input_type, .. } => *input_type = kind,
            _ => panic!("Column [{}] 不是 TextInputColumn。", self.key),
        }
        self
    }

    /// Text inputs: `placeholder`, `step` and `maxlength`.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn input_options(mut self, placeholder: Option<&str>, step: Option<&str>, max_length: Option<u32>) -> Self {
        match &mut self.kind {
            Kind::TextInput {
                placeholder: p,
                step: s,
                max_length: m,
                ..
            } => {
                *p = placeholder.map(str::to_owned);
                *s = step.map(str::to_owned);
                *m = max_length;
            }
            _ => panic!("Column [{}] 不是 TextInputColumn。", self.key),
        }
        self
    }

    /// Selects: a first option with an empty value.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn empty_option(mut self, label: &str) -> Self {
        match &mut self.kind {
            Kind::Select { empty_option, .. } => *empty_option = Some(label.to_owned()),
            _ => panic!("Column [{}] 不是 SelectColumn。", self.key),
        }
        self
    }

    /// Images: size, round crop, link to the full image, and how many to show before `+N`.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn image_options(mut self, image_size: ImageSize, round: bool, link: bool, limit: Option<usize>) -> Self {
        match &mut self.kind {
            Kind::Image {
                size,
                circular,
                preview,
                stack_limit,
                ..
            } => {
                *size = image_size;
                *circular = round;
                *preview = link;
                *stack_limit = limit;
            }
            _ => panic!("Column [{}] 不是 ImageColumn。", self.key),
        }
        self
    }

    /// Images: the `alt` text.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn alt(mut self, text: &str) -> Self {
        match &mut self.kind {
            Kind::Image { alt, .. } => *alt = Some(Text::Plain(text.to_owned())),
            _ => panic!("Column [{}] 不是 ImageColumn。", self.key),
        }
        self
    }

    /// Images: turns a stored path into a URL.
    ///
    /// # Panics
    ///
    /// Panics on another kind of column.
    #[must_use]
    pub fn url_using(mut self, resolver: impl Fn(&str, &Value) -> String + Send + Sync + 'static) -> Self {
        match &mut self.kind {
            Kind::Image { url, .. } => *url = Some(Arc::new(resolver)),
            _ => panic!("Column [{}] 不是 ImageColumn。", self.key),
        }
        self
    }

    // ---- what the table reads ----

    pub(crate) const fn is_sortable(&self) -> bool {
        self.sortable
    }

    /// Sorted by the Table, not by an external URL or Linker.
    pub(crate) fn is_managed_sortable(&self) -> bool {
        self.sortable && self.sort_url.is_none() && self.sort_linker.is_none()
    }

    pub(crate) fn sort_key(&self) -> &str {
        self.sort_attribute.as_deref().unwrap_or(&self.key)
    }

    pub(crate) const fn is_searchable(&self) -> bool {
        self.searchable
    }

    pub(crate) const fn is_toggleable(&self) -> bool {
        self.toggleable
    }

    pub(crate) const fn is_toggled_hidden_by_default(&self) -> bool {
        self.toggled_hidden_by_default
    }

    pub(crate) const fn is_collapsible(&self) -> bool {
        self.collapsible
    }

    pub(crate) fn has_colspan(&self) -> bool {
        !matches!(self.colspan, Colspan::Fixed(1))
    }

    pub(crate) fn get_colspan(&self, record: &Value) -> u32 {
        let span = match &self.colspan {
            Colspan::Fixed(span) => *span,
            Colspan::Using(resolver) => resolver(record),
        };
        assert!(span >= 1, "Column [{}] colspan 必須回傳大於 0 的整數。", self.key);
        span
    }

    pub(crate) fn label_markup(&self) -> String {
        self.label.to_markup().into_owned()
    }

    /// The label as plain text (PHP `strip_tags` + `html_entity_decode` + `trim`).
    pub(crate) fn label_plain(&self) -> String {
        plain(&self.label_markup())
    }

    /// The unformatted state. Formulas resolve other columns through `columns`.
    pub(crate) fn state(&self, record: &Value, columns: &ColumnSet<'_>) -> Result<Value, FormulaError> {
        if let Some(formula) = &self.formula {
            let value = formula.evaluate(&mut |reference| Ok(Val::from_json(&columns.resolve(reference, record)?)))?;
            return Ok(value.to_json());
        }
        Ok(match &self.state_resolver {
            Some(resolver) => resolver(record),
            None => data_get(record, &self.key),
        })
    }

    fn safe_state(&self, record: &Value, columns: &ColumnSet<'_>) -> Value {
        self.state(record, columns).unwrap_or(Value::Null)
    }

    /// What in-memory search compares: the state for computed columns, else the attributes.
    pub(crate) fn search_values(&self, record: &Value, columns: &ColumnSet<'_>) -> Vec<Value> {
        if (self.state_resolver.is_some() || self.formula.is_some()) && self.search_attributes.is_none() {
            return vec![self.safe_state(record, columns)];
        }
        match &self.search_attributes {
            Some(attributes) => attributes.iter().map(|attribute| data_get(record, attribute)).collect(),
            None => vec![data_get(record, &self.key)],
        }
    }

    /// What in-memory sorting compares.
    pub(crate) fn sort_value(&self, record: &Value, columns: &ColumnSet<'_>) -> Value {
        if (self.state_resolver.is_some() || self.formula.is_some()) && self.sort_attribute.is_none() {
            return self.safe_state(record, columns);
        }
        data_get(record, self.sort_key())
    }

    pub(crate) fn sort_binding(&self, next: &str) -> Option<String> {
        self.sort_linker.as_ref().map(|(method, extra)| {
            let mut extra = extra.clone();
            extra.insert("column".into(), Value::from(self.key.as_str()));
            extra.insert("direction".into(), Value::from(next));
            linker_bind(&json!([{"call": method, "on": "click", "extra": extra, "prevent": true}]))
        })
    }

    pub(crate) fn external_sort_url(&self, next: &str) -> Option<String> {
        self.sort_url.as_ref().map(|resolver| {
            let url = resolver(&self.key, next);
            assert!(safe_url::http(&url), "Column [{}] sort URL 不安全。", self.key);
            url
        })
    }

    pub(crate) const fn declared_sort_direction(&self) -> Option<super::SortDirection> {
        self.sort_direction
    }

    // ---- cells ----

    /// The cell's HTML.
    pub(crate) fn cell(&self, record: &Value, row_key: &RowKey, columns: &ColumnSet<'_>) -> String {
        let raw = match self.state(record, columns) {
            Ok(raw) => raw,
            Err(error) => {
                return format!(
                    "<span class=\"cg-table__formula-error\" title=\"{}\">{}</span>",
                    escape(&error.message),
                    escape(error.code)
                );
            }
        };

        let mut state = self.format_cell_state(&raw, record, row_key);
        let empty = match &state {
            Cell::Empty => true,
            Cell::Text(text) => text.is_empty(),
            Cell::Html(_) => false,
        };
        if empty {
            state = self
                .placeholder
                .as_ref()
                .map_or(Cell::Empty, |p| Cell::Html(p.to_markup().into_owned()));
        } else if self.state_formatter.is_some()
            && !matches!(self.badge, BadgeColors::Off)
            && let Cell::Text(text) = &state
        {
            state = Cell::Html(self.badge_for(text, &raw, record));
        }

        let mut html = state.into_html();
        let description = match &self.description {
            Some(CellDescription::Content(content)) => Some(content.clone()),
            Some(CellDescription::Using(resolver)) => resolver(record),
            None => None,
        };
        if let Some(description) = description.filter(|d| !d.as_source().is_empty()) {
            let _ = write!(
                html,
                "<span class=\"cg-table__description\">{}</span>",
                description.to_markup()
            );
        }

        if !matches!(self.copyable, Copyable::Off) && !raw.is_null() && raw.as_str() != Some("") {
            html = format!(
                "<span class=\"cg-table__copyable\">{html}{}</span>",
                self.copy_button(record, &raw)
            );
        }
        html
    }

    fn format_cell_state(&self, state: &Value, record: &Value, row_key: &RowKey) -> Cell {
        match &self.kind {
            Kind::Toggle(editable) | Kind::TextInput { editable, .. } | Kind::Select { editable, .. } => {
                return Cell::Html(self.editable_cell(editable, state, record, row_key));
            }
            Kind::Image { .. } => return self.image_cell(state, record),
            Kind::Text => {}
        }

        if let Some(formatter) = &self.state_formatter {
            return match formatter(state, record) {
                None => Cell::Empty,
                Some(Content::Text(text)) => Cell::Text(text),
                Some(Content::Html(html)) => Cell::Html(html.as_str().to_owned()),
            };
        }

        if let Some((true_label, false_label)) = &self.boolean {
            if state.is_null() {
                return Cell::Empty;
            }
            let on = truthy(state);
            let label = if on { true_label } else { false_label };
            let icon = Icon::new(if on { "check" } else { "x" })
                .size(IconSize::Sm)
                .label(label.clone())
                .render();
            return Cell::Html(format!(
                "<span class=\"cg-table-boolean cg-table-boolean--{}\">{}</span>",
                if on { "true" } else { "false" },
                icon.as_str()
            ));
        }

        match self.apply_format(state, Some(record)) {
            None => Cell::Empty,
            Some(formatted) if !formatted.is_empty() && !matches!(self.badge, BadgeColors::Off) => {
                Cell::Html(self.badge_for(&formatted, state, record))
            }
            Some(formatted) => Cell::Text(formatted),
        }
    }

    /// The column's formats on a summary value (closures for prefix/suffix are skipped).
    pub(crate) fn format_summary_value(&self, value: &Value) -> Option<String> {
        self.apply_format(value, None).map(|text| escape(&text).into_owned())
    }

    /// PHP `applyFormat`: `None` for null, the text otherwise.
    fn apply_format(&self, state: &Value, record: Option<&Value>) -> Option<String> {
        if state.is_null() {
            return None;
        }
        if state.as_str() == Some("") {
            return Some(String::new());
        }

        // 格式化後是不是字串：Str::limit 只套用在字串上（PHP 的 int、bool 原樣保留）。
        let (mut text, is_text) = match &self.format {
            Some(Format::Date { format, timezone }) if matches!(state, Value::String(_) | Value::Number(_)) => {
                let moment = php::parse_moment(&stringify(state))
                    .unwrap_or_else(|| panic!("Column [{}] 無法解析日期 [{}]。", self.key, stringify(state)));
                let moment = match timezone {
                    Some(tz) => moment.in_tz(tz).unwrap_or(moment),
                    None => moment,
                };
                (php::date_format(&moment, format), true)
            }
            Some(Format::Numeric {
                decimals,
                point,
                thousands,
            }) if is_numeric(state) => (php::number_format(as_float(state), *decimals, point, thousands), true),
            Some(Format::Money { currency, decimals }) if is_numeric(state) => {
                (php::currency(as_float(state), currency, *decimals), true)
            }
            _ => (stringify(state), state.is_string()),
        };

        if let Some((length, end)) = &self.limit
            && is_text
        {
            text = php::str_limit(&text, *length, end);
        }

        if self.prefix.is_some() || self.suffix.is_some() {
            let resolve = |part: &Option<Text>| -> String {
                match part {
                    Some(Text::Plain(text)) => text.clone(),
                    Some(Text::Using(resolver)) => record.and_then(|record| resolver(record)).unwrap_or_default(),
                    None => String::new(),
                }
            };
            text = format!("{}{text}{}", resolve(&self.prefix), resolve(&self.suffix));
        }

        Some(text)
    }

    fn badge_for(&self, label: &str, raw: &Value, record: &Value) -> String {
        let key = match raw {
            Value::Bool(false) => String::new(),
            Value::Bool(true) | Value::Number(_) | Value::String(_) => stringify(raw),
            _ => label.to_owned(),
        };
        let color = match &self.badge {
            BadgeColors::Using(resolver) => resolver(raw, record),
            BadgeColors::Map(colors) => colors
                .iter()
                .find(|(k, _)| *k == key)
                .map_or(Color::Neutral, |(_, c)| *c),
            BadgeColors::Off => Color::Neutral,
        };
        Badge::new(label).color(color).render().as_str().to_owned()
    }

    fn copy_button(&self, record: &Value, raw: &Value) -> String {
        let value = match &self.copyable {
            Copyable::Using(resolver) => resolver(record, raw),
            _ => raw.clone(),
        };
        if value.is_null() || value.as_str() == Some("") || value == Value::Bool(false) {
            return String::new();
        }
        // hidden：沒有 JavaScript 時無法使用剪貼簿，table.js 綁定後才顯示。
        format!(
            "<button type=\"button\" class=\"cg-table__copy\" data-table-copy=\"{}\" hidden>{}<span class=\"cg-visually-hidden\">{}</span></button>",
            escape(&stringify(&value)),
            Icon::new("copy").size(IconSize::Sm).render().as_str(),
            escape(&self.copy_label)
        )
    }

    fn input_name_for(&self, editable: &Editable, row_key: &RowKey) -> String {
        match &editable.input_name {
            Some(name) => name.replace("{key}", &row_key.to_string()),
            None => format!("{}[{row_key}]", self.key),
        }
    }

    fn editable_cell(&self, editable: &Editable, state: &Value, record: &Value, row_key: &RowKey) -> String {
        let disabled = editable.disabled.as_ref().is_some_and(|condition| condition(record));
        let name = self.input_name_for(editable, row_key);
        let mut attributes = format!(
            "name=\"{}\" aria-label=\"{}\" data-table-editable=\"{}\"{}",
            escape(&name),
            escape(&format!("{} {row_key}", self.label_plain_or_source())),
            escape(&self.key),
            if disabled { " disabled" } else { "" }
        );
        if let Some((method, extra)) = &editable.linker
            && !disabled
        {
            let mut extra = extra.clone();
            extra.insert("row".into(), row_key.to_json());
            extra.insert("column".into(), Value::from(self.key.as_str()));
            attributes.push_str(&linker_bind(
                &json!([{"call": method, "on": "change", "value": "value", "extra": extra}]),
            ));
        }

        let scalar = match state {
            Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
            other => stringify(other),
        };

        match &self.kind {
            Kind::Toggle(_) => {
                let hidden = if editable.linker.is_none() {
                    format!("<input type=\"hidden\" name=\"{}\" value=\"0\">", escape(&name))
                } else {
                    String::new()
                };
                format!(
                    "{hidden}<input type=\"checkbox\" role=\"switch\" class=\"cg-choice-field__control cg-checkbox cg-table__toggle-input\" value=\"1\" {attributes}{}>",
                    if truthy(state) { " checked" } else { "" }
                )
            }
            Kind::TextInput {
                input_type,
                placeholder,
                step,
                max_length,
                ..
            } => {
                let mut html = format!(
                    "<input type=\"{input_type}\" class=\"cg-field__control cg-table__input\" value=\"{}\" {attributes}",
                    escape(&scalar)
                );
                if let Some(placeholder) = placeholder {
                    let _ = write!(html, " placeholder=\"{}\"", escape(placeholder));
                }
                if let Some(step) = step {
                    let _ = write!(html, " step=\"{}\"", escape(step));
                }
                if let Some(max_length) = max_length {
                    let _ = write!(html, " maxlength=\"{max_length}\"");
                }
                html + ">"
            }
            Kind::Select {
                options, empty_option, ..
            } => {
                let mut html = format!("<select class=\"cg-field__control cg-select cg-table__input\" {attributes}>");
                if let Some(empty) = empty_option {
                    let _ = write!(
                        html,
                        "<option value=\"\"{}>{}</option>",
                        if scalar.is_empty() { " selected" } else { "" },
                        escape(empty)
                    );
                }
                for (value, label) in options(record) {
                    let _ = write!(
                        html,
                        "<option value=\"{}\"{}>{}</option>",
                        escape(&value),
                        if value == scalar { " selected" } else { "" },
                        escape(&label)
                    );
                }
                html + "</select>"
            }
            _ => String::new(),
        }
    }

    /// PHP labels an editable cell with the label when it's text, else its stripped markup.
    fn label_plain_or_source(&self) -> String {
        match &self.label {
            Content::Text(text) => text.clone(),
            Content::Html(html) => strip_tags(html.as_str()),
        }
    }

    fn image_cell(&self, state: &Value, record: &Value) -> Cell {
        let Kind::Image {
            size,
            circular,
            preview,
            alt,
            stack_limit,
            url,
        } = &self.kind
        else {
            return Cell::Empty;
        };
        let items: Vec<Value> = match state {
            Value::Array(items) => items.clone(),
            other => vec![other.clone()],
        };
        let urls: Vec<String> = items
            .iter()
            .filter_map(|item| {
                let path = item.as_str()?;
                Some(match url {
                    Some(resolver) if !path.is_empty() => resolver(path, record),
                    _ => path.to_owned(),
                })
            })
            .filter(|u| !u.is_empty() && safe_url::http(u))
            .collect();
        if urls.is_empty() {
            return Cell::Empty;
        }

        let alt = match alt {
            Some(Text::Plain(text)) => text.clone(),
            Some(Text::Using(resolver)) => resolver(record).unwrap_or_default(),
            None => match &self.label {
                Content::Text(text) => strip_tags(text),
                Content::Html(_) => String::new(),
            },
        };
        let pixels = size.pixels();
        let visible = stack_limit.map_or(urls.len(), |limit| limit.min(urls.len()));
        let mut html = String::new();
        for url in &urls[..visible] {
            let image = format!(
                "<img class=\"cg-table-image{}\" src=\"{}\" alt=\"{}\" width=\"{pixels}\" height=\"{pixels}\" loading=\"lazy\" decoding=\"async\">",
                if *circular { " cg-table-image--circular" } else { "" },
                escape(url),
                escape(&alt)
            );
            if *preview {
                let _ = write!(
                    html,
                    "<a class=\"cg-table-image__link\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{image}</a>",
                    escape(url)
                );
            } else {
                html.push_str(&image);
            }
        }
        if urls.len() > visible {
            let _ = write!(
                html,
                "<span class=\"cg-table-image__more\">+{}</span>",
                urls.len() - visible
            );
        }
        Cell::Html(format!("<span class=\"cg-table-images\">{html}</span>"))
    }
}

/// A formatted cell before the placeholder, description and copy button.
enum Cell {
    Empty,
    Text(String),
    Html(String),
}

impl Cell {
    fn into_html(self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Text(text) => escape(&text).into_owned(),
            Self::Html(html) => html,
        }
    }
}

/// PHP `strip_tags`.
pub(crate) fn strip_tags(markup: &str) -> String {
    let mut text = String::with_capacity(markup.len());
    let mut in_tag = false;
    for character in markup.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            other if !in_tag => text.push(other),
            _ => {}
        }
    }
    text
}

/// `trim(html_entity_decode(strip_tags($markup)))`.
pub(crate) fn plain(markup: &str) -> String {
    strip_tags(markup)
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
        .trim()
        .to_owned()
}

/// Columns under one heading, as two `thead` rows with `scope="colgroup"` (PHP `ColumnGroup`).
///
/// ```
/// use cg_component::table::{Column, ColumnGroup};
///
/// let amount = ColumnGroup::new("金額", [Column::new("price", "單價"), Column::new("qty", "數量")]).key("amount");
/// ```
#[derive(Clone, Debug)]
pub struct ColumnGroup {
    label: Content,
    pub(crate) columns: Vec<Column>,
    pub(crate) align: CellAlign,
    key: String,
    pub(crate) visible: bool,
}

impl ColumnGroup {
    #[must_use]
    pub fn new(label: impl Into<Content>, columns: impl IntoIterator<Item = Column>) -> Self {
        let label = label.into();
        let seed = match &label {
            Content::Text(text) => text.clone(),
            Content::Html(_) => crate::html::next_instance().to_string(),
        };
        Self {
            label,
            columns: columns.into_iter().collect(),
            align: CellAlign::Center,
            key: format!("group-{}", &xxh128(&seed)[..8]),
            visible: true,
        }
    }

    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }

    #[must_use]
    pub const fn align(mut self, align: CellAlign) -> Self {
        self.align = align;
        self
    }

    #[must_use]
    pub const fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub(crate) fn label_markup(&self) -> String {
        self.label.to_markup().into_owned()
    }
}

/// A top-level entry of [`Table::new`](super::Table::new): a column or a group of columns.
#[derive(Clone, Debug)]
pub enum ColumnNode {
    Column(Box<Column>),
    Group(ColumnGroup),
}

impl From<Column> for ColumnNode {
    fn from(column: Column) -> Self {
        Self::Column(Box::new(column))
    }
}

impl From<ColumnGroup> for ColumnNode {
    fn from(group: ColumnGroup) -> Self {
        Self::Group(group)
    }
}

impl ColumnNode {
    pub(crate) fn key(&self) -> &str {
        match self {
            Self::Column(column) => &column.key,
            Self::Group(group) => &group.key,
        }
    }

    pub(crate) const fn is_visible(&self) -> bool {
        match self {
            Self::Column(column) => column.visible,
            Self::Group(group) => group.visible,
        }
    }

    /// The visible leaf columns in declared order.
    pub(crate) fn leaves(&self) -> Vec<&Column> {
        match self {
            Self::Column(column) if column.visible => vec![column],
            Self::Column(_) => Vec::new(),
            Self::Group(group) => group.columns.iter().filter(|c| c.visible).collect(),
        }
    }
}

/// Every column of one render, resolving formula references (PHP `ColumnSet`): a reference is a
/// column (possibly another formula) or else a record attribute. Cycles give `#CYCLE!`.
pub struct ColumnSet<'a> {
    columns: Vec<&'a Column>,
    evaluating: RefCell<Vec<String>>,
}

impl<'a> ColumnSet<'a> {
    pub(crate) fn new(columns: Vec<&'a Column>) -> Self {
        Self {
            columns,
            evaluating: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&'a Column> {
        self.columns.iter().find(|column| column.key == key).copied()
    }

    pub(crate) fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// One reference on one record.
    ///
    /// # Errors
    ///
    /// `#CYCLE!` on a circular reference, or the referenced formula's error.
    pub(crate) fn resolve(&self, reference: &str, record: &Value) -> Result<Value, FormulaError> {
        let Some(column) = self.get(reference) else {
            return Ok(data_get(record, reference));
        };
        if self.evaluating.borrow().iter().any(|key| key == reference) {
            return Err(FormulaError::new(
                "#CYCLE!",
                format!("公式欄位 [{reference}] 形成循環參照。"),
            ));
        }
        self.evaluating.borrow_mut().push(reference.to_owned());
        let result = column.state(record, self);
        self.evaluating.borrow_mut().retain(|key| key != reference);
        result
    }

    /// A whole column over `records` (summary formulas).
    ///
    /// # Errors
    ///
    /// The first formula error.
    pub(crate) fn values(&self, reference: &str, records: &[&Value]) -> Result<Vec<Value>, FormulaError> {
        records.iter().map(|record| self.resolve(reference, record)).collect()
    }
}
