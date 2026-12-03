//! PHP `App\Demo\TableDemo`: the Table's advanced features on in-memory records. Two independent
//! tables share the page; their query strings never interfere.

use cg_component::table::{Column, ColumnGroup, Filter, Group, SortDirection, Summarizer, Table, TableRequest};
use cg_component::{Badge, Breakpoint, CellAlign, Color, Component, Content, Gap, MaxHeight, Stack, escape};
use laravel::time::Span;
use laravel::view::Html;
use serde_json::{Map, Value, json};

use crate::support;

/// The page itself: the full URL the tables build their links from.
pub const PATH: &str = "/table-demo";

/// The demo page's static part (PHP `TableDemo::make`).
pub fn make(request: &TableRequest) -> Html {
    Stack::new()
        .push(heading("訂單明細"))
        .push(orders_table(request.clone()))
        .push(heading("方案比較（轉置）"))
        .push(plans_table(request.clone()))
        .gap(Gap::Lg)
        .render()
}

/// PHP `Heading::make($text)->level(2)` (the Heading component isn't ported yet).
fn heading(text: &str) -> Html {
    Html::raw(format!(
        "<header class=\"cg-heading-group\" data-component=\"heading-group\"><h2 class=\"cg-heading cg-heading--xl\" data-component=\"heading\">{}</h2></header>",
        escape(text)
    ))
}

#[must_use]
pub fn orders_table(request: TableRequest) -> Table {
    Table::new([
        Column::new("number", "單號")
            .searchable()
            .sortable()
            .copyable("複製")
            .wrap(false)
            .into(),
        Column::new("customer", "客戶").searchable().sortable().into(),
        Column::new("region", "地區")
            .toggleable(false)
            .visible_from(Some(Breakpoint::Md))
            .into(),
        Column::new("status", "狀態")
            .badge([
                ("已付款", Color::Success),
                ("待付款", Color::Warning),
                ("已退款", Color::Danger),
            ])
            .into(),
        ColumnGroup::new(
            "金額",
            [
                Column::new("price", "單價").numeric(0).align(CellAlign::End).sortable(),
                Column::new("qty", "數量")
                    .align(CellAlign::End)
                    .sortable()
                    .summarize([Summarizer::sum()]),
                Column::new("subtotal", "小計")
                    .formula("=price * qty")
                    .numeric(0)
                    .align(CellAlign::End)
                    .sortable()
                    .summarize([
                        Summarizer::sum().label("本頁").page(),
                        Summarizer::sum(),
                        Summarizer::formula("=ROUND(SUM(subtotal) * 1.05, 0)", "含稅"),
                    ]),
                Column::new("discount", "折扣後")
                    .formula("=IF(qty >= 10, subtotal * 0.9, subtotal)")
                    .numeric(0)
                    .align(CellAlign::End),
            ],
        )
        .key("amount")
        .into(),
        Column::new("paid", "已確認")
            .boolean("是", "否")
            .align(CellAlign::Center)
            .into(),
        Column::new("created_at", "建立時間")
            .date_time()
            .sortable()
            .toggleable(true)
            .into(),
        Column::new("note", "備註").collapsible().placeholder("—").into(),
        Column::new("address", "收件地址").collapsible().into(),
    ])
    .records(orders())
    .row_key("number")
    .query_string_identifier("orders")
    .caption("訂單（記憶體資料源）")
    .filters([
        Filter::select("status", "狀態")
            .options([("已付款", "已付款"), ("待付款", "待付款"), ("已退款", "已退款")])
            .multiple(true),
        Filter::select("region", "地區").options([("北區", "北區"), ("中區", "中區"), ("南區", "南區")]),
        Filter::ternary("paid", "已確認"),
        Filter::date("created_at", "建立日期")
            .range("-30d")
            .presets([("-7d", "最近 7 天"), ("-30d", "最近 30 天")]),
    ])
    .groups([
        Group::new("region", "地區").collapsible(true, false),
        Group::new("status", "狀態"),
    ])
    .default_sort("number", SortDirection::Asc)
    .paginate(8, &[8, 16, 50])
    .reorderable_columns()
    .sticky_header()
    .sticky_footer()
    .max_height(Some(MaxHeight::Lg))
    .stack_on(Some(Breakpoint::Md))
    .striped()
    .detail(
        |order| {
            let owner = order["owner"].as_str().unwrap_or_default();
            Some(Content::Html(Html::raw(format!(
                "<p class=\"text-sm text-slate-500\">建立者：{}</p>",
                escape(owner)
            ))))
        },
        "詳細資料",
    )
    .request(request)
}

/// The Linker version: the same table, but sort, filters and pages call the Linker method
/// `navigate` and the server redraws it (see `crate::linker::table_demo`). `query` is the table
/// state's query string (untrusted); the table only accepts declared sorts, filter values and
/// page sizes.
#[must_use]
pub fn linker_table(mode: &str, query: &str) -> Table {
    orders_table(TableRequest::with_query_string(PATH, query))
        .query_string_identifier(mode)
        .caption(if mode == "stateful" {
            "訂單（Stateful Linker）"
        } else {
            "訂單（Stateless Linker）"
        })
        .linker_navigation("navigate", Map::new())
}

#[must_use]
pub fn plans_table(request: TableRequest) -> Table {
    Table::new([
        Column::new("price", "月費")
            .money("TWD", 0)
            .summarize([Summarizer::average().label("平均")])
            .into(),
        Column::new("seats", "席位").numeric(0).into(),
        Column::new("storage", "儲存空間").suffix(" GB").into(),
        Column::new("per_seat", "每席成本")
            .formula("=ROUND(price / seats, 1)")
            .into(),
        Column::new("sso", "SSO").boolean("是", "否").into(),
        Column::new("support", "支援")
            .format_state_using(|state, _| {
                Some(Content::Html(
                    Badge::new(state.as_str().unwrap_or_default())
                        .color(Color::Info)
                        .render(),
                ))
            })
            .into(),
    ])
    .records(vec![
        json!({"name": "入門", "price": 290, "seats": 3, "storage": 50, "sso": false, "support": "Email"}),
        json!({"name": "團隊", "price": 990, "seats": 10, "storage": 500, "sso": true, "support": "工作日"}),
        json!({"name": "企業", "price": 4990, "seats": 100, "storage": 5000, "sso": true, "support": "24/7"}),
    ])
    .row_key("name")
    .query_string_identifier("plans")
    .transpose()
    .record_title("name")
    .caption("方案比較")
    .request(request)
}

/// 30 orders dated relative to today, so the 最近 7 天 period always falls inside `range('-30d')`.
#[must_use]
pub fn orders() -> Vec<Value> {
    let customers = ["王小明", "陳美玲", "林志豪", "張雅婷", "李建宏", "黃怡君"];
    let regions = ["北區", "中區", "南區"];
    let statuses = ["已付款", "待付款", "已付款", "已退款", "已付款"];
    let prices = [120, 450, 980, 60, 1500];
    let owners = ["Ada", "Bob", "Cyd"];
    let today = support::now().date();

    (1..=30_usize)
        .map(|i| {
            let back = i64::try_from((i * 7) % 30).unwrap_or_default();
            let day = today.checked_sub(Span::new().days(back)).unwrap_or(today);
            json!({
                "number": format!("SO-{:04}", 1000 + i),
                "customer": customers[i % 6],
                "region": regions[i % 3],
                "status": statuses[i % 5],
                "price": prices[i % 5],
                "qty": (i * 7) % 15 + 1,
                "paid": statuses[i % 5] == "已付款",
                "created_at": format!("{day} {:02}:30:00", 8 + i % 10),
                "note": if i % 4 == 0 { Value::from("需要發票") } else { Value::Null },
                "address": format!("{}某路 {i} 號", regions[i % 3]),
                "owner": owners[i % 3],
            })
        })
        .collect()
}
