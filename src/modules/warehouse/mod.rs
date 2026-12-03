//! PHP `WarehouseController`, `WarehouseCatalogController`, `MaterialRequestController`,
//! `ProductionOrderController` and `WarehouseLinker`: the FlowStock warehouse and production
//! pages. The dashboard, inventory and ledger pages send a skeleton first and fetch their data
//! with one render call (PHP `@renderAuto`).

use std::collections::HashMap;

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::col;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::view::Html;
use serde_json::{Value, json};

use crate::actions::warehouse::today;
use crate::models::{
    InventoryProduct, MOVEMENT_TYPES, MaterialRequest, ProductionOrder, StockMovement, User, Warehouse, WarehouseStock,
};
use crate::pagination::{page_number, pager};
use crate::support::search::like_pattern;

/// The fragments' `data-render-name` (PHP: `WarehouseController`).
pub const FRAGMENT: &str = "warehouse";

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\WarehouseController", render);
    crate::linker::warehouse::register();
}

// ---------------------------------------------------------------- formatting

pub(crate) fn number(value: i64) -> String {
    cg_component::php::number_format(value as f64, 0, ".", ",")
}

pub(crate) fn ymd(date: Date) -> String {
    format!("{:04}/{:02}/{:02}", date.year(), date.month(), date.day())
}

pub(crate) fn iso(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub(crate) fn time(stamp: Option<Timestamp>, format: &str) -> String {
    stamp
        .map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), format))
        .unwrap_or_default()
}

/// Carbon's `isPast()` on a date: midnight has passed, so today counts too.
pub(crate) fn is_past(date: Date) -> bool {
    date <= today()
}

/// `1.5000` → `1.5` (PHP `rtrim(rtrim($x, '0'), '.')`).
pub(crate) fn trim_decimal(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

pub(crate) fn product_view(product: &InventoryProduct) -> Value {
    json!({ "id": product.id, "sku": product.sku, "name": product.name, "unit": product.unit, "type": product.r#type,
            "category": product.category, "minimum_stock": number(i64::from(product.minimum_stock)),
            "unit_weight_grams": number(i64::from(product.unit_weight_grams)), "active": product.active })
}

pub(crate) fn warehouse_view(warehouse: &Warehouse) -> Value {
    json!({ "id": warehouse.id, "code": warehouse.code, "name": warehouse.name, "city": warehouse.city })
}

pub(crate) async fn products_by_id(
    ids: impl IntoIterator<Item = i64>,
) -> laravel::Result<HashMap<i64, InventoryProduct>> {
    let ids: Vec<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<InventoryProduct> = InventoryProduct::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(rows.into_iter().map(|p| (p.id, p)).collect())
}

pub(crate) async fn warehouses_by_id(ids: impl IntoIterator<Item = i64>) -> laravel::Result<HashMap<i64, Warehouse>> {
    let ids: Vec<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<Warehouse> = Warehouse::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(rows.into_iter().map(|w| (w.id, w)).collect())
}

pub(crate) async fn active_warehouses() -> laravel::Result<Vec<Value>> {
    let rows: Vec<Warehouse> = Warehouse::query()
        .filter(Warehouse::active.eq(true))
        .order_by("name")
        .get()
        .await?;
    Ok(rows.iter().map(warehouse_view).collect())
}

/// Common page variables: the flash message and the nav's current section.
pub(crate) fn page(session: &Session, section: &str) -> Value {
    json!({ "success": session.get::<String>("success"), "section": section })
}

pub(crate) fn back(session: &Session, message: &str) -> Redirect {
    session.flash("success", message);
    Redirect::back()
}

pub(crate) fn auto(mode: &str, params: &[(&str, String)]) -> Html {
    let mut pairs: Vec<(&str, &str)> = vec![("mode", mode)];
    pairs.extend(params.iter().map(|(k, v)| (*k, v.as_str())));
    Html::raw(cg_component::runtime::render_auto(FRAGMENT, RenderMethod::Components, &pairs).render(&[]))
}

// ---------------------------------------------------------------- filters

/// PHP `filter_var($v, FILTER_VALIDATE_INT, ['options' => ['min_range' => 1]])`.
pub(crate) fn positive_int(value: Option<&str>) -> Option<i64> {
    value
        .map(str::trim)
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v >= 1)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct InventoryFilters {
    pub(crate) warehouse: Option<i64>,
    pub(crate) q: String,
}

impl InventoryFilters {
    pub(crate) fn from(param: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            warehouse: positive_int(param("warehouse").as_deref()),
            q: param("q").unwrap_or_default().trim().chars().take(80).collect(),
        }
    }

    pub(crate) fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(warehouse) = self.warehouse {
            pairs.push(("warehouse", warehouse.to_string()));
        }
        if !self.q.is_empty() {
            pairs.push(("q", self.q.clone()));
        }
        pairs
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct MovementFilters {
    pub(crate) warehouse: Option<i64>,
    pub(crate) product: Option<i64>,
    pub(crate) r#type: Option<String>,
}

impl MovementFilters {
    pub(crate) fn from(param: impl Fn(&str) -> Option<String>) -> Self {
        let r#type = param("type").filter(|t| MOVEMENT_TYPES.iter().any(|(key, _)| key == t));
        Self {
            warehouse: positive_int(param("warehouse").as_deref()),
            product: positive_int(param("product").as_deref()),
            r#type,
        }
    }

    pub(crate) fn pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(warehouse) = self.warehouse {
            pairs.push(("warehouse", warehouse.to_string()));
        }
        if let Some(product) = self.product {
            pairs.push(("product", product.to_string()));
        }
        if let Some(r#type) = &self.r#type {
            pairs.push(("type", r#type.clone()));
        }
        pairs
    }
}

pub(crate) async fn mount_linker(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(crate::linker::warehouse::mount(user).await?))
}

async fn dashboard_data() -> laravel::Result<Value> {
    let products: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true))
        .get()
        .await?;
    let ids: Vec<i64> = products.iter().map(|p| p.id).collect();
    let stocks: Vec<WarehouseStock> = if ids.is_empty() {
        Vec::new()
    } else {
        WarehouseStock::query()
            .filter(col("inventory_product_id").is_in(&ids))
            .get()
            .await?
    };
    let mut sums: HashMap<i64, (i64, i64)> = HashMap::new();
    for stock in &stocks {
        let entry = sums.entry(stock.inventory_product_id).or_default();
        entry.0 += i64::from(stock.quantity);
        entry.1 += i64::from(stock.reserved_quantity);
    }
    let available: i64 = products.iter().map(|p| sums.get(&p.id).map_or(0, |(q, r)| q - r)).sum();
    let low = products
        .iter()
        .filter(|p| p.minimum_stock > 0 && sums.get(&p.id).map_or(0, |(q, _)| *q) < i64::from(p.minimum_stock))
        .count();

    let recent: Vec<StockMovement> = StockMovement::query()
        .order_by(col("occurred_at").desc())
        .limit(8)
        .get()
        .await?;
    let orders: Vec<ProductionOrder> = ProductionOrder::query()
        .filter(col("status").is_in(["draft", "released", "in_progress"]))
        .order_by("due_date")
        .limit(6)
        .get()
        .await?;
    let product_map = products_by_id(
        recent
            .iter()
            .map(|m| m.inventory_product_id)
            .chain(orders.iter().map(|o| o.product_id)),
    )
    .await?;
    let warehouse_map = warehouses_by_id(
        recent
            .iter()
            .map(|m| m.warehouse_id)
            .chain(orders.iter().map(|o| o.warehouse_id)),
    )
    .await?;

    Ok(json!({
        "cards": [
            ["倉庫", Warehouse::query().filter(Warehouse::active.eq(true)).count().await?.to_string(), "座"],
            ["有效品項", products.len().to_string(), "項"],
            ["可用庫存", number(available), "單位"],
            ["低庫存", low.to_string(), "項"],
            ["待處理申請", MaterialRequest::query().filter(col("status").is_in(["submitted", "approved"])).count().await?.to_string(), "張"],
            ["進行中製令", ProductionOrder::query().filter(col("status").is_in(["released", "in_progress"])).count().await?.to_string(), "張"],
        ],
        "recent": recent.iter().map(|m| json!({
            "time": cg_component::php::date_format(&cg_component::php::in_timezone(m.occurred_at), "m/d H:i"),
            "sku": product_map.get(&m.inventory_product_id).map(|p| p.sku.clone()),
            "product": product_map.get(&m.inventory_product_id).map(|p| p.name.clone()),
            "warehouse": warehouse_map.get(&m.warehouse_id).map(|w| w.name.clone()),
            "delta": m.quantity_delta,
            "delta_text": format!("{}{}", if m.quantity_delta > 0 { "+" } else { "" }, number(i64::from(m.quantity_delta))),
        })).collect::<Vec<_>>(),
        "orders": orders.iter().map(|o| json!({
            "id": o.id,
            "number": o.number,
            "status": o.status,
            "product": product_map.get(&o.product_id).map(|p| p.name.clone()),
            "unit": product_map.get(&o.product_id).map(|p| p.unit.clone()),
            "planned": number(i64::from(o.planned_quantity)),
            "due": ymd(o.due_date),
            "overdue": is_past(o.due_date),
            "warehouse": warehouse_map.get(&o.warehouse_id).map(|w| w.name.clone()),
        })).collect::<Vec<_>>(),
    }))
}

fn stocks_query(filters: &InventoryFilters) -> laravel::db::Builder<WarehouseStock> {
    let mut query = WarehouseStock::query();
    if let Some(warehouse) = filters.warehouse {
        query = query.filter(WarehouseStock::warehouse_id.eq(warehouse));
    }
    if !filters.q.is_empty() {
        let pattern = like_pattern(&filters.q);
        let matching = laravel::db::table("inventory_products")
            .filter(col("sku").like_case_sensitive(&pattern) | col("name").like_case_sensitive(&pattern))
            .select(["id"]);
        query = query.filter(col("inventory_product_id").is_in(matching));
    }
    query
}

async fn inventory_data(
    locale: &str,
    filters: &InventoryFilters,
    page_number: u64,
    with_options: bool,
) -> laravel::Result<Value> {
    const PER_PAGE: u64 = 30;
    let total = stocks_query(filters).count().await?;
    let stocks: Vec<WarehouseStock> = stocks_query(filters)
        .order_by("warehouse_id")
        .order_by("inventory_product_id")
        .order_by("expires_at")
        .for_page(page_number, PER_PAGE)
        .get()
        .await?;
    let products = products_by_id(stocks.iter().map(|s| s.inventory_product_id)).await?;
    let warehouses = warehouses_by_id(stocks.iter().map(|s| s.warehouse_id)).await?;
    let mut data = json!({
        "filters": { "warehouse": filters.warehouse, "q": filters.q },
        "page": page_number,
        "stocks": stocks.iter().map(|s| json!({
            "id": s.id,
            "warehouse_code": warehouses.get(&s.warehouse_id).map(|w| w.code.clone()),
            "warehouse_name": warehouses.get(&s.warehouse_id).map(|w| w.name.clone()),
            "sku": products.get(&s.inventory_product_id).map(|p| p.sku.clone()),
            "product": products.get(&s.inventory_product_id).map(|p| p.name.clone()),
            "batch": s.batch_number,
            "expires": s.expires_at.map(ymd),
            "expired": s.expires_at.is_some_and(is_past),
            "quantity_raw": s.quantity,
            "quantity": number(i64::from(s.quantity)),
            "reserved": number(i64::from(s.reserved_quantity)),
            "available": number(i64::from(s.available_quantity())),
            "extra": json!({ "stock": s.id, "page": page_number }).to_string(),
        })).collect::<Vec<_>>(),
        "pager": results_pager(locale, total, PER_PAGE, page_number, "/warehouse/inventory", "inventory-results", "#warehouse-inventory-results", &filters.pairs()),
    });
    if with_options {
        let products: Vec<InventoryProduct> = InventoryProduct::query()
            .filter(InventoryProduct::active.eq(true))
            .order_by("sku")
            .get()
            .await?;
        data["warehouses"] = active_warehouses().await?.into();
        data["products"] = products.iter().map(product_view).collect::<Vec<_>>().into();
    }
    Ok(data)
}

fn movements_query(filters: &MovementFilters) -> laravel::db::Builder<StockMovement> {
    let mut query = StockMovement::query();
    if let Some(warehouse) = filters.warehouse {
        query = query.filter(StockMovement::warehouse_id.eq(warehouse));
    }
    if let Some(product) = filters.product {
        query = query.filter(StockMovement::inventory_product_id.eq(product));
    }
    if let Some(r#type) = &filters.r#type {
        query = query.filter(col("type").eq(r#type.as_str()));
    }
    query
}

async fn movements_data(
    locale: &str,
    filters: &MovementFilters,
    page_number: u64,
    with_options: bool,
) -> laravel::Result<Value> {
    const PER_PAGE: u64 = 40;
    let total = movements_query(filters).count().await?;
    let rows: Vec<StockMovement> = movements_query(filters)
        .order_by(col("occurred_at").desc())
        .for_page(page_number, PER_PAGE)
        .get()
        .await?;
    let products = products_by_id(rows.iter().map(|m| m.inventory_product_id)).await?;
    let warehouses = warehouses_by_id(rows.iter().map(|m| m.warehouse_id)).await?;
    let creators = super::issue::user_names(&rows.iter().filter_map(|m| m.created_by).collect::<Vec<_>>()).await?;
    let mut data = json!({
        "filters": { "warehouse": filters.warehouse, "product": filters.product, "type": filters.r#type },
        "movements": rows.iter().map(|m| json!({
            "number": m.number,
            "time": cg_component::php::date_format(&cg_component::php::in_timezone(m.occurred_at), "Y/m/d H:i:s"),
            "type": MOVEMENT_TYPES.iter().find(|(key, _)| *key == m.r#type).map_or(m.r#type.as_str(), |(_, label)| label),
            "warehouse_code": warehouses.get(&m.warehouse_id).map(|w| w.code.clone()),
            "sku": products.get(&m.inventory_product_id).map(|p| p.sku.clone()),
            "product": products.get(&m.inventory_product_id).map(|p| p.name.clone()),
            "batch": m.batch_number,
            "delta": m.quantity_delta,
            "delta_text": format!("{}{}", if m.quantity_delta > 0 { "+" } else { "" }, number(i64::from(m.quantity_delta))),
            "balance": number(i64::from(m.balance_after)),
            "creator": m.created_by.and_then(|id| creators.get(&id).cloned()).unwrap_or_else(|| "系統".to_owned()),
            "note": m.note.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "—".to_owned()),
        })).collect::<Vec<_>>(),
        "pager": results_pager(locale, total, PER_PAGE, page_number, "/warehouse/movements", "movements-results", "#warehouse-movements-results", &filters.pairs()),
        "types": MOVEMENT_TYPES.iter().map(|(key, label)| json!({ "value": key, "label": label })).collect::<Vec<_>>(),
    });
    if with_options {
        let warehouses: Vec<Warehouse> = Warehouse::query().order_by("name").get().await?;
        let products: Vec<InventoryProduct> = InventoryProduct::query().order_by("sku").get().await?;
        data["warehouses"] = warehouses.iter().map(warehouse_view).collect::<Vec<_>>().into();
        data["products"] = products.iter().map(product_view).collect::<Vec<_>>().into();
    }
    Ok(data)
}

#[allow(clippy::too_many_arguments)]
fn results_pager(
    locale: &str,
    total: u64,
    per_page: u64,
    page: u64,
    path: &str,
    mode: &str,
    target: &str,
    keep: &[(&'static str, String)],
) -> String {
    let mut params = vec![("mode", mode.to_owned())];
    params.extend(keep.iter().cloned());
    let render = crate::pagination::PagerRender {
        name: FRAGMENT,
        params,
        target,
    };
    pager(locale, total, per_page, page, path, keep, Some(&render))
}

/// The render fragments (PHP `renderCallSafely`).
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let _user = crate::cg::render::fragment_user(&input).await?;
    let locale = crate::lang::default_locale_for(&input);
    let param = |key: &str| input.param(key).map(str::to_owned);
    let page = page_number(input.param("page"));
    match input.param("mode").unwrap_or_default() {
        "dashboard" => view(
            "partials.warehouse.dashboard",
            data! { data => dashboard_data().await? },
        )
        .render(),
        "inventory" => view(
            "partials.warehouse.inventory",
            data! { data => inventory_data(&locale, &InventoryFilters::from(param), page, true).await? },
        )
        .render(),
        "inventory-results" => view(
            "partials.warehouse.inventory-results",
            data! { data => inventory_data(&locale, &InventoryFilters::from(param), page, false).await? },
        )
        .render(),
        "movements" => view(
            "partials.warehouse.movements",
            data! { data => movements_data(&locale, &MovementFilters::from(param), page, true).await? },
        )
        .render(),
        "movements-results" => view(
            "partials.warehouse.movements-results",
            data! { data => movements_data(&locale, &MovementFilters::from(param), page, false).await? },
        )
        .render(),
        _ => Err(laravel::abort(404)),
    }
}

// ---------------------------------------------------------------- material requests

// ---------------------------------------------------------------- Linker
