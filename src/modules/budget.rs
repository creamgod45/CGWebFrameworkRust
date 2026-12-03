//! PHP `BudgetController`, `BudgetLinker` and `partials/budget/*`: monthly budgets with a
//! stateless Linker. The list HTML is cloned in the browser from a reference row
//! (`data-linker-ref-dom="budget"`) through `dom.repeat`; the server only sends data.

use cg_component::runtime::render::RenderInput;
use laravel::db::col;
use laravel::prelude::*;
use laravel::time::Span;
use laravel::view::Html;
use serde_json::{Value, json};

use crate::cg::render::fragment_user;
use crate::lang;
use crate::models::{Budget, User};

/// The fragments' `data-render-name` (PHP: `BudgetController`).
pub const FRAGMENT: &str = "budget";

/// The table's `@renderObject` name: the edit modal and its fields live in it, and the server's
/// `state.set` writes into the same scope.
pub const SCOPE: &str = "budgetTable";
/// The edit modal's key.
pub const EDIT_MODAL: &str = "budgetEdit";
/// The state key prefix the edit fields bind to (`edit.id`, `edit.mouth`, …).
pub const EDIT_STATE: &str = "edit";

const PER_PAGE: u64 = 30;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\BudgetController", render);
    crate::linker::budget::register();
}

/// One page of the user's budgets (PHP `BudgetLinker::page`), shared by `dom.repeat` and the
/// page's first load (the seed), so both have the same shape.
pub async fn page(user: i64, page: u64) -> laravel::Result<Value> {
    let total = Budget::query().filter(Budget::user_id.eq(user)).count().await?;
    let rows: Vec<Budget> = Budget::query()
        .filter(Budget::user_id.eq(user))
        .order_by(col("id").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    Ok(json!({
        "data": rows.iter().map(|b| json!({ "id": b.id, "year": b.year, "mouth": b.mouth, "threshold": b.threshold, "value": b.value })).collect::<Vec<_>>(),
        "current_page": page,
        "last_page": total.div_ceil(PER_PAGE).max(1),
        "per_page": PER_PAGE,
        "total": total,
    }))
}

// ---------------------------------------------------------------- dashboard (simulated data)

/// PHP's `Random\Engine\Mt19937` (MT_RAND_MT19937) with `Randomizer::getInt`, so the simulated
/// dashboard shows the same numbers as the PHP app.
struct Mt19937 {
    state: [u32; 624],
    index: usize,
}

impl Mt19937 {
    fn new(seed: u32) -> Self {
        let mut state = [0u32; 624];
        state[0] = seed;
        for i in 1..624 {
            let previous = state[i - 1];
            state[i] = 1_812_433_253u32
                .wrapping_mul(previous ^ (previous >> 30))
                .wrapping_add(u32::try_from(i).unwrap_or(0));
        }
        Self { state, index: 624 }
    }

    fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            for i in 0..624 {
                let y = (self.state[i] & 0x8000_0000) | (self.state[(i + 1) % 624] & 0x7fff_ffff);
                let mut next = self.state[(i + 397) % 624] ^ (y >> 1);
                if y & 1 != 0 {
                    next ^= 0x9908_b0df;
                }
                self.state[i] = next;
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `Randomizer::getInt($min, $max)`: rejection sampling over 32-bit outputs.
    fn int(&mut self, min: i64, max: i64) -> i64 {
        let range = u32::try_from(max - min).unwrap_or(u32::MAX);
        let mut result = self.next_u32();
        if range == u32::MAX {
            return min + i64::from(result);
        }
        let span = range + 1;
        if span & (span - 1) == 0 {
            return min + i64::from(result & (span - 1));
        }
        let limit = u32::MAX - (u32::MAX % span) - 1;
        while result > limit {
            result = self.next_u32();
        }
        min + i64::from(result % span)
    }
}

/// PHP `round($value, -$places)`.
fn round_to(value: f64, places: i32) -> f64 {
    let factor = 10f64.powi(places);
    (value / factor).round() * factor
}

/// The realtime dashboard (PHP `partials/budget/dashboard/realtime`): 24 months of simulated
/// budget and spending ending this month, the KPIs and the chart rows.
fn dashboard() -> Value {
    let mut random = Mt19937::new(20_241_201);
    let now = cg_component::php::now();
    let first = now
        .with()
        .day(1)
        .build()
        .ok()
        .and_then(|d| d.start_of_day().ok())
        .unwrap_or_else(|| now.clone());
    let start = first.checked_sub(Span::new().months(23)).unwrap_or(first);
    let mut rows = Vec::new();
    let (mut total_budget, mut total_actual, mut over) = (0i64, 0i64, 0);
    for i in 0..24 {
        let month = start
            .checked_add(Span::new().months(i))
            .unwrap_or_else(|_| start.clone());
        let factor = if [6, 7, 11, 12].contains(&month.month()) {
            1.25
        } else {
            1.0
        };
        let budget = round_to(
            (180_000.0 + f64::from(month.year() - start.year()) * 14_400.0) * factor,
            3,
        ) as i64;
        let actual = round_to(budget as f64 * random.int(78, 112) as f64 / 100.0, 2) as i64;
        total_budget += budget;
        total_actual += actual;
        if actual > budget {
            over += 1;
        }
        rows.push(json!({
            // Chart 的 dateField 轉成毫秒時間戳（應用程式時區的當月一日零時）
            "month": month.timestamp().as_millisecond(),
            "budget": budget,
            "actual": actual,
            "variance": budget - actual,
            "rate": cg_component::php::round(actual as f64 / budget as f64, 4),
        }));
    }
    let current_rate = rows.last().and_then(|row| row["rate"].as_f64()).unwrap_or(0.0);
    let money = |value: i64| format!("NT$ {}", cg_component::php::number_format(value as f64, 0, ".", ","));
    let percent = |value: f64| format!("{}%", cg_component::php::number_format(value * 100.0, 1, ".", ","));
    json!({
        "kpis": [
            { "label": "兩年總預算", "value": money(total_budget) },
            { "label": "兩年實際支出", "value": money(total_actual) },
            { "label": "整體執行率", "value": percent(total_actual as f64 / total_budget as f64) },
            { "label": "超支月份", "value": format!("{over} / 24") },
            { "label": "本月執行率", "value": percent(current_rate) },
        ],
        "rows": rows,
    })
}

/// PHP `Chart::make('budget-realtime')->…` in `partials/budget/dashboard/realtime`.
fn chart(locale: &str, rows: Vec<Value>) -> Html {
    use cg_component::{Chart, ChartSeries, Component};
    Chart::new("budget-realtime")
        .locale(locale)
        .no_data_label(lang::trans(locale, "No data", &[]))
        .title("每月預算執行", Some("近兩年每月預算、實際支出與執行率"))
        .date_field_with("month", "month", 1)
        .time(&["6M", "1Y", "all"], &[])
        .series([
            ChartSeries::new("budget", "預算").r#type("column").color("#94a3b8"),
            ChartSeries::new("actual", "實際支出").r#type("column").color("#2563eb"),
            ChartSeries::new("rate", "執行率")
                .r#type("line")
                .y2()
                .smooth()
                .color("#dc2626"),
        ])
        .axis(1, Some("金額 (NT$)"), Some(0.0), None, Some("#,###"), false)
        .axis(2, Some("執行率"), Some(0.0), None, Some("0%"), false)
        .mark_line_with(1.0, Some("上限"), Some("#dc2626"), 2, true)
        .mark_band_on(0.9, 1.0, Some("目標"), Some("#16a34a"), 2)
        .cursor("vertical")
        .legend_values(true)
        .axis_tooltips(true, true)
        .scrollbar(true, false)
        .exportable(
            Some(&["png", "svg", "pdf", "csv", "xlsx", "html", "print"]),
            Some("budget-monthly"),
        )
        .font("Noto Sans TC", Some("notosans-tc"))
        .data(rows)
        .height("420px")
        .render()
}

/// Everything `partials/budget/index.html` reads.
pub(crate) async fn page_data(locale: &str, user: &User) -> laravel::Result<Value> {
    let dashboard = dashboard();
    Ok(json!({
        "seed": page(user.id, 1).await?,
        "kpis": dashboard["kpis"],
        "chart": chart(locale, dashboard["rows"].as_array().cloned().unwrap_or_default()).as_str(),
    }))
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    crate::linker::budget::mount(user).await
}

/// The render fragments: `page` (the whole panel) or `results` (the table).
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    let mode = input.param("mode").unwrap_or("page");
    laravel::abort_unless(mode == "page" || mode == "results", 404)?;
    let locale = lang::default_locale_for(&input);
    let data = page_data(&locale, &user).await?;
    let template = if mode == "page" {
        "partials.budget.index"
    } else {
        "partials.budget.table"
    };
    view(
        template,
        data! { budget => data, standalone => true, current_path => "/budget/index" },
    )
    .with_html("linker_attrs", mount(&user).await?)
    .render()
}

#[cfg(test)]
mod tests {
    use super::Mt19937;

    #[test]
    fn matches_php_mt19937() {
        // php -r '$r = new Random\Randomizer(new Random\Engine\Mt19937(20241201)); …getInt(78, 112)'
        let mut random = Mt19937::new(20_241_201);
        let first: Vec<i64> = (0..5).map(|_| random.int(78, 112)).collect();
        assert_eq!(first, [82, 106, 86, 95, 85]);
        assert_eq!(Mt19937::new(20_241_201).next_u32(), 0x6bbc_c5fc);
    }
}
