//! Pagination and Table cases rendered by the PHP package (`fixtures/php/table-cases.php` writes
//! `fixtures/php/table.json`). Each Rust builder mirrors the PHP chain of the same name.

mod support;

use cg_component::query::QueryValue;
use cg_component::runtime::render::RenderMethod;
use cg_component::{Attributes, Component, Pagination, Paginator};
use serde_json::json;
use support::assert_same_structure;

fn php(case: &str) -> String {
    let path = format!("{}/tests/fixtures/php/table.json", env!("CARGO_MANIFEST_DIR"));
    let cases: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("table.json")).unwrap();
    cases[case]
        .as_str()
        .unwrap_or_else(|| panic!("no case {case}"))
        .to_owned()
}

fn check(case: &str, rust: &impl Component) {
    let expected = php(case);
    let actual = rust.render();
    if expected.trim().is_empty() {
        assert_eq!(actual.as_str().trim(), "", "{case}: PHP renders nothing");
        return;
    }
    assert_same_structure(&expected, actual.as_str());
}

fn length(total: u64, per_page: u64, page: u64) -> Paginator {
    let count = usize::try_from(per_page.min(total.saturating_sub((page - 1) * per_page))).unwrap();
    Paginator::length_aware(total, per_page, page, count).path("http://localhost/orders")
}

#[test]
fn pagination() {
    check("pagination_middle", &Pagination::new(length(95, 10, 5)));
    check(
        "pagination_first",
        &Pagination::new(length(95, 10, 1)).on_each_side(1).label("訂單分頁"),
    );
    check(
        "pagination_last_no_summary",
        &Pagination::new(length(95, 10, 10)).show_summary(false),
    );
    check("pagination_single_hidden", &Pagination::new(length(5, 10, 1)));
    check(
        "pagination_single_shown",
        &Pagination::new(length(5, 10, 1)).hide_when_single_page(false),
    );

    let appends: QueryValue = [
        (
            "orders",
            [
                ("search", QueryValue::from("王 小明")),
                ("columns", QueryValue::list(["", "region"])),
            ]
            .into_iter()
            .collect::<QueryValue>(),
        ),
        ("tab", QueryValue::from("a&b")),
    ]
    .into_iter()
    .collect();
    check(
        "pagination_appends",
        &Pagination::new(
            Paginator::length_aware(40, 10, 2, 10)
                .path("http://localhost/orders/")
                .page_name("orders_page")
                .appends(&appends),
        ),
    );

    let simple = |fetched, page| Paginator::simple(10, page, fetched).path("http://localhost/orders");
    check("pagination_simple", &Pagination::new(simple(11, 3)));
    check("pagination_simple_last", &Pagination::new(simple(4, 2)));
    check(
        "pagination_linker",
        &Pagination::new(length(30, 10, 2))
            .linker_paginate("goToPage", json!({"tab": "all"}).as_object().cloned().unwrap()),
    );
    check(
        "pagination_render",
        &Pagination::new(length(30, 10, 2))
            .key("orders-pages")
            .render_pages_with(
                r"App\Component\Card\CardController",
                "#orders",
                RenderMethod::Components,
                &[("mode", "list")],
                Attributes::default(),
            ),
    );
    check(
        "pagination_empty",
        &Pagination::new(length(0, 10, 1)).hide_when_single_page(false),
    );
}

// ---------------------------------------------------------------- Table

use cg_component::table::{Column, ColumnGroup, Filter, Group, RowKey, SortDirection, Summarizer, Table, TableRequest};
use cg_component::{Badge, Breakpoint, CellAlign, CellInputType, Color, Content, FiltersLayout, ImageSize, MaxHeight};
use laravel::view::Html;
use serde_json::Value;

/// The PHP script's frozen clock and timezone.
fn freeze() {
    cg_component::php::set_timezone("Asia/Taipei");
    cg_component::php::freeze_now(Some("2026-12-03T04:00:00Z".parse().unwrap()));
}

fn query(pairs: &str) -> TableRequest {
    TableRequest::with_query_string("http://localhost/table-demo", pairs)
}

fn orders() -> Vec<Value> {
    let customers = ["王小明", "陳美玲", "林志豪", "張雅婷", "李建宏", "黃怡君"];
    let regions = ["北區", "中區", "南區"];
    let statuses = ["已付款", "待付款", "已付款", "已退款", "已付款"];
    let today: laravel::time::civil::Date = "2026-12-03".parse().unwrap();
    (1..=30_i64)
        .map(|i| {
            let i_us = usize::try_from(i).unwrap();
            let day = today
                .checked_sub(laravel::time::Span::new().days((i * 7) % 30))
                .unwrap();
            json!({
                "number": format!("SO-{:04}", 1000 + i),
                "customer": customers[i_us % 6],
                "region": regions[i_us % 3],
                "status": statuses[i_us % 5],
                "price": ([120, 450, 980, 60, 1500][i_us % 5]),
                "qty": (i * 7) % 15 + 1,
                "paid": statuses[i_us % 5] == "已付款",
                "created_at": format!("{day} {:02}:30:00", 8 + i % 10),
                "note": if i % 4 == 0 { Value::from("需要發票") } else { Value::Null },
                "address": format!("{}某路 {i} 號", regions[i_us % 3]),
                "owner": (["Ada", "Bob", "Cyd"][i_us % 3]),
            })
        })
        .collect()
}

fn orders_table(request: TableRequest) -> Table {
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
                cg_component::escape(owner)
            ))))
        },
        "詳細資料",
    )
    .request(request)
}

#[test]
fn table_orders() {
    freeze();
    check("table_orders_default", &orders_table(query("")));
    check(
        "table_orders_state",
        &orders_table(query(
            "orders[search]=王&orders[sort]=price&orders[direction]=desc&orders[filters][status][]=已付款&orders[filters][status][]=待付款&orders[filters][paid]=1&orders[per_page]=16&orders[columns][]=&orders[columns][]=created_at&orders[order][]=amount&orders[order][]=number&orders[order][]=total&orders[order][]=subtotal&orders[order][]=price&orders[group]=region&orders_page=1&tab=x",
        )),
    );
    check(
        "table_orders_page2_period",
        &orders_table(query(
            "orders[filters][created_at][period]=-7d&orders[group]=-&orders_page=2",
        )),
    );
    check(
        "table_orders_date_error",
        &orders_table(query(
            "orders[filters][created_at][from]=2026-12-10&orders[filters][created_at][to]=2026-12-01",
        )),
    );
    check(
        "table_orders_date_range_error",
        &orders_table(query(
            "orders[filters][created_at][from]=2025-01-01&orders[filters][created_at][to]=2025-01-31&orders[filters][region]=南區",
        )),
    );
    check(
        "table_orders_custom_dates",
        &orders_table(query(
            "orders[filters][created_at][from]=2026/11/20&orders[filters][created_at][to]=2026-11-27&orders[filters][region]=nope&orders[sort]=subtotal",
        )),
    );
}

#[test]
fn table_transposed() {
    freeze();
    let table = Table::new([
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
    .request(query(""));
    check("table_plans_transposed", &table);
}

#[test]
fn table_formats() {
    freeze();
    let table = Table::new([
        Column::new("name", "名稱")
            .limit(6, "…")
            .description_using(|r| r["tag"].as_str().map(Content::from))
            .copyable("複製名稱")
            .into(),
        Column::new("amount", "金額").money("USD", 2).align(CellAlign::End).into(),
        Column::new("ratio", "比例").numeric_with(2, ",", ".").suffix("%").into(),
        Column::new("when", "日期").date("Y/m/d (D)", None).into(),
        Column::new("flag", "旗標").boolean("有", "無").into(),
        Column::new("state", "狀態")
            .badge_using(|state, _| if state.as_str() == Some("ok") { Color::Success } else { Color::Danger })
            .placeholder("—")
            .into(),
        Column::new("bad", "錯誤").formula("=amount / zero").into(),
        Column::new("loop_a", "循環").formula("=loop_b + 1").into(),
        Column::new("loop_b", "循環 B").formula("=loop_a + 1").hidden(true).into(),
        Column::new("wide", "合併").colspan_using(|r| r["span"].as_u64().map_or(1, |s| u32::try_from(s).unwrap())).into(),
        Column::new("next", "下一欄").prefix("#").into(),
        Column::new("label_html", Content::Html(Html::raw("<em>HTML</em> 標題")))
            .state_using(|r| Value::from(r["name"].as_str().unwrap_or_default().to_uppercase()))
            .into(),
    ])
    .records(vec![
        json!({"name": "非常長的名稱需要截斷", "tag": "標記", "amount": 1234.5, "zero": 0, "ratio": 12.345, "when": "2026-11-12 08:30:00", "flag": 1, "state": "ok", "wide": "A", "span": 2, "next": "x"}),
        json!({"name": "B&C", "amount": -5, "zero": 0, "ratio": "7", "when": "2026-01-02", "flag": 0, "state": "", "wide": "B", "next": "y"}),
        json!({"name": "", "amount": null, "zero": 0, "ratio": null, "when": null, "flag": null, "state": "bad", "wide": null, "next": null}),
    ])
    .key("formats")
    .label("格式")
    .empty_state("空")
    .request(TableRequest::parse("http://localhost/formats"));
    check("table_formats", &table);
}

#[test]
fn table_editable() {
    freeze();
    let table = Table::new([
        Column::new("id", "ID").into(),
        Column::toggle("active", "啟用").into(),
        Column::toggle("vip", "VIP").linker_update("updateCell", json!({"scope": "users"}).as_object().cloned().unwrap()).into(),
        Column::text_input("qty", "數量")
            .input_type(CellInputType::Number)
            .input_options(Some("0"), Some("1"), Some(4))
            .input_name("items[{key}][qty]")
            .into(),
        Column::select("role", "角色", [("admin", "管理員"), ("user", "使用者")])
            .empty_option("（未指定）")
            .disabled_when(|r| r["id"] == 2)
            .into(),
        Column::image("photos", "照片").image_options(ImageSize::Sm, true, true, Some(1)).into(),
        Column::image("avatar", "頭像").alt("頭像").into(),
    ])
    .records(vec![
        json!({"id": 1, "active": true, "vip": false, "qty": 3, "role": "admin", "photos": ["/a.jpg", "https://cdn.test/b.png", "javascript:alert(1)"], "avatar": "/me.png"}),
        json!({"id": 2, "active": false, "vip": true, "qty": null, "role": null, "photos": [], "avatar": null}),
    ])
    .row_key("id")
    .key("editable")
    .request(TableRequest::parse("http://localhost/users"));
    check("table_editable", &table);
}

#[test]
fn table_summaries_grouped() {
    freeze();
    let table = Table::new([
        Column::new("team", "團隊").into(),
        Column::new("name", "姓名").sortable().into(),
        Column::new("score", "分數")
            .numeric(1)
            .summarize([
                Summarizer::count(),
                Summarizer::min(),
                Summarizer::max(),
                Summarizer::average(),
            ])
            .into(),
        Column::new("bonus", "獎金")
            .money("TWD", 0)
            .summarize([Summarizer::sum().page()])
            .into(),
    ])
    .records(vec![
        json!({"team": "B", "name": "乙", "score": 70, "bonus": 100}),
        json!({"team": "A", "name": "甲", "score": 88.5, "bonus": 300}),
        json!({"team": "A", "name": "丙", "score": 91, "bonus": 250}),
        json!({"team": null, "name": "丁", "score": "", "bonus": 0}),
    ])
    .group_by(Group::new("team", "團隊").collapsible(true, true))
    .summary_labels("頁小計", "總計")
    .key("scores")
    .request(TableRequest::parse("http://localhost/scores?sort=name&direction=desc"));
    check("table_summaries_grouped", &table);
}

#[test]
fn table_linker_and_pages() {
    freeze();
    let table = Table::new([
        Column::new("position", "#").into(),
        Column::new("title", "標題")
            .linker_sort("sortBy", json!({"list": "todo"}).as_object().cloned().unwrap())
            .into(),
        Column::new("owner", "負責人")
            .sort_url(|_, direction| format!("/todo?sort=owner&direction={direction}"))
            .sort_direction(Some(SortDirection::Asc))
            .into(),
        Column::new("due", "期限").sortable().collapsible().into(),
    ])
    .records(vec![
        json!({"id": 7, "position": 1, "title": "A", "owner": "x", "due": "2026-12-05"}),
        json!({"id": 9, "position": 2, "title": "B", "owner": "y", "due": "2026-12-01"}),
    ])
    .row_key("id")
    .query_string_identifier("todo")
    .reorderable(
        "position",
        "reorder",
        json!({"list": "todo"}).as_object().cloned().unwrap(),
    )
    .linker_navigation(
        "navigate",
        json!({"mode": "stateless", "path": "a/b"})
            .as_object()
            .cloned()
            .unwrap(),
    )
    .paginate(5, &[])
    .request(TableRequest::parse(
        "http://localhost/todo?todo[search]=zzz&other_page=3",
    ));
    check("table_linker", &table);

    let appends: QueryValue = [("x", QueryValue::from("1"))].into_iter().collect();
    let table = Table::new([Column::new("n", "編號").sortable().searchable().into()])
        .paginated(
            vec![json!({"n": 11}), json!({"n": 12})],
            Paginator::length_aware(12, 10, 2, 2)
                .path("http://localhost/nums")
                .appends(&appends),
        )
        .key("nums")
        .filters([Filter::checkbox("even", "偶數")])
        .request(TableRequest::parse("http://localhost/nums?search=1&filters[even]=1"));
    check("table_paginated_source", &table);
}

#[test]
fn table_inline_filters_and_empty() {
    freeze();
    let table = Table::new([
        Column::new("name", "名稱").into(),
        Column::new("shipped_at", "出貨").date("Y-m-d H:i", None).into(),
    ])
    .records(vec![
        json!({"name": "a", "shipped_at": "2026-12-02 10:15:00", "gift": true, "kind": "x"}),
        json!({"name": "b", "shipped_at": null, "gift": false, "kind": "y"}),
        json!({"name": "c", "shipped_at": "2026-11-30 23:59:00", "gift": true, "kind": "x"}),
    ])
    .filters_layout(FiltersLayout::Inline)
    .filters([
        Filter::checkbox("gift", "禮物"),
        Filter::ternary("shipped", "已出貨").field("shipped_at").nullable(true).ternary_labels("已出", "未出").placeholder("不限"),
        Filter::select("kind", "種類").options([("x", "X 類"), ("y", "Y 類")]).default("x").placeholder("任何"),
        Filter::date_time("shipped_at", "出貨時間").date_segments(2).presets([("-1d", "最近 1 天")]),
    ])
    .key("ship")
    .request(TableRequest::parse(
        "http://localhost/ship?filters[gift]=1&filters[shipped]=1&filters[shipped_at][0][period]=-2d&filters[shipped_at][1][from]=2026-11-30T20:00&filters[shipped_at][1][to]=2026-11-30",
    ));
    check("table_inline_filters", &table);

    let table = Table::new([Column::new("a", "A").into(), Column::new("b", "B").collapsible().into()])
        .key("empty")
        .caption(Content::Html(Html::raw("<strong>空</strong>表")))
        .detail(|_| Some(Content::from("x")), "明細")
        .request(TableRequest::parse("http://localhost/"));
    check("table_empty", &table);
    let _ = RowKey::Int(0);
}
