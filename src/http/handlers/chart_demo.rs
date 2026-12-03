//! PHP `routes/web.php` `/chart-demo` and `resources/views/test/chart.blade.php`: the Chart
//! component demo (amCharts 5 and Chart.js). Development only, as in PHP.

use cg_component::{Chart, ChartSeries, Component, GanttTask};
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::{ToSpan, ZonedDateTime};
use laravel::view::{Html, View};
use serde_json::{Value, json};

use crate::lang;

/// `Y-m-d` of `moment`.
fn date(moment: &ZonedDateTime) -> String {
    moment.strftime("%Y-%m-%d").to_string()
}

fn days_ago(today: &ZonedDateTime, days: i64) -> ZonedDateTime {
    today.saturating_sub(days.days())
}

/// 180 days of deterministic revenue / orders / margin, ending today.
fn rows(today: &ZonedDateTime) -> Vec<Value> {
    (0..180i64)
        .map(|i| {
            let x = i as f64;
            json!({
                "date": date(&days_ago(today, 179 - i)),
                "revenue": cg_component::php::round(1000.0 + 300.0 * (x / 9.0).sin() + x * 4.0 + ((i * 37) % 90) as f64, 2),
                "orders": 40 + (i * 13) % 25 + i / 6,
                "margin": cg_component::php::round(0.22 + 0.06 * (x / 14.0).cos(), 3),
            })
        })
        .collect()
}

pub async fn index(session: Session) -> laravel::Result<View> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;

    let locale = lang::locale(&session);
    let no_data = lang::trans(&locale, "No data", &[]);
    let make = |name: &str| Chart::new(name).locale(&locale).no_data_label(no_data.clone());

    let now = cg_component::php::now();
    let today = now.start_of_day().unwrap_or_else(|_| now.clone());
    let rows = rows(&today);
    let monday = days_ago(&today, i64::from(today.weekday().to_monday_zero_offset()));
    let week_day = |days: i64| date(&monday.saturating_add(days.days()));
    let cities = || {
        vec![
            json!({ "city": "台北", "sales": 120 }),
            json!({ "city": "台中", "sales": 86 }),
            json!({ "city": "高雄", "sales": 64 }),
        ]
    };

    let charts: Vec<(&str, Html)> = vec![
        (
            "sales",
            make("sales")
                .line()
                .date_field("date")
                .time(&["1M", "3M", "6M", "all"], &["day", "week", "month"])
                .series([
                    ChartSeries::new("revenue", "營收")
                        .color("#2563eb")
                        .labels_with(-40, "badge", 44, None),
                    ChartSeries::new("orders", "訂單數").r#type("column").color("#f59e0b").y2(),
                ])
                .axis(1, Some("營收 (NT$)"), Some(0.0), None, Some("#,###"), false)
                .axis(2, Some("訂單數"), None, None, None, false)
                .cursor("multi")
                .sync_zoom("dash", None)
                .scrollbar(true, false)
                .exportable(
                    Some(&["png", "jpg", "svg", "pdf", "csv", "json", "xlsx", "print", "html"]),
                    Some("sales"),
                )
                .font("Noto Sans TC", Some("notosans-tc"))
                .data(rows.clone())
                .height("420px")
                .render(),
        ),
        (
            "margin",
            make("margin")
                .area()
                .date_field("date")
                .series([ChartSeries::new("margin", "毛利率").smooth().color("#16a34a")])
                .axis(1, None, None, None, Some("0.0%"), false)
                .cursor("vertical")
                .sync_zoom("dash", None)
                .data(rows.clone())
                .height("240px")
                .render(),
        ),
        (
            "share",
            make("share")
                .donut()
                .renderer("svg")
                .category_field("channel")
                .series([ChartSeries::new("value", "佔比")])
                .exportable(Some(&["png", "csv"]), None)
                .data(vec![
                    json!({ "channel": "官網", "value": 52 }),
                    json!({ "channel": "門市", "value": 31 }),
                    json!({ "channel": "批發", "value": 17 }),
                ])
                .height("320px")
                .render(),
        ),
        (
            "bars",
            make("bars")
                .bar()
                .category_field("city")
                .series([ChartSeries::new("sales", "銷量").labels()])
                .cursor("horizontal")
                .theme("dark")
                .style(&[("background", json!("#0f172a")), ("textColor", json!("#e2e8f0"))])
                .data(cities())
                .height("320px")
                .render(),
        ),
        (
            "plan",
            Chart::gantt("plan")
                .locale(&locale)
                .tasks(vec![
                    GanttTask::new("design", "設計", week_day(0))
                        .duration(4.0)
                        .progress(100.0)
                        .link(["dev"]),
                    GanttTask::new("dev", "開發", week_day(4))
                        .duration(8.0)
                        .progress(40.0)
                        .link(["qa"]),
                    GanttTask::new("qa", "測試", week_day(14)).duration(3.0),
                ])
                .height("360px")
                .render(),
        ),
        (
            "native",
            make("native")
                .raw_config(json!({
                    "type": "XYChart",
                    "settings": { "layout": "vertical" },
                    "properties": { "xAxes": ["#axis-0"], "yAxes": ["#axis-1"], "series": ["#series-0"] },
                    "refs": [
                        { "data": [] },
                        { "axis-0": { "type": "CategoryAxis", "settings": { "categoryField": "city", "renderer": { "type": "AxisRendererX" } }, "properties": { "data": "#data" } } },
                        { "axis-1": { "type": "ValueAxis", "settings": { "renderer": { "type": "AxisRendererY" } } } },
                        { "series-0": { "type": "ColumnSeries", "settings": { "xAxis": "#axis-0", "yAxis": "#axis-1", "categoryXField": "city", "valueYField": "sales" }, "properties": { "data": "#data" } } },
                    ],
                }))
                .exportable(Some(&["png"]), None)
                .data(cities())
                .height("280px")
                .render(),
        ),
        (
            "empty-default",
            make("empty-default")
                .title("預設無資料", None)
                .column()
                .category_field("m")
                .series_named(&[("v", "訂單")])
                .height("220px")
                .render(),
        ),
        (
            "empty-cursor-on",
            make("empty-cursor-on")
                .title("無資料仍顯示游標", None)
                .column()
                .category_field("m")
                .series_named(&[("v", "訂單")])
                .cursor_when_empty(true)
                .height("220px")
                .render(),
        ),
        (
            "empty-custom",
            make("empty-custom")
                .title("自訂無資料", None)
                .donut()
                .category_field("m")
                .series_named(&[("v", "訂單")])
                .data(Vec::new())
                .empty_text("本月沒有訂單", Some("換個日期範圍試試"))
                .height("220px")
                .render(),
        ),
        (
            "marks",
            make("marks")
                .title("標記範例", Some("目標線、正常區間、事件日期、活動期間"))
                .line()
                .date_field("date")
                .series_named(&[("revenue", "營收")])
                .data(rows.clone())
                .number_format("#,###")
                .mark_band(1000.0, 1400.0, Some("正常範圍"), Some("#16a34a"))
                .mark_line(1600.0, Some("目標"), Some("#dc2626"))
                .mark_date(
                    json!(now.saturating_sub(100.days()).timestamp().as_millisecond()),
                    Some("改版"),
                    Some("#7c3aed"),
                )
                .mark_period(
                    json!(now.saturating_sub(60.days()).timestamp().as_millisecond()),
                    json!(now.saturating_sub(45.days()).timestamp().as_millisecond()),
                    Some("促銷"),
                    Some("#f59e0b"),
                )
                .height("360px")
                .render(),
        ),
        (
            "driver-chartjs",
            make("driver-chartjs")
                .driver("chartjs")
                .title("Chart.js 驅動", Some("同一份規格"))
                .line()
                .date_field("date")
                .series_named(&[("revenue", "營收")])
                .data(rows.clone())
                .number_format("#,###")
                .exportable(Some(&["png", "csv"]), Some("chartjs-demo"))
                .height("320px")
                .render(),
        ),
        (
            "driver-chartjs-degrade",
            make("driver-chartjs-degrade")
                .driver("chartjs")
                .title("降級示範", Some("Y2／pdf／scrollbar 不支援"))
                .column()
                .category_field("m")
                .series([
                    ChartSeries::new("v", "訂單"),
                    ChartSeries::new("w", "退貨").y2().r#type("line"),
                ])
                .data(vec![
                    json!({ "m": "1月", "v": 12, "w": 2 }),
                    json!({ "m": "2月", "v": 18, "w": 4 }),
                    json!({ "m": "3月", "v": 9, "w": 1 }),
                ])
                .exportable(Some(&["png", "pdf"]), None)
                .scrollbar(true, false)
                .height("320px")
                .render(),
        ),
    ];

    let mut page = view("pages.chart-demo", data! { hide_menu => true });
    for (name, html) in charts {
        page = page.with_html(name.replace('-', "_"), html);
    }
    Ok(page)
}
