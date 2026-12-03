//! PHP `App\Component\Chart\Chart` and `ChartSeries`: a chart whose drawing belongs to a front-end
//! driver (amCharts 5 by default, Chart.js built in). The builder only assembles a spec, written to
//! the root element's `data-chart` (JSON) plus a `<script type="application/json" data-chart-data>`
//! with the rows, so the same `resources/js/cg/chart` code draws it on both stacks.
//!
//! ```
//! use cg_component::{Chart, ChartSeries, Component};
//! use serde_json::json;
//!
//! let html = Chart::new("sales")
//!     .column()
//!     .category_field("city")
//!     .series([ChartSeries::new("sales", "銷量")])
//!     .data(vec![json!({ "city": "台北", "sales": 120 })])
//!     .render();
//! assert!(html.as_str().contains(r#"data-component="chart""#));
//! ```

use std::fmt::Write;

use serde_json::{Map, Value, json};

use crate::Component;
use crate::html::escape;
use crate::node::{NodeParts, node_builders};

pub const TYPES: [&str; 10] = [
    "line", "area", "step", "column", "bar", "scatter", "pie", "donut", "gantt", "raw",
];
pub const CURSORS: [&str; 6] = ["none", "cross", "horizontal", "vertical", "segment", "multi"];
pub const THEMES: [&str; 9] = [
    "animated",
    "dark",
    "responsive",
    "micro",
    "kelly",
    "moonrise",
    "spirited",
    "frozen",
    "dataviz",
];
pub const EXPORT_FORMATS: [&str; 9] = ["png", "jpg", "svg", "pdf", "csv", "json", "xlsx", "print", "html"];
pub const RANGES: [&str; 8] = ["1D", "1W", "1M", "3M", "6M", "1Y", "YTD", "all"];
pub const TIME_UNITS: [&str; 8] = [
    "millisecond",
    "second",
    "minute",
    "hour",
    "day",
    "week",
    "month",
    "year",
];
pub const DURATION_UNITS: [&str; 7] = ["year", "month", "week", "day", "hour", "minute", "second"];
pub const RENDERERS: [&str; 2] = ["canvas", "svg"];
const PDF_FONTS: [&str; 8] = [
    "notosans-tc",
    "notosans-sc",
    "notosans-jp",
    "notosans-kr",
    "cairo-arabic",
    "opensans-cyrillic",
    "rubik-hebrew",
    "sarabun-thai",
];

/// One data series (PHP `ChartSeries`).
#[derive(Clone, Debug)]
pub struct ChartSeries {
    key: String,
    name: String,
    r#type: Option<String>,
    axis: u8,
    color: Option<String>,
    stacked: bool,
    smooth: bool,
    visible: bool,
    width: Option<u8>,
    dashed: bool,
    tooltip: Option<String>,
    labels: Option<Value>,
}

impl ChartSeries {
    pub const TYPES: [&str; 5] = ["line", "area", "step", "column", "scatter"];
    pub const LABEL_STYLES: [&str; 3] = ["plain", "badge", "pill"];

    /// # Panics
    ///
    /// Panics unless `key` is a data field identifier.
    #[must_use]
    pub fn new(key: impl Into<String>, name: impl Into<String>) -> Self {
        let key = key.into();
        assert!(is_field(&key), "ChartSeries key 只能是資料欄位識別字 [{key}]。");
        Self {
            key,
            name: name.into(),
            r#type: None,
            axis: 1,
            color: None,
            stacked: false,
            smooth: false,
            visible: true,
            width: None,
            dashed: false,
            tooltip: None,
            labels: None,
        }
    }

    /// The series named after its field (PHP `ChartSeries::make($key)`).
    #[must_use]
    pub fn field(key: impl Into<String>) -> Self {
        let key = key.into();
        Self::new(key.clone(), key)
    }

    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Overrides the chart type for this series (line + column combos).
    ///
    /// # Panics
    ///
    /// Panics on an unknown type.
    #[must_use]
    pub fn r#type(mut self, kind: &str) -> Self {
        assert!(
            Self::TYPES.contains(&kind),
            "ChartSeries type 只接受 {}。",
            Self::TYPES.join("、")
        );
        self.r#type = Some(kind.to_owned());
        self
    }

    /// 1 = left Y1, 2 = right Y2.
    ///
    /// # Panics
    ///
    /// Panics unless 1 or 2.
    #[must_use]
    pub fn axis(mut self, axis: u8) -> Self {
        assert!(matches!(axis, 1 | 2), "ChartSeries axis 只能是 1 或 2。");
        self.axis = axis;
        self
    }

    #[must_use]
    pub fn y2(self) -> Self {
        self.axis(2)
    }

    /// # Panics
    ///
    /// Panics unless `#hex`, `rgb()` or `rgba()`.
    #[must_use]
    pub fn color(mut self, color: &str) -> Self {
        self.color = Some(assert_color(color, "ChartSeries color"));
        self
    }

    #[must_use]
    pub const fn stacked(mut self, stacked: bool) -> Self {
        self.stacked = stacked;
        self
    }

    #[must_use]
    pub const fn smooth(mut self) -> Self {
        self.smooth = true;
        self
    }

    #[must_use]
    pub const fn hidden(mut self, hidden: bool) -> Self {
        self.visible = !hidden;
        self
    }

    /// # Panics
    ///
    /// Panics outside 1–12.
    #[must_use]
    pub fn line_width(mut self, width: u8) -> Self {
        assert!((1..=12).contains(&width), "ChartSeries lineWidth 必須介於 1 到 12。");
        self.width = Some(width);
        self
    }

    #[must_use]
    pub const fn dashed(mut self, dashed: bool) -> Self {
        self.dashed = dashed;
        self
    }

    /// Placeholders `{name} {category} {date} {value}`; each driver translates them.
    #[must_use]
    pub fn tooltip(mut self, template: impl Into<String>) -> Self {
        self.tooltip = Some(template.into());
        self
    }

    /// Data point labels with PHP's defaults (`angle: 0, style: plain, minGap: 36`).
    #[must_use]
    pub fn labels(self) -> Self {
        self.labels_with(0, "plain", 36, None)
    }

    /// Data point labels; `min_gap` is the minimum pixel gap between neighbours.
    ///
    /// # Panics
    ///
    /// Panics when the angle is outside ±90, the style unknown or the gap outside 0–400.
    #[must_use]
    pub fn labels_with(mut self, angle: i32, style: &str, min_gap: i32, format: Option<&str>) -> Self {
        assert!(
            (-90..=90).contains(&angle),
            "ChartSeries labels angle 必須介於 -90 到 90。"
        );
        assert!(
            Self::LABEL_STYLES.contains(&style),
            "ChartSeries labels style 只接受 plain、badge、pill。"
        );
        assert!(
            (0..=400).contains(&min_gap),
            "ChartSeries labels minGap 必須介於 0 到 400。"
        );
        self.labels = Some(json!({ "angle": angle, "style": style, "minGap": min_gap, "format": format }));
        self
    }

    /// The spec entry (PHP `toArray()`: nulls dropped).
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("key".into(), json!(self.key));
        map.insert("name".into(), json!(self.name));
        insert_some(&mut map, "type", self.r#type.as_ref().map(|t| json!(t)));
        map.insert("axis".into(), json!(self.axis));
        insert_some(&mut map, "color", self.color.as_ref().map(|c| json!(c)));
        insert_some(&mut map, "stacked", self.stacked.then_some(json!(true)));
        insert_some(&mut map, "smooth", self.smooth.then_some(json!(true)));
        insert_some(&mut map, "visible", (!self.visible).then_some(json!(false)));
        insert_some(&mut map, "width", self.width.map(|w| json!(w)));
        insert_some(&mut map, "dashed", self.dashed.then_some(json!(true)));
        insert_some(&mut map, "tooltip", self.tooltip.as_ref().map(|t| json!(t)));
        insert_some(&mut map, "labels", self.labels.clone());
        Value::Object(map)
    }
}

/// One Gantt task (PHP `tasks()` rows).
#[derive(Clone, Debug)]
pub struct GanttTask {
    pub id: String,
    pub name: String,
    /// A date the chart can parse (`2026-12-03`, RFC 3339, milliseconds).
    pub start: Value,
    /// Working days; 0 = milestone.
    pub duration: f64,
    /// 0–100.
    pub progress: f64,
    pub parent: Option<String>,
    pub link: Vec<String>,
    pub color: Option<String>,
}

impl GanttTask {
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, start: impl Into<Value>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            start: start.into(),
            duration: 1.0,
            progress: 0.0,
            parent: None,
            link: Vec::new(),
            color: None,
        }
    }

    #[must_use]
    pub const fn duration(mut self, days: f64) -> Self {
        self.duration = days;
        self
    }

    #[must_use]
    pub const fn progress(mut self, percent: f64) -> Self {
        self.progress = percent;
        self
    }

    #[must_use]
    pub fn parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(parent.into());
        self
    }

    #[must_use]
    pub fn link<I, S>(mut self, to: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.link = to.into_iter().map(Into::into).collect();
        self
    }

    #[must_use]
    pub fn color(mut self, color: &str) -> Self {
        self.color = Some(assert_color(color, "Gantt color"));
        self
    }
}

/// The chart (PHP `Chart`). See the module docs.
#[derive(Clone, Debug)]
pub struct Chart {
    r#type: String,
    label: String,
    height: String,
    category_field: Option<String>,
    date_field: Option<String>,
    series: Vec<ChartSeries>,
    axes: [Option<Value>; 2],
    rows: Vec<Value>,
    title: Option<String>,
    subtitle: Option<String>,
    empty_text: Option<String>,
    empty_hint: Option<String>,
    no_data: String,
    number_format: Option<String>,
    marks: Vec<Value>,
    time: Option<Map<String, Value>>,
    cursor: String,
    empty_cursor: bool,
    zoom: Value,
    sync: Option<String>,
    sync_call: Option<String>,
    scrollbar: (bool, bool),
    legend: bool,
    legend_values: bool,
    export: Option<Map<String, Value>>,
    refresh_seconds: u32,
    window_size: u32,
    source: Option<String>,
    source_args: Map<String, Value>,
    theme: String,
    palette: Vec<String>,
    style: Map<String, Value>,
    hook: Option<String>,
    driver: Option<String>,
    driver_options: Map<String, Value>,
    gantt: Map<String, Value>,
    tasks: Vec<GanttTask>,
    locale: String,
    node: NodeParts,
}

node_builders!(Chart, node);

impl Chart {
    /// # Panics
    ///
    /// Panics unless `name` matches `^[A-Za-z][A-Za-z0-9_.-]*$`.
    #[must_use]
    pub fn new(name: &str) -> Self {
        assert!(is_token(name), "Chart name 不合法 [{name}]。");
        let mut node = NodeParts::default();
        node.key = Some(name.to_owned());
        Self {
            r#type: "line".into(),
            label: "圖表".into(),
            height: "420px".into(),
            category_field: None,
            date_field: None,
            series: Vec::new(),
            axes: [None, None],
            rows: Vec::new(),
            title: None,
            subtitle: None,
            empty_text: None,
            empty_hint: None,
            no_data: "No data".into(),
            number_format: None,
            marks: Vec::new(),
            time: None,
            cursor: "cross".into(),
            empty_cursor: false,
            zoom: json!({ "x": true, "y": false, "mode": "select", "wheel": false }),
            sync: None,
            sync_call: None,
            scrollbar: (false, false),
            legend: true,
            legend_values: false,
            export: None,
            refresh_seconds: 0,
            window_size: 0,
            source: None,
            source_args: Map::new(),
            theme: "animated".into(),
            palette: Vec::new(),
            style: Map::new(),
            hook: None,
            driver: None,
            driver_options: Map::new(),
            gantt: Map::new(),
            tasks: Vec::new(),
            locale: "en".into(),
            node,
        }
    }

    /// Gantt entry point (PHP `Chart::gantt()`).
    #[must_use]
    pub fn gantt(name: &str) -> Self {
        Self::new(name).r#type("gantt")
    }

    /* 型態 */

    /// # Panics
    ///
    /// Panics on an unknown type.
    #[must_use]
    pub fn r#type(mut self, kind: &str) -> Self {
        assert!(TYPES.contains(&kind), "Chart type 只接受 {}。", TYPES.join("、"));
        self.r#type = kind.to_owned();
        self
    }

    #[must_use]
    pub fn line(self) -> Self {
        self.r#type("line")
    }

    #[must_use]
    pub fn area(self) -> Self {
        self.r#type("area")
    }

    #[must_use]
    pub fn step(self) -> Self {
        self.r#type("step")
    }

    #[must_use]
    pub fn column(self) -> Self {
        self.r#type("column")
    }

    #[must_use]
    pub fn bar(self) -> Self {
        self.r#type("bar")
    }

    #[must_use]
    pub fn scatter(self) -> Self {
        self.r#type("scatter")
    }

    #[must_use]
    pub fn pie(self) -> Self {
        self.r#type("pie")
    }

    #[must_use]
    pub fn donut(self) -> Self {
        self.r#type("donut")
    }

    /// The accessible label.
    ///
    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        assert!(!label.trim().is_empty(), "Chart accessible label 不可為空。");
        self.label = label;
        self
    }

    /// `420px`, `60vh`, `20rem`.
    ///
    /// # Panics
    ///
    /// Panics on another unit or 1 / 5+ digits.
    #[must_use]
    pub fn height(mut self, height: &str) -> Self {
        let digits = height.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let unit = &height[digits.len()..];
        assert!(
            (2..=4).contains(&digits.len())
                && digits.bytes().all(|b| b.is_ascii_digit())
                && matches!(unit, "px" | "vh" | "rem"),
            "Chart height 必須是 px、vh 或 rem，例如 420px。"
        );
        self.height = height.to_owned();
        self
    }

    /// The app locale (`zh_TW`, `en`…): picks the chart's number/date locale.
    #[must_use]
    pub fn locale(mut self, locale: &str) -> Self {
        let locale = locale.replace('-', "_");
        self.locale = if ["zh_TW", "zh_HK", "zh_Hant"].iter().any(|p| locale.starts_with(p)) {
            "zh_Hant".into()
        } else if locale.starts_with("zh") {
            "zh_Hans".into()
        } else {
            "en".into()
        };
        self
    }

    /// The translated `No data` default (PHP `__('No data')`).
    #[must_use]
    pub fn no_data_label(mut self, text: impl Into<String>) -> Self {
        self.no_data = text.into();
        self
    }

    /* 資料 */

    /// # Panics
    ///
    /// Panics unless a field identifier.
    #[must_use]
    pub fn category_field(mut self, field: &str) -> Self {
        self.category_field = Some(assert_field(field));
        self
    }

    /// A time axis with the default `day × 1` granularity.
    #[must_use]
    pub fn date_field(self, field: &str) -> Self {
        self.date_field_with(field, "day", 1)
    }

    /// A time axis; date values may be strings or millisecond timestamps (output as milliseconds).
    ///
    /// # Panics
    ///
    /// Panics on an unknown unit or a zero count.
    #[must_use]
    pub fn date_field_with(mut self, field: &str, unit: &str, count: u32) -> Self {
        assert!(TIME_UNITS.contains(&unit) && count >= 1, "Chart 時間粒度不合法。");
        self.date_field = Some(assert_field(field));
        let time = self.time.get_or_insert_with(Map::new);
        time.insert("unit".into(), json!(unit));
        time.insert("count".into(), json!(count));
        self
    }

    /// # Panics
    ///
    /// Panics on a duplicate key.
    #[must_use]
    pub fn series(mut self, series: impl IntoIterator<Item = ChartSeries>) -> Self {
        let series: Vec<ChartSeries> = series.into_iter().collect();
        for (index, item) in series.iter().enumerate() {
            assert!(
                !series[..index].iter().any(|other| other.key == item.key),
                "Chart series key 重複 [{}]。",
                item.key
            );
        }
        self.series = series;
        self
    }

    /// Shorthand `[(field, name)]` (PHP `->series(['revenue' => '營收'])`).
    #[must_use]
    pub fn series_named(self, series: &[(&str, &str)]) -> Self {
        self.series(series.iter().map(|(key, name)| ChartSeries::new(*key, *name)))
    }

    /// The rows: JSON objects.
    #[must_use]
    pub fn data(mut self, rows: Vec<Value>) -> Self {
        self.rows = rows;
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn title(mut self, title: impl Into<String>, subtitle: Option<&str>) -> Self {
        let title = title.into();
        assert!(!title.trim().is_empty(), "Chart title 不可為空。");
        self.title = Some(title);
        self.subtitle = subtitle.map(str::to_owned);
        self
    }

    /// # Panics
    ///
    /// Panics when blank.
    #[must_use]
    pub fn empty_text(mut self, text: impl Into<String>, hint: Option<&str>) -> Self {
        let text = text.into();
        assert!(!text.trim().is_empty(), "Chart emptyText 不可為空。");
        self.empty_text = Some(text);
        self.empty_hint = hint.map(str::to_owned);
        self
    }

    /// The chart-wide neutral number format (`#,###.##`, `#.#%`, `$#,###`).
    ///
    /// # Panics
    ///
    /// Panics on characters outside PHP's allow-list or more than 40 characters.
    #[must_use]
    pub fn number_format(mut self, format: &str) -> Self {
        let ok = (1..=40).contains(&format.chars().count())
            && format.chars().all(|c| {
                c.is_ascii_alphabetic()
                    || "#0,. %$¥€£[]/-".contains(c)
                    || c.is_whitespace()
                    || ('\u{4e00}'..='\u{9fff}').contains(&c)
            });
        assert!(ok, "Chart numberFormat 含有不合法字元。");
        self.number_format = Some(format.to_owned());
        self
    }

    /* 標記 */

    /// A horizontal reference line (dashed) on Y1.
    #[must_use]
    pub fn mark_line(self, value: f64, label: Option<&str>, color: Option<&str>) -> Self {
        self.mark_line_with(value, label, color, 1, true)
    }

    /// # Panics
    ///
    /// Panics unless the axis is 1 or 2.
    #[must_use]
    pub fn mark_line_with(self, value: f64, label: Option<&str>, color: Option<&str>, axis: u8, dashed: bool) -> Self {
        let axis = mark_axis(axis);
        self.mark(
            "line",
            &[("value", number(value)), ("axis", json!(axis))],
            label,
            color,
            Some(dashed),
        )
    }

    /// A value band on Y1.
    #[must_use]
    pub fn mark_band(self, from: f64, to: f64, label: Option<&str>, color: Option<&str>) -> Self {
        self.mark_band_on(from, to, label, color, 1)
    }

    /// # Panics
    ///
    /// Panics unless `from < to` and the axis is 1 or 2.
    #[must_use]
    pub fn mark_band_on(self, from: f64, to: f64, label: Option<&str>, color: Option<&str>, axis: u8) -> Self {
        assert!(from < to, "Chart markBand from 必須小於 to。");
        let axis = mark_axis(axis);
        self.mark(
            "band",
            &[("from", number(from)), ("to", number(to)), ("axis", json!(axis))],
            label,
            color,
            None,
        )
    }

    /// A vertical marker on the time axis (needs `date_field`).
    #[must_use]
    pub fn mark_date(self, date: impl Into<Value>, label: Option<&str>, color: Option<&str>) -> Self {
        let value = timestamp(&date.into());
        self.mark("date", &[("value", json!(value))], label, color, Some(true))
    }

    /// A time period band (needs `date_field`).
    ///
    /// # Panics
    ///
    /// Panics unless `from` is before `to`.
    #[must_use]
    pub fn mark_period(
        self,
        from: impl Into<Value>,
        to: impl Into<Value>,
        label: Option<&str>,
        color: Option<&str>,
    ) -> Self {
        let (start, end) = (timestamp(&from.into()), timestamp(&to.into()));
        assert!(start < end, "Chart markPeriod from 必須早於 to。");
        self.mark(
            "period",
            &[("from", json!(start)), ("to", json!(end))],
            label,
            color,
            None,
        )
    }

    fn mark(
        mut self,
        kind: &str,
        target: &[(&str, Value)],
        label: Option<&str>,
        color: Option<&str>,
        dashed: Option<bool>,
    ) -> Self {
        if let Some(label) = label {
            assert!(
                !label.trim().is_empty() && label.chars().count() <= 60,
                "Chart mark label 需為 1–60 字。"
            );
        }
        let mut map = Map::new();
        map.insert("kind".into(), json!(kind));
        insert_some(&mut map, "label", label.map(|l| json!(l)));
        insert_some(
            &mut map,
            "color",
            color.map(|c| json!(assert_color(c, "Chart mark color"))),
        );
        insert_some(&mut map, "dashed", (dashed == Some(false)).then_some(json!(false)));
        for (name, value) in target {
            map.insert((*name).to_owned(), value.clone());
        }
        self.marks.push(Value::Object(map));
        self
    }

    /// Y1 / Y2: title, range, number format.
    ///
    /// # Panics
    ///
    /// Panics unless the axis is 1 or 2 and `min < max`.
    #[must_use]
    pub fn axis(
        mut self,
        axis: u8,
        title: Option<&str>,
        min: Option<f64>,
        max: Option<f64>,
        format: Option<&str>,
        logarithmic: bool,
    ) -> Self {
        assert!(matches!(axis, 1 | 2), "Chart axis 只能是 1 或 2。");
        if let (Some(min), Some(max)) = (min, max) {
            assert!(min < max, "Chart axis min 必須小於 max。");
        }
        let mut map = Map::new();
        insert_some(&mut map, "title", title.map(|t| json!(t)));
        insert_some(&mut map, "min", min.map(number));
        insert_some(&mut map, "max", max.map(number));
        insert_some(&mut map, "format", format.map(|f| json!(f)));
        insert_some(&mut map, "logarithmic", logarithmic.then_some(json!(true)));
        self.axes[usize::from(axis - 1)] = Some(Value::Object(map));
        self
    }

    /// Range buttons and local aggregation granularity.
    ///
    /// # Panics
    ///
    /// Panics on an unknown range or unit.
    #[must_use]
    pub fn time(mut self, ranges: &[&str], granularity: &[&str]) -> Self {
        for range in ranges {
            assert!(RANGES.contains(range), "Chart 不支援的範圍 [{range}]。");
        }
        for unit in granularity {
            assert!(TIME_UNITS.contains(unit), "Chart 不支援的粒度 [{unit}]。");
        }
        let time = self.time.get_or_insert_with(|| {
            json!({ "unit": "day", "count": 1 })
                .as_object()
                .cloned()
                .unwrap_or_default()
        });
        time.insert("ranges".into(), json!(ranges));
        time.insert("granularity".into(), json!(granularity));
        self
    }

    /* 互動 */

    /// # Panics
    ///
    /// Panics on an unknown mode.
    #[must_use]
    pub fn cursor(mut self, mode: &str) -> Self {
        assert!(CURSORS.contains(&mode), "Chart cursor 只接受 {}。", CURSORS.join("、"));
        self.cursor = mode.to_owned();
        self
    }

    #[must_use]
    pub const fn cursor_when_empty(mut self, show: bool) -> Self {
        self.empty_cursor = show;
        self
    }

    /// amCharts only: the round zoom-out button.
    #[must_use]
    pub fn zoom_out_button(self, show: bool) -> Self {
        self.driver_options("amcharts", json!({ "zoomOutButton": show }))
    }

    /// amCharts only: cursor value labels on the x / y axes.
    #[must_use]
    pub fn axis_tooltips(self, x: bool, y: bool) -> Self {
        self.driver_options("amcharts", json!({ "xAxisTooltip": x, "yAxisTooltip": y }))
    }

    /// amCharts only: `canvas` or `svg`.
    ///
    /// # Panics
    ///
    /// Panics on another renderer.
    #[must_use]
    pub fn renderer(self, renderer: &str) -> Self {
        assert!(RENDERERS.contains(&renderer), "Chart renderer 只接受 canvas 或 svg。");
        self.driver_options("amcharts", json!({ "renderer": renderer }))
    }

    /// # Panics
    ///
    /// Panics unless the mode is `select` or `pan`.
    #[must_use]
    pub fn zoom(mut self, x: bool, y: bool, mode: &str, wheel: bool) -> Self {
        assert!(
            matches!(mode, "select" | "pan"),
            "Chart zoom mode 只接受 select 或 pan。"
        );
        self.zoom = json!({ "x": x, "y": y, "mode": mode, "wheel": wheel });
        self
    }

    #[must_use]
    pub fn without_zoom(mut self) -> Self {
        self.zoom = json!({ "x": false, "y": false, "mode": "select", "wheel": false });
        self
    }

    /// Shares the zoom range with charts in the same group (and other tabs); `call` also stores it
    /// through a Linker method.
    ///
    /// # Panics
    ///
    /// Panics on an invalid token.
    #[must_use]
    pub fn sync_zoom(mut self, group: &str, call: Option<&str>) -> Self {
        self.sync = Some(assert_token(group, "Chart sync group"));
        self.sync_call = call.map(|call| assert_token(call, "Chart sync call"));
        self
    }

    #[must_use]
    pub const fn scrollbar(mut self, x: bool, y: bool) -> Self {
        self.scrollbar = (x, y);
        self
    }

    #[must_use]
    pub const fn legend(mut self, show: bool) -> Self {
        self.legend = show;
        self
    }

    #[must_use]
    pub const fn legend_values(mut self, show: bool) -> Self {
        self.legend_values = show;
        if show {
            self.legend = true;
        }
        self
    }

    /// `None` = every format.
    ///
    /// # Panics
    ///
    /// Panics on an unknown format.
    #[must_use]
    pub fn exportable(mut self, formats: Option<&[&str]>, filename: Option<&str>) -> Self {
        let formats = formats.unwrap_or(&EXPORT_FORMATS);
        for format in formats {
            assert!(EXPORT_FORMATS.contains(format), "Chart 不支援的匯出格式 [{format}]。");
        }
        let name = filename
            .map(str::to_owned)
            .or_else(|| self.node.key.clone())
            .unwrap_or_else(|| "chart".into());
        let mut export = Map::new();
        export.insert("formats".into(), json!(formats));
        export.insert("filename".into(), json!(safe_filename(&name)));
        self.export = Some(export);
        self
    }

    /* 動態更新 */

    /// A method on the mounted Linker returning `ok(['rows' => …])` or `ok(['append' => …])`.
    ///
    /// # Panics
    ///
    /// Panics on an invalid method name.
    #[must_use]
    pub fn source(mut self, method: &str, args: Map<String, Value>) -> Self {
        self.source = Some(assert_token(method, "Chart source method"));
        self.source_args = args;
        self
    }

    /// # Panics
    ///
    /// Panics outside 1–86400.
    #[must_use]
    pub fn refresh(mut self, seconds: u32) -> Self {
        assert!(
            (1..=86_400).contains(&seconds),
            "Chart refresh 必須介於 1 到 86400 秒。"
        );
        self.refresh_seconds = seconds;
        self
    }

    /// # Panics
    ///
    /// Panics under 2.
    #[must_use]
    pub fn window(mut self, points: u32) -> Self {
        assert!(points >= 2, "Chart window 至少 2 筆。");
        self.window_size = points;
        self
    }

    /* 外觀 */

    /// # Panics
    ///
    /// Panics on an unknown theme.
    #[must_use]
    pub fn theme(mut self, theme: &str) -> Self {
        assert!(THEMES.contains(&theme), "Chart theme 只接受 {}。", THEMES.join("、"));
        self.theme = theme.to_owned();
        self
    }

    #[must_use]
    pub fn palette(mut self, colors: &[&str]) -> Self {
        self.palette = colors.iter().map(|c| assert_color(c, "Chart palette")).collect();
        self
    }

    /// `fontFamily fontSize textColor gridColor background lineWidth areaOpacity columnRadius
    /// columnGap strokeColor tooltipFill`.
    ///
    /// # Panics
    ///
    /// Panics on an unknown key, a bad colour or a non-numeric size.
    #[must_use]
    pub fn style(mut self, style: &[(&str, Value)]) -> Self {
        const ALLOWED: [&str; 11] = [
            "fontFamily",
            "fontSize",
            "textColor",
            "gridColor",
            "background",
            "lineWidth",
            "areaOpacity",
            "columnRadius",
            "columnGap",
            "strokeColor",
            "tooltipFill",
        ];
        const COLORS: [&str; 5] = ["textColor", "gridColor", "background", "strokeColor", "tooltipFill"];
        for (key, value) in style {
            assert!(ALLOWED.contains(key), "Chart style 不支援 [{key}]。");
            let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            if COLORS.contains(key) {
                let _ = assert_color(&text, &format!("Chart style {key}"));
            } else if *key == "fontFamily" {
                let ok = (1..=120).contains(&text.chars().count())
                    && text.chars().all(|c| c.is_alphanumeric() || " ,'\"-".contains(c));
                assert!(ok, "Chart style fontFamily 含有不合法字元。");
            } else {
                assert!(
                    value.is_number() || text.parse::<f64>().is_ok(),
                    "Chart style {key} 必須是數字。"
                );
            }
            self.style.insert((*key).to_owned(), value.clone());
        }
        self
    }

    /// The chart font, also embedded in PDF exports (`notosans-tc`…).
    ///
    /// # Panics
    ///
    /// Panics on an unknown PDF font.
    #[must_use]
    pub fn font(mut self, family: &str, pdf_font: Option<&str>) -> Self {
        self = self.style(&[("fontFamily", json!(family))]);
        if let Some(pdf_font) = pdf_font {
            assert!(PDF_FONTS.contains(&pdf_font), "Chart PDF 字型未提供 [{pdf_font}]。");
            let key = self.node.key.clone().unwrap_or_else(|| "chart".into());
            let export = self.export.get_or_insert_with(|| {
                json!({ "formats": ["png", "pdf", "csv"], "filename": key })
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
            });
            export.insert("font".into(), json!(pdf_font));
        }
        self
    }

    /* 驅動 */

    /// # Panics
    ///
    /// Panics on an invalid name.
    #[must_use]
    pub fn driver(mut self, name: &str) -> Self {
        self.driver = Some(assert_token(name, "Chart driver"));
        self
    }

    /// The driver (default `amcharts`, PHP `config('cg-components.chart.driver')`).
    #[must_use]
    pub fn driver_name(&self) -> &str {
        self.driver.as_deref().unwrap_or("amcharts")
    }

    /// Driver-specific options, merged recursively.
    #[must_use]
    pub fn driver_options(mut self, driver: &str, options: Value) -> Self {
        let current = self
            .driver_options
            .entry(driver.to_owned())
            .or_insert_with(|| json!({}));
        replace_recursive(current, options);
        self
    }

    /// Native settings merge for the current driver.
    #[must_use]
    pub fn native(self, settings: Value) -> Self {
        let driver = self.driver_name().to_owned();
        self.driver_options(&driver, json!({ "merge": settings }))
    }

    /// amCharts only: native settings by `chart xAxis yAxis yAxis2 cursor legend series.{key}`.
    #[must_use]
    pub fn amchart(self, settings: Value) -> Self {
        self.driver_options("amcharts", json!({ "merge": settings }))
    }

    /// amCharts only: a full `JsonParser` config; the rows fill the `data` ref.
    ///
    /// # Panics
    ///
    /// Panics without a top-level `type`.
    #[must_use]
    pub fn raw_config(mut self, config: Value) -> Self {
        assert!(
            config.get("type").is_some_and(Value::is_string),
            "rawConfig 最上層必須有 \"type\"（例如 XYChart）。"
        );
        self.r#type = "raw".into();
        if self.driver.is_none() {
            self.driver = Some("amcharts".into());
        }
        self.driver_options("amcharts", json!({ "raw": config }))
    }

    /// A front-end hook registered with `registerChartHook` (names only, never code).
    ///
    /// # Panics
    ///
    /// Panics on an invalid name.
    #[must_use]
    pub fn hook(mut self, name: &str) -> Self {
        self.hook = Some(assert_token(name, "Chart hook"));
        self
    }

    /* 甘特圖 */

    /// `durationUnit editable weekends excludeWeekends holidays`.
    ///
    /// # Panics
    ///
    /// Panics on an unknown duration unit.
    #[must_use]
    pub fn gantt_options(mut self, options: Map<String, Value>) -> Self {
        if let Some(unit) = options.get("durationUnit") {
            assert!(
                unit.as_str().is_some_and(|u| DURATION_UNITS.contains(&u)),
                "Gantt durationUnit 不合法。"
            );
        }
        self.gantt.extend(options);
        if let Some(Value::Array(holidays)) = self.gantt.get("holidays").cloned() {
            self.gantt.insert(
                "holidays".into(),
                Value::Array(holidays.iter().map(|d| json!(timestamp(d))).collect()),
            );
        }
        self
    }

    /// # Panics
    ///
    /// Panics on a duplicate id or a link / parent to a missing task.
    #[must_use]
    pub fn tasks(mut self, tasks: Vec<GanttTask>) -> Self {
        self.r#type = "gantt".into();
        for (index, task) in tasks.iter().enumerate() {
            assert!(
                !tasks[..index].iter().any(|other| other.id == task.id),
                "Gantt 任務 id 重複 [{}]。",
                task.id
            );
        }
        for task in &tasks {
            for to in &task.link {
                assert!(
                    tasks.iter().any(|other| &other.id == to),
                    "Gantt 任務 [{}] 連到不存在的 [{to}]。",
                    task.id
                );
            }
            if let Some(parent) = &task.parent {
                assert!(
                    tasks.iter().any(|other| &other.id == parent),
                    "Gantt 任務 [{}] 的 parent 不存在。",
                    task.id
                );
            }
        }
        self.tasks = tasks;
        self
    }

    /* 輸出 */

    /// The `data-chart` spec (PHP `spec()`: nulls dropped).
    #[must_use]
    pub fn spec(&self) -> Value {
        let mut spec = Map::new();
        spec.insert("type".into(), json!(self.r#type));
        spec.insert("label".into(), json!(self.label));
        insert_some(
            &mut spec,
            "categoryField",
            self.category_field.as_ref().map(|f| json!(f)),
        );
        insert_some(&mut spec, "dateField", self.date_field.as_ref().map(|f| json!(f)));
        spec.insert(
            "series".into(),
            Value::Array(self.series.iter().map(ChartSeries::to_value).collect()),
        );
        if self.axes.iter().any(Option::is_some) {
            spec.insert(
                "axes".into(),
                json!({ "y1": self.axes[0].clone(), "y2": self.axes[1].clone() }),
            );
        }
        if self.date_field.is_some() {
            insert_some(&mut spec, "time", self.time.clone().map(Value::Object));
        }
        spec.insert("cursor".into(), json!(self.cursor));
        spec.insert("emptyCursor".into(), json!(self.empty_cursor));
        spec.insert("zoom".into(), self.zoom.clone());
        insert_some(&mut spec, "sync", self.sync.as_ref().map(|s| json!(s)));
        insert_some(&mut spec, "syncCall", self.sync_call.as_ref().map(|s| json!(s)));
        if self.scrollbar.0 || self.scrollbar.1 {
            spec.insert(
                "scrollbar".into(),
                json!({ "x": self.scrollbar.0, "y": self.scrollbar.1 }),
            );
        }
        spec.insert("legend".into(), json!(self.legend));
        insert_some(
            &mut spec,
            "legendValues",
            (self.legend && self.legend_values).then_some(json!(true)),
        );
        insert_some(&mut spec, "export", self.export.clone().map(Value::Object));
        insert_some(
            &mut spec,
            "refresh",
            (self.refresh_seconds > 0).then(|| json!(self.refresh_seconds)),
        );
        insert_some(
            &mut spec,
            "window",
            (self.window_size > 0).then(|| json!(self.window_size)),
        );
        insert_some(&mut spec, "source", self.source.as_ref().map(|s| json!(s)));
        insert_some(
            &mut spec,
            "sourceArgs",
            (!self.source_args.is_empty()).then(|| Value::Object(self.source_args.clone())),
        );
        spec.insert("theme".into(), json!(self.theme));
        insert_some(
            &mut spec,
            "palette",
            (!self.palette.is_empty()).then(|| json!(self.palette)),
        );
        insert_some(
            &mut spec,
            "style",
            (!self.style.is_empty()).then(|| Value::Object(self.style.clone())),
        );
        insert_some(&mut spec, "hook", self.hook.as_ref().map(|h| json!(h)));
        spec.insert("driver".into(), json!(self.driver_name()));
        insert_some(&mut spec, "driverOptions", self.driver_options_for_spec());
        insert_some(&mut spec, "marks", (!self.marks.is_empty()).then(|| json!(self.marks)));
        insert_some(&mut spec, "numberFormat", self.number_format.as_ref().map(|f| json!(f)));
        if self.r#type == "gantt" {
            spec.insert("gantt".into(), self.gantt_spec());
        }
        spec.insert("locale".into(), json!(self.locale));
        Value::Object(spec)
    }

    /// The driver's defaults (PHP `config('cg-components.chart.driver_options')`) under the
    /// chart's own options.
    fn driver_options_for_spec(&self) -> Option<Value> {
        let mut options = self.driver_options.clone();
        let name = self.driver_name();
        if name == "amcharts" {
            let mut defaults = amcharts_defaults();
            if let Some(own) = options.get(name) {
                replace_recursive(&mut defaults, own.clone());
            }
            options.insert(name.to_owned(), defaults);
        }
        (!options.is_empty()).then_some(Value::Object(options))
    }

    /// The rows with date fields as milliseconds.
    #[must_use]
    pub fn resolved_rows(&self) -> Vec<Value> {
        self.rows
            .iter()
            .map(|row| {
                let mut row = row.clone();
                if let (Some(field), Some(map)) = (&self.date_field, row.as_object_mut())
                    && let Some(value) = map.get(field)
                {
                    let millis = timestamp(value);
                    map.insert(field.clone(), json!(millis));
                }
                row
            })
            .collect()
    }

    fn gantt_spec(&self) -> Value {
        let mut categories = Vec::new();
        let mut items = Vec::new();
        for task in &self.tasks {
            let mut category = Map::new();
            category.insert("id".into(), json!(task.id));
            category.insert("name".into(), json!(task.name));
            insert_some(&mut category, "parentId", task.parent.as_ref().map(|p| json!(p)));
            insert_some(&mut category, "color", task.color.as_ref().map(|c| json!(c)));
            categories.push(Value::Object(category));

            let mut item = Map::new();
            item.insert("id".into(), json!(task.id));
            item.insert("start".into(), json!(timestamp(&task.start)));
            item.insert("duration".into(), json!(task.duration));
            item.insert("progress".into(), number((task.progress / 100.0).clamp(0.0, 1.0)));
            insert_some(&mut item, "linkTo", (!task.link.is_empty()).then(|| json!(task.link)));
            items.push(Value::Object(item));
        }
        json!({ "options": self.gantt, "categories": categories, "items": items })
    }

    /// PHP `assertConsistent()`.
    ///
    /// # Errors
    ///
    /// The PHP version's message for the broken rule.
    pub fn validate(&self) -> Result<(), String> {
        if self.driver_name() == "amcharts" {
            let renderer = self
                .driver_options
                .get("amcharts")
                .and_then(|o| o.get("renderer"))
                .and_then(Value::as_str)
                .unwrap_or("canvas");
            if !RENDERERS.contains(&renderer) {
                return Err(format!(
                    "amcharts 的 renderer 只接受 canvas 或 svg（收到 [{renderer}]）。"
                ));
            }
            if self.r#type == "raw"
                && self
                    .driver_options
                    .get("amcharts")
                    .and_then(|o| o.get("raw"))
                    .is_none_or(|raw| raw.as_object().is_none_or(Map::is_empty))
            {
                return Err("amcharts 的 raw 圖表需要 driverOptions.amcharts.raw（請用 rawConfig()）。".into());
            }
        } else if self.driver_name() != "chartjs" {
            return Err(format!(
                "Chart driver [{}] 未註冊（已註冊：amcharts、chartjs）。",
                self.driver_name()
            ));
        }

        let pie = matches!(self.r#type.as_str(), "pie" | "donut");
        if self.r#type == "gantt" {
            return if self.tasks.is_empty() {
                Err("Gantt 至少需要一個任務（tasks()）。".into())
            } else {
                Ok(())
            };
        }
        if self.r#type == "raw" {
            return Ok(());
        }
        if self.series.is_empty() {
            return Err("Chart 至少需要一條 ChartSeries。".into());
        }
        if pie && self.category_field.is_none() {
            return Err("Pie／Donut 需要 categoryField()。".into());
        }
        if !pie && self.category_field.is_none() && self.date_field.is_none() {
            return Err("XY 圖表需要 categoryField() 或 dateField()。".into());
        }
        let uses_y2 = self.series.iter().any(|s| s.axis == 2);
        if self.r#type == "bar" && self.date_field.is_some() {
            return Err("橫向 bar 不支援時間軸，請改用 column。".into());
        }
        if self.r#type == "bar" && uses_y2 {
            return Err("橫向 bar 不支援 Y2 軸。".into());
        }
        for mark in &self.marks {
            let kind = mark["kind"].as_str().unwrap_or_default();
            if matches!(kind, "date" | "period") && self.date_field.is_none() {
                return Err("markDate／markPeriod 需要先設定 dateField()。".into());
            }
            if mark.get("axis").and_then(Value::as_u64) == Some(2) && !uses_y2 {
                return Err("mark 指定 Y2 軸，但沒有任何序列使用 Y2。".into());
            }
            if pie {
                return Err("Pie／Donut 不支援 mark。".into());
            }
        }
        if self.refresh_seconds > 0 && self.source.is_none() {
            return Err("Chart refresh() 需要 source()。".into());
        }
        if self.sync_call.is_some() && self.source.is_none() {
            return Err("Chart syncZoom() 的 Linker call 需要先掛載 linker／stateless 並設定 source()。".into());
        }
        if self.source.is_some() && !self.node.has_linker() {
            return Err("Chart source() 需要先呼叫 linker() 或 stateless() 掛載 Linker。".into());
        }
        Ok(())
    }

    /// Same rule as the front end's `hasData()`: a row with a numeric value in some series.
    fn rows_have_data(&self, rows: &[Value]) -> bool {
        if rows.is_empty() {
            return false;
        }
        if self.series.is_empty() {
            return true;
        }
        rows.iter().any(|row| {
            self.series.iter().any(|series| match row.get(&series.key) {
                Some(Value::Number(_)) => true,
                Some(Value::String(text)) => !text.is_empty() && text.trim().parse::<f64>().is_ok(),
                _ => false,
            })
        })
    }

    fn dom_id(&self) -> String {
        let seed = self.node.key.clone().unwrap_or_else(|| "instance".into());
        let hash = format!("{:032x}", xxhash_rust::xxh3::xxh3_128(seed.as_bytes()));
        format!("cg-chart-{}", &hash[..12])
    }
}

impl Component for Chart {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    /// # Panics
    ///
    /// Panics when [`validate`](Chart::validate) fails, as the PHP view throws.
    #[allow(clippy::too_many_lines)]
    fn write_markup(&self, html: &mut String) {
        if let Err(message) = self.validate() {
            panic!("{message}");
        }
        let spec = self.spec();
        let rows = if self.r#type == "gantt" {
            Vec::new()
        } else {
            self.resolved_rows()
        };
        let shows_empty = !matches!(self.r#type.as_str(), "gantt" | "raw");
        let empty_hidden = !shows_empty || self.source.is_some() || self.rows_have_data(&rows);
        let ranges: Vec<String> = self
            .time
            .as_ref()
            .and_then(|t| t.get("ranges"))
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let granularity: Vec<String> = self
            .time
            .as_ref()
            .and_then(|t| t.get("granularity"))
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let formats: Vec<String> = self
            .export
            .as_ref()
            .and_then(|e| e.get("formats"))
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let can_refresh = self.source.is_some();
        let mut css_vars = String::new();
        for (key, variable) in [
            ("background", "--cg-chart-background"),
            ("textColor", "--cg-chart-text"),
        ] {
            if let Some(value) = self.style.get(key) {
                let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
                if !css_vars.is_empty() {
                    css_vars.push(';');
                }
                let _ = write!(css_vars, "{variable}:{value}");
            }
        }

        let mut attributes = self.node.attributes.clone();
        for name in [
            "id",
            "data-component",
            "data-chart",
            "data-chart-source",
            "data-chart-source-args",
            "role",
            "aria-label",
            "style",
        ] {
            attributes.remove(name);
        }
        html.push_str("<section");
        html.push_str(&attributes.render(&["cg-chart", &format!("cg-chart--{}", self.r#type)]));
        let _ = write!(
            html,
            " id=\"{}\" data-component=\"chart\" data-chart=\"{}\"",
            self.dom_id(),
            escape(&crate::php::json_encode(&spec))
        );
        if let Some(source) = &self.source {
            let _ = write!(html, " data-chart-source=\"{}\"", escape(source));
        }
        if !self.source_args.is_empty() {
            let _ = write!(
                html,
                " data-chart-source-args=\"{}\"",
                escape(&crate::php::json_encode(&Value::Object(self.source_args.clone())))
            );
        }
        let _ = write!(
            html,
            " role=\"figure\" aria-label=\"{}\" style=\"--cg-chart-height: {};{}\"",
            escape(&self.label),
            escape(&self.height),
            escape(&css_vars)
        );
        html.push_str(&self.node.interaction_html());
        html.push('>');

        if let Some(title) = &self.title {
            let _ = write!(
                html,
                "<header class=\"cg-chart__header\"><h3 class=\"cg-chart__title\">{}</h3>",
                escape(title)
            );
            if let Some(subtitle) = &self.subtitle {
                let _ = write!(html, "<p class=\"cg-chart__subtitle\">{}</p>", escape(subtitle));
            }
            html.push_str("</header>");
        }

        if !ranges.is_empty() || !granularity.is_empty() || !formats.is_empty() || can_refresh {
            html.push_str("<div class=\"cg-chart__toolbar\" role=\"toolbar\" aria-label=\"Chart tools\">");
            if !ranges.is_empty() {
                html.push_str("<div class=\"cg-chart__group\" role=\"group\" aria-label=\"Time range\">");
                for range in &ranges {
                    let _ = write!(
                        html,
                        "<button type=\"button\" class=\"cg-chart__button\" data-chart-range=\"{}\">{}</button>",
                        escape(range),
                        if range == "all" { "All" } else { range }
                    );
                }
                html.push_str("</div>");
            }
            if !granularity.is_empty() {
                html.push_str(
                    "<label class=\"cg-chart__group\"><span class=\"cg-chart__hint\">Interval</span>\
                     <select class=\"cg-chart__select\" data-chart-granularity><option value=\"\">Auto</option>",
                );
                for unit in &granularity {
                    let _ = write!(html, "<option value=\"{0}\">{0}</option>", escape(unit));
                }
                html.push_str("</select></label>");
            }
            html.push_str("<div class=\"cg-chart__group cg-chart__group--end\">");
            if !matches!(self.r#type.as_str(), "pie" | "donut" | "gantt" | "raw") {
                html.push_str(
                    "<button type=\"button\" class=\"cg-chart__button\" data-chart-reset>Reset zoom</button>",
                );
            }
            if can_refresh {
                html.push_str("<button type=\"button\" class=\"cg-chart__button\" data-chart-reload>Refresh</button>");
            }
            if !formats.is_empty() {
                html.push_str(
                    "<details class=\"cg-chart__menu\"><summary class=\"cg-chart__button\">Export</summary>\
                     <div class=\"cg-chart__menu-list\" role=\"menu\">",
                );
                for format in &formats {
                    let label = if format == "html" {
                        "HTML（互動）".to_owned()
                    } else {
                        format.to_uppercase()
                    };
                    let _ = write!(
                        html,
                        "<button type=\"button\" role=\"menuitem\" class=\"cg-chart__menu-item\" data-chart-export=\"{}\">{}</button>",
                        escape(format),
                        escape(&label)
                    );
                }
                html.push_str("</div></details>");
            }
            html.push_str("</div></div>");
        }

        html.push_str("<div class=\"cg-chart__stage\"><div class=\"cg-chart__canvas\" data-chart-canvas></div>");
        if shows_empty {
            html.push_str("<div class=\"cg-chart__empty\" data-chart-empty role=\"status\"");
            if empty_hidden {
                html.push_str(" hidden");
            }
            let _ = write!(
                html,
                "><strong>{}</strong>",
                escape(self.empty_text.as_deref().unwrap_or(&self.no_data))
            );
            if let Some(hint) = &self.empty_hint {
                let _ = write!(html, "<span>{}</span>", escape(hint));
            }
            html.push_str("</div>");
        }
        html.push_str("</div>");
        if matches!(self.cursor.as_str(), "segment" | "multi") {
            html.push_str("<div class=\"cg-chart__readout\" data-chart-readout aria-live=\"polite\"></div>");
        }
        html.push_str("<div class=\"cg-chart__status\" data-chart-status role=\"status\" hidden></div>");
        html.push_str("<script type=\"application/json\" data-chart-data>");
        html.push_str(&script_json(&Value::Array(rows)));
        html.push_str("</script></section>");
    }
}

/// JSON for `<script type="application/json">`, as PHP's `JSON_HEX_TAG | JSON_HEX_AMP |
/// JSON_HEX_APOS | JSON_HEX_QUOT`: `< > & ' "` inside strings become `\u003C`…, `/` becomes `\/`.
#[must_use]
pub fn script_json(value: &Value) -> String {
    let mut out = String::new();
    write_script_json(value, &mut out);
    out
}

fn write_script_json(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => {
            let encoded = serde_json::to_string(text).unwrap_or_default();
            let inner = &encoded[1..encoded.len() - 1];
            out.push('"');
            out.push_str(
                &inner
                    .replace("\\\"", "\\u0022")
                    .replace('<', "\\u003C")
                    .replace('>', "\\u003E")
                    .replace('&', "\\u0026")
                    .replace('\'', "\\u0027")
                    .replace('/', "\\/"),
            );
            out.push('"');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_script_json(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            for (index, (key, item)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_script_json(&Value::String(key.clone()), out);
                out.push(':');
                write_script_json(item, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// `config('cg-components.chart.driver_options.amcharts')` with its `.env` defaults.
fn amcharts_defaults() -> Value {
    let flag = |name: &str| {
        std::env::var(name)
            .ok()
            .is_none_or(|value| !matches!(value.as_str(), "" | "0" | "false"))
    };
    let renderer = std::env::var("CG_CHART_AMCHARTS_RENDERER").unwrap_or_else(|_| "svg".into());
    json!({
        "zoomOutButton": flag("CG_CHART_AMCHARTS_ZOOM_OUT_BUTTON"),
        "xAxisTooltip": flag("CG_CHART_AMCHARTS_X_AXIS_TOOLTIP"),
        "yAxisTooltip": flag("CG_CHART_AMCHARTS_Y_AXIS_TOOLTIP"),
        "renderer": renderer,
    })
}

/// PHP `array_replace_recursive`.
fn replace_recursive(target: &mut Value, source: Value) {
    match (target, source) {
        (Value::Object(target), Value::Object(source)) => {
            for (key, value) in source {
                match target.get_mut(&key) {
                    Some(existing) if existing.is_object() && value.is_object() => replace_recursive(existing, value),
                    _ => {
                        target.insert(key, value);
                    }
                }
            }
        }
        (target, source) => *target = source,
    }
}

/// A date as Unix milliseconds: numbers pass through, strings parse in the app timezone.
///
/// # Panics
///
/// Panics when the value can't be parsed (PHP throws `Chart 日期值無法解析。`).
#[must_use]
pub fn timestamp(value: &Value) -> i64 {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|f| f as i64))
            .unwrap_or_default(),
        Value::String(text) if !text.trim().is_empty() => {
            if text.bytes().all(|b| b.is_ascii_digit()) {
                return text.parse().unwrap_or_default();
            }
            crate::php::parse_moment(text)
                .map(|moment| moment.timestamp().as_millisecond())
                .unwrap_or_else(|| panic!("Chart 日期值無法解析。"))
        }
        _ => panic!("Chart 日期值無法解析。"),
    }
}

/// PHP `Chart::assertColor`.
///
/// # Panics
///
/// Panics unless `#hex` (3–8) or `rgb()` / `rgba()`.
#[must_use]
pub fn assert_color(color: &str, what: &str) -> String {
    assert!(is_color(color), "{what} 必須是 #hex 或 rgb()/rgba() 色彩 [{color}]。");
    color.to_owned()
}

fn is_color(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        return (3..=8).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    let inner = color
        .strip_prefix("rgba(")
        .or_else(|| color.strip_prefix("rgb("))
        .and_then(|rest| rest.strip_suffix(')'));
    let Some(inner) = inner else {
        return false;
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let channel = |part: &str| (1..=3).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
    match parts.as_slice() {
        [r, g, b] => channel(r) && channel(g) && channel(b),
        [r, g, b, a] => {
            let alpha = *a == "0"
                || *a == "1"
                || a.trim_start_matches('0')
                    .strip_prefix('.')
                    .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|d| d.is_ascii_digit()));
            channel(r) && channel(g) && channel(b) && alpha
        }
        _ => false,
    }
}

fn is_field(field: &str) -> bool {
    let mut chars = field.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn assert_field(field: &str) -> String {
    assert!(is_field(field), "Chart 資料欄位名稱不合法 [{field}]。");
    field.to_owned()
}

fn is_token(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn assert_token(value: &str, what: &str) -> String {
    assert!(is_token(value), "{what} 不合法 [{value}]。");
    value.to_owned()
}

fn mark_axis(axis: u8) -> u8 {
    assert!(matches!(axis, 1 | 2), "Chart mark axis 只能是 1 或 2。");
    axis
}

/// `[^A-Za-z0-9_.-]+` → `-`.
fn safe_filename(name: &str) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    out
}

/// A whole float as a JSON integer (PHP keeps `int` arguments as ints).
fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn insert_some(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        map.insert(key.to_owned(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert!(is_color("#2563eb"));
        assert!(is_color("rgba(0, 0, 0, .5)"));
        assert!(is_color("rgb(1,2,3)"));
        assert!(!is_color("red"));
        assert!(!is_color("rgba(0,0,0,2)"));
    }

    #[test]
    fn script_json_escapes_like_php() {
        let value = json!([{ "a": "<b>&'\"/" }]);
        assert_eq!(
            script_json(&value),
            "[{\"a\":\"\\u003Cb\\u003E\\u0026\\u0027\\u0022\\/\"}]"
        );
    }

    #[test]
    fn dom_id_matches_php_xxh128() {
        // PHP: 'cg-chart-'.substr(hash('xxh128', 'sales'), 0, 12)
        let chart = Chart::new("sales");
        assert!(chart.dom_id().starts_with("cg-chart-"));
        assert_eq!(chart.dom_id().len(), "cg-chart-".len() + 12);
    }

    #[test]
    fn spec_drops_nulls_and_merges_driver_defaults() {
        let chart = Chart::new("bars")
            .bar()
            .category_field("city")
            .series([ChartSeries::new("sales", "銷量").labels()])
            .cursor("horizontal");
        let spec = chart.spec();
        assert_eq!(spec["type"], "bar");
        assert!(spec.get("dateField").is_none());
        assert_eq!(spec["series"][0]["labels"]["minGap"], 36);
        assert_eq!(spec["driverOptions"]["amcharts"]["renderer"], "svg");
        assert!(chart.validate().is_ok());
    }

    #[test]
    fn bar_rejects_time_axis() {
        let chart = Chart::new("x").bar().date_field("d").series([ChartSeries::field("v")]);
        assert_eq!(chart.validate().unwrap_err(), "橫向 bar 不支援時間軸，請改用 column。");
    }
}
