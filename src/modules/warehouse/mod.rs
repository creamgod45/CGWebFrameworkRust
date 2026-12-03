//! PHP `WarehouseController`, `WarehouseCatalogController`, `MaterialRequestController`,
//! `ProductionOrderController` and `WarehouseLinker`: the FlowStock warehouse and production
//! pages. The dashboard, inventory and ledger pages send a skeleton first and fetch their data
//! with one render call (PHP `@renderAuto`).

pub mod services;

use std::collections::{BTreeMap, HashMap};

use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;
use laravel::view::{Html, View};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use self::services::{Entry, atomically, invalid, today};
use super::{like_pattern, page_number, pager};
use crate::models::{
    BillOfMaterial, InventoryProduct, MATERIAL_REQUEST_STATUSES, MOVEMENT_TYPES, MaterialRequest, MaterialRequestItem,
    PRODUCTION_ORDER_STATUSES, ProductionOrder, ProductionOrderMaterial, StockMovement, User, Warehouse,
    WarehouseStock,
};

/// The fragments' `data-render-name` (PHP: `WarehouseController`).
pub const FRAGMENT: &str = "warehouse";

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\WarehouseController", render);
    linker::register::<WarehouseLinker>();
}

// ---------------------------------------------------------------- formatting

fn number(value: i64) -> String {
    cg_component::php::number_format(value as f64, 0, ".", ",")
}

fn ymd(date: Date) -> String {
    format!("{:04}/{:02}/{:02}", date.year(), date.month(), date.day())
}

fn iso(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

fn time(stamp: Option<Timestamp>, format: &str) -> String {
    stamp
        .map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), format))
        .unwrap_or_default()
}

/// Carbon's `isPast()` on a date: midnight has passed, so today counts too.
fn is_past(date: Date) -> bool {
    date <= today()
}

/// `1.5000` → `1.5` (PHP `rtrim(rtrim($x, '0'), '.')`).
fn trim_decimal(text: &str) -> String {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

fn product_view(product: &InventoryProduct) -> Value {
    json!({ "id": product.id, "sku": product.sku, "name": product.name, "unit": product.unit, "type": product.r#type,
            "category": product.category, "minimum_stock": number(i64::from(product.minimum_stock)),
            "unit_weight_grams": number(i64::from(product.unit_weight_grams)), "active": product.active })
}

fn warehouse_view(warehouse: &Warehouse) -> Value {
    json!({ "id": warehouse.id, "code": warehouse.code, "name": warehouse.name, "city": warehouse.city })
}

async fn products_by_id(ids: impl IntoIterator<Item = i64>) -> laravel::Result<HashMap<i64, InventoryProduct>> {
    let ids: Vec<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<InventoryProduct> = InventoryProduct::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(rows.into_iter().map(|p| (p.id, p)).collect())
}

async fn warehouses_by_id(ids: impl IntoIterator<Item = i64>) -> laravel::Result<HashMap<i64, Warehouse>> {
    let ids: Vec<i64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<Warehouse> = Warehouse::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(rows.into_iter().map(|w| (w.id, w)).collect())
}

async fn active_warehouses() -> laravel::Result<Vec<Value>> {
    let rows: Vec<Warehouse> = Warehouse::query()
        .filter(Warehouse::active.eq(true))
        .order_by("name")
        .get()
        .await?;
    Ok(rows.iter().map(warehouse_view).collect())
}

/// Common page variables: the flash message and the nav's current section.
fn page(session: &Session, section: &str) -> Value {
    json!({ "success": session.get::<String>("success"), "section": section })
}

fn back(session: &Session, message: &str) -> Redirect {
    session.flash("success", message);
    Redirect::back()
}

fn auto(mode: &str, params: &[(&str, String)]) -> Html {
    let mut pairs: Vec<(&str, &str)> = vec![("mode", mode)];
    pairs.extend(params.iter().map(|(k, v)| (*k, v.as_str())));
    Html::raw(cg_component::runtime::render_auto(FRAGMENT, RenderMethod::Components, &pairs).render(&[]))
}

// ---------------------------------------------------------------- filters

/// PHP `filter_var($v, FILTER_VALIDATE_INT, ['options' => ['min_range' => 1]])`.
fn positive_int(value: Option<&str>) -> Option<i64> {
    value
        .map(str::trim)
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v >= 1)
}

#[derive(Clone, Debug, Default)]
struct InventoryFilters {
    warehouse: Option<i64>,
    q: String,
}

impl InventoryFilters {
    fn from(param: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            warehouse: positive_int(param("warehouse").as_deref()),
            q: param("q").unwrap_or_default().trim().chars().take(80).collect(),
        }
    }

    fn pairs(&self) -> Vec<(&'static str, String)> {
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
struct MovementFilters {
    warehouse: Option<i64>,
    product: Option<i64>,
    r#type: Option<String>,
}

impl MovementFilters {
    fn from(param: impl Fn(&str) -> Option<String>) -> Self {
        let r#type = param("type").filter(|t| MOVEMENT_TYPES.iter().any(|(key, _)| key == t));
        Self {
            warehouse: positive_int(param("warehouse").as_deref()),
            product: positive_int(param("product").as_deref()),
            r#type,
        }
    }

    fn pairs(&self) -> Vec<(&'static str, String)> {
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

fn query_param(request: &Request) -> impl Fn(&str) -> Option<String> {
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    move |key: &str| query.get(key).and_then(|v| v.as_text()).map(str::to_owned)
}

// ---------------------------------------------------------------- dashboard, inventory, ledger

/// GET /warehouse
pub async fn index(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    Ok(view("pages.warehouse.index", data! { page => page(&session, "index") })
        .with_html("auto_attrs", auto("dashboard", &[])))
}

/// GET /warehouse/inventory
pub async fn inventory(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let filters = InventoryFilters::from(query_param(&request));
    Ok(view(
        "pages.warehouse.inventory",
        data! { page => page(&session, "inventory") },
    )
    .with_html("auto_attrs", auto("inventory", &filters.pairs()))
    .with_html("linker_attrs", mount_linker(&user).await?))
}

/// GET /warehouse/movements
pub async fn movements(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let filters = MovementFilters::from(query_param(&request));
    Ok(view(
        "pages.warehouse.movements",
        data! { page => page(&session, "movements") },
    )
    .with_html("auto_attrs", auto("movements", &filters.pairs()))
    .with_html("linker_attrs", mount_linker(&user).await?))
}

async fn mount_linker(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<WarehouseLinker, User>(user, Args::new()).await?.html(),
    ))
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
    let render = super::PagerRender {
        name: FRAGMENT,
        params,
        target,
    };
    pager(locale, total, per_page, page, path, keep, Some(&render))
}

/// The render fragments (PHP `renderCallSafely`).
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let _user = super::fragment_user(&input).await?;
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

// ---------------------------------------------------------------- receive / adjust (form posts)

#[laravel::input]
#[validate(authenticated)]
pub struct ReceiveForm {
    warehouse_id: i64,
    inventory_product_id: i64,
    #[validate(required, max_length(48))]
    batch_number: String,
    #[validate(min_value(1), max_value(100_000_000))]
    quantity: i64,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    #[validate(max_length(500))]
    note: Option<String>,
}

/// `Y-m-d` (an `<input type="date">`), or `None` for empty.
fn date_input(field: &str, text: Option<&str>) -> laravel::Result<Option<Date>> {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        None => Ok(None),
        Some(text) => text
            .parse::<Date>()
            .map(Some)
            .map_err(|_| invalid(field, format!("The {field} field must be a valid date."))),
    }
}

async fn do_receive(
    user: i64,
    warehouse_id: i64,
    product_id: i64,
    batch: &str,
    quantity: i64,
    expires: Option<Date>,
    note: &str,
) -> laravel::Result<()> {
    let warehouse = Warehouse::find(warehouse_id)
        .await?
        .ok_or_else(|| invalid("warehouse_id", "The selected warehouse id is invalid."))?;
    let product = InventoryProduct::find(product_id)
        .await?
        .ok_or_else(|| invalid("inventory_product_id", "The selected inventory product id is invalid."))?;
    let quantity = i32::try_from(quantity).unwrap_or(i32::MAX);
    let batch = batch.trim().to_owned();
    atomically!({
        services::receive(
            &warehouse,
            &product,
            quantity,
            &batch,
            expires,
            Entry {
                user: Some(user),
                note,
                reference: None,
                r#type: "receipt",
            },
        )
        .await
    })?;
    Ok(())
}

/// POST /warehouse/inventory/receive
pub async fn receive(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<ReceiveForm>,
) -> laravel::Result<Redirect> {
    let expires = date_input("expires_at", form.expires_at.as_deref())?;
    do_receive(
        user.id,
        form.warehouse_id,
        form.inventory_product_id,
        &form.batch_number,
        form.quantity,
        expires,
        form.note.as_deref().unwrap_or_default(),
    )
    .await?;
    Ok(back(&session, "入庫完成，庫存異動已記錄。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AdjustForm {
    #[validate(min_value(0), max_value(100_000_000))]
    new_quantity: i64,
    #[validate(required, max_length(500))]
    note: String,
}

/// POST /warehouse/inventory/{stock}/adjust
pub async fn adjust(
    user: Authenticated<User>,
    session: Session,
    Params(stock): Params<i64>,
    Valid(form): Valid<AdjustForm>,
) -> laravel::Result<Redirect> {
    let quantity = i32::try_from(form.new_quantity).unwrap_or(i32::MAX);
    atomically!(services::adjust_to(stock, quantity, Some(user.id), &form.note).await)?;
    Ok(back(&session, "盤點調整完成。"))
}

// ---------------------------------------------------------------- catalog

/// GET /warehouse/catalog
pub async fn catalog(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let warehouses: Vec<Warehouse> = Warehouse::query().order_by("code").get().await?;
    let products: Vec<InventoryProduct> = InventoryProduct::query().order_by("sku").get().await?;
    let materials: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(col("type").is_in(["material", "consumable"]) & InventoryProduct::active.eq(true))
        .order_by("sku")
        .get()
        .await?;
    let boms: Vec<BillOfMaterial> = BillOfMaterial::query().order_by("id").get().await?;
    let product_views: Vec<Value> = products
        .iter()
        .map(|product| {
            let rows: Vec<Value> = boms
                .iter()
                .filter(|b| b.product_id == product.id)
                .map(|b| json!({ "material_id": b.material_id, "quantity": b.quantity.to_string(), "scrap_rate": b.scrap_rate.to_string() }))
                .collect();
            let mut view = product_view(product);
            view["bom_empty"] = rows.is_empty().into();
            view["bom_rows"] = (0..rows.len().max(4)).map(|i| rows.get(i).cloned().unwrap_or(Value::Null)).collect::<Vec<_>>().into();
            view
        })
        .collect();
    Ok(view(
        "pages.warehouse.catalog",
        data! {
            page => page(&session, "catalog"),
            warehouses => warehouses.iter().map(warehouse_view).collect::<Vec<_>>(),
            products => product_views,
            materials => materials.iter().map(product_view).collect::<Vec<_>>(),
        },
    ))
}

/// PHP `alpha_dash:ascii`.
fn alpha_dash(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[laravel::input]
#[validate(authenticated)]
pub struct WarehouseForm {
    #[validate(required, max_length(16))]
    code: String,
    #[validate(required, max_length(128))]
    name: String,
    #[validate(required, max_length(64))]
    city: String,
}

/// POST /warehouse/catalog/warehouses
pub async fn store_warehouse(
    _: Authenticated<User>,
    session: Session,
    Valid(form): Valid<WarehouseForm>,
) -> laravel::Result<Redirect> {
    if !alpha_dash(&form.code) {
        return Err(invalid(
            "code",
            "The code field must only contain letters, numbers, dashes, and underscores.",
        ));
    }
    if Warehouse::query()
        .filter(Warehouse::code.eq(form.code.as_str()))
        .exists()
        .await?
    {
        return Err(invalid("code", "The code has already been taken."));
    }
    create!(Warehouse {
        code: form.code,
        name: form.name,
        city: form.city,
        active: true
    })
    .await?;
    Ok(back(&session, "倉庫已建立。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProductForm {
    #[validate(required, max_length(32))]
    sku: String,
    #[validate(required, max_length(160))]
    name: String,
    #[validate(required, max_length(64))]
    category: String,
    #[validate(required)]
    r#type: String,
    #[validate(required, max_length(16))]
    unit: String,
    #[validate(min_value(0), max_value(100_000_000))]
    unit_weight_grams: i64,
    #[validate(min_value(0), max_value(100_000_000))]
    minimum_stock: i64,
}

/// POST /warehouse/catalog/products
pub async fn store_product(
    _: Authenticated<User>,
    session: Session,
    Valid(form): Valid<ProductForm>,
) -> laravel::Result<Redirect> {
    if !alpha_dash(&form.sku) {
        return Err(invalid(
            "sku",
            "The sku field must only contain letters, numbers, dashes, and underscores.",
        ));
    }
    if !["material", "finished_good", "consumable"].contains(&form.r#type.as_str()) {
        return Err(invalid("type", "The selected type is invalid."));
    }
    if InventoryProduct::query()
        .filter(InventoryProduct::sku.eq(form.sku.as_str()))
        .exists()
        .await?
    {
        return Err(invalid("sku", "The sku has already been taken."));
    }
    create!(InventoryProduct {
        sku: form.sku,
        name: form.name,
        category: form.category,
        r#type: form.r#type,
        unit: form.unit,
        unit_weight_grams: i32::try_from(form.unit_weight_grams).unwrap_or(0),
        minimum_stock: i32::try_from(form.minimum_stock).unwrap_or(0),
        active: true,
    })
    .await?;
    Ok(back(&session, "品項已建立。"))
}

/// One row of a bracketed `items[n][…]` form.
#[derive(Clone, Debug, Default, Deserialize, laravel::validation::Validate)]
pub struct Row {
    #[serde(default)]
    material_id: Option<String>,
    #[serde(default)]
    inventory_product_id: Option<String>,
    #[serde(default)]
    quantity: Option<String>,
    #[serde(default)]
    requested_quantity: Option<String>,
    #[serde(default)]
    scrap_rate: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

fn filled(value: Option<&String>) -> Option<&str> {
    value.map(|v| v.trim()).filter(|v| !v.is_empty())
}

#[laravel::input]
#[validate(authenticated)]
pub struct BomForm {
    #[serde(default)]
    items: BTreeMap<String, Row>,
}

/// POST /warehouse/catalog/products/{product}/bom: replaces the finished good's BOM.
pub async fn update_bom(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<BomForm>,
) -> laravel::Result<Redirect> {
    let product = InventoryProduct::find(id).await?.or_abort(404)?;
    if product.r#type != "finished_good" {
        return Err(invalid("product", "只有成品可以設定 BOM。"));
    }
    let mut rows = Vec::new();
    for row in form.items.values() {
        let Some(material) = filled(row.material_id.as_ref()) else {
            continue;
        };
        let material: i64 = material
            .parse()
            .map_err(|_| invalid("items", "BOM 至少需要一項物料與單位用量。"))?;
        let Some(quantity) = filled(row.quantity.as_ref()) else {
            return Err(invalid("items", "BOM 至少需要一項物料與單位用量。"));
        };
        let quantity: laravel::numeric::Decimal = quantity
            .parse()
            .map_err(|_| invalid("items", "每單位用量必須是數字。"))?;
        let positive = quantity.to_f64().is_some_and(|q| q > 0.0 && q <= 1_000_000.0);
        if !positive {
            return Err(invalid("items", "每單位用量必須大於 0。"));
        }
        let scrap: laravel::numeric::Decimal = filled(row.scrap_rate.as_ref())
            .unwrap_or("0")
            .parse()
            .map_err(|_| invalid("items", "耗損率必須是數字。"))?;
        if !scrap.to_f64().is_some_and(|s| (0.0..=100.0).contains(&s)) {
            return Err(invalid("items", "耗損率必須介於 0 與 100 之間。"));
        }
        rows.push((material, quantity, scrap));
    }
    if rows.is_empty() {
        return Err(invalid("items", "BOM 至少需要一項物料與單位用量。"));
    }
    let mut ids: Vec<i64> = rows.iter().map(|(m, _, _)| *m).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != rows.len() {
        return Err(invalid("items", "同一物料不可重複出現在 BOM。"));
    }
    let valid = InventoryProduct::query()
        .filter(col("id").is_in(&ids) & col("type").is_in(["material", "consumable"]))
        .count()
        .await?;
    if valid != ids.len() as u64 {
        return Err(invalid("items", "BOM 僅能使用原料或耗材品項。"));
    }
    atomically!({
        BillOfMaterial::query()
            .filter(BillOfMaterial::product_id.eq(product.id))
            .delete()
            .await?;
        for (material, quantity, scrap) in &rows {
            create!(BillOfMaterial {
                product_id: product.id,
                material_id: *material,
                quantity: quantity.clone(),
                scrap_rate: scrap.clone()
            })
            .await?;
        }
        Ok(())
    })?;
    Ok(back(&session, &format!("{} 的 BOM 已更新。", product.sku)))
}

// ---------------------------------------------------------------- material requests

fn status_filter(request: &Request, allowed: &[&str]) -> laravel::Result<Option<String>> {
    match query_param(request)("status").filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(status) if allowed.contains(&status.as_str()) => Ok(Some(status)),
        Some(_) => Err(invalid("status", "The selected status is invalid.")),
    }
}

/// GET /warehouse/material-requests
pub async fn requests_index(_: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let status = status_filter(&request, &MATERIAL_REQUEST_STATUSES)?;
    let page_number = page_number(query_param(&request)("page").as_deref());
    let scoped = || {
        let query = MaterialRequest::query();
        match &status {
            Some(status) => query.filter(MaterialRequest::status.eq(status.as_str())),
            None => query,
        }
    };
    let total = scoped().count().await?;
    let rows: Vec<MaterialRequest> = scoped()
        .order_by(col("created_at").desc())
        .for_page(page_number, 25)
        .get()
        .await?;
    let users = super::issue::user_names(&rows.iter().map(|r| r.requested_by).collect::<Vec<_>>()).await?;
    let warehouses = warehouses_by_id(rows.iter().map(|r| r.warehouse_id)).await?;
    let counts = item_counts(&rows.iter().map(|r| r.id).collect::<Vec<_>>()).await?;
    let locale = crate::lang::locale(&session);
    let keep: Vec<(&str, String)> = status.iter().map(|s| ("status", s.clone())).collect();
    Ok(view(
        "pages.warehouse.material-requests.index",
        data! {
            page => page(&session, "material-requests"),
            status => status.clone().unwrap_or_default(),
            requests => rows.iter().map(|r| json!({
                "id": r.id,
                "number": r.number,
                "created_at": time(r.created_at, "Y/m/d H:i"),
                "requester": users.get(&r.requested_by),
                "department": r.department,
                "warehouse": warehouses.get(&r.warehouse_id).map(|w| w.name.clone()),
                "purpose": r.purpose,
                "needed_at": ymd(r.needed_at),
                "overdue": (is_past(r.needed_at) && !["issued", "cancelled", "rejected"].contains(&r.status.as_str())),
                "items": counts.get(&r.id).copied().unwrap_or(0),
                "status": r.status,
            })).collect::<Vec<_>>(),
            pager => pager(&locale, total, 25, page_number, "/warehouse/material-requests", &keep, None),
        },
    ))
}

async fn item_counts(ids: &[i64]) -> laravel::Result<HashMap<i64, i64>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let owners: Vec<i64> = laravel::db::table("material_request_items")
        .filter(col("material_request_id").is_in(ids))
        .pluck("material_request_id")
        .await?;
    let mut counts = HashMap::new();
    for id in owners {
        *counts.entry(id).or_insert(0) += 1;
    }
    Ok(counts)
}

async fn request_materials() -> laravel::Result<Vec<Value>> {
    let products: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true) & col("type").is_in(["material", "consumable"]))
        .order_by("sku")
        .get()
        .await?;
    Ok(products.iter().map(product_view).collect())
}

/// GET /warehouse/material-requests/create
pub async fn requests_create(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let now = cg_component::php::now();
    let in_three = now
        .checked_add(laravel::time::Span::new().days(3))
        .unwrap_or_else(|_| now.clone());
    Ok(view(
        "pages.warehouse.material-requests.create",
        data! {
            page => page(&session, "material-requests"),
            warehouses => active_warehouses().await?,
            products => request_materials().await?,
            today => iso(now.date()),
            default_needed => iso(in_three.date()),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MaterialRequestForm {
    warehouse_id: i64,
    #[validate(required, max_length(80))]
    department: String,
    #[validate(required, max_length(180))]
    purpose: String,
    #[validate(required)]
    needed_at: String,
    #[serde(default)]
    #[validate(max_length(2000))]
    notes: Option<String>,
    #[serde(default)]
    items: BTreeMap<String, Row>,
}

/// POST /warehouse/material-requests: a draft with its items.
pub async fn requests_store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<MaterialRequestForm>,
) -> laravel::Result<Redirect> {
    if !Warehouse::query()
        .filter(Warehouse::id.eq(form.warehouse_id))
        .exists()
        .await?
    {
        return Err(invalid("warehouse_id", "The selected warehouse id is invalid."));
    }
    let needed = date_input("needed_at", Some(&form.needed_at))?
        .ok_or_else(|| invalid("needed_at", "The needed at field is required."))?;
    if needed < today() {
        return Err(invalid(
            "needed_at",
            "The needed at field must be a date after or equal to today.",
        ));
    }
    let allowed: Vec<i64> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true) & col("type").is_in(["material", "consumable"]))
        .pluck(InventoryProduct::id)
        .await?;
    let mut items = Vec::new();
    // BTreeMap 的鍵是字串：依數字排序，保持表單的列順序
    let mut rows: Vec<(&String, &Row)> = form.items.iter().collect();
    rows.sort_by_key(|(key, _)| key.parse::<i64>().unwrap_or(i64::MAX));
    for (_, row) in rows {
        let Some(product) = filled(row.inventory_product_id.as_ref()) else {
            continue;
        };
        let product: i64 = product
            .parse()
            .map_err(|_| invalid("items", "請至少填寫一項物料與申請數量。"))?;
        if !allowed.contains(&product) {
            return Err(invalid("items", "The selected inventory product id is invalid."));
        }
        let Some(quantity) = filled(row.requested_quantity.as_ref()) else {
            return Err(invalid("items", "請至少填寫一項物料與申請數量。"));
        };
        let quantity: i32 = quantity
            .parse()
            .ok()
            .filter(|q| (1..=100_000_000).contains(q))
            .ok_or_else(|| invalid("items", "申請數量必須介於 1 與 100000000 之間。"))?;
        let note = filled(row.note.as_ref()).map(str::to_owned);
        if note.as_deref().is_some_and(|n| n.chars().count() > 180) {
            return Err(invalid("items", "明細備註不可超過 180 字。"));
        }
        items.push((product, quantity, note));
    }
    if items.is_empty() {
        return Err(invalid("items", "請至少填寫一項物料與申請數量。"));
    }
    let mut ids: Vec<i64> = items.iter().map(|(p, _, _)| *p).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != items.len() {
        return Err(invalid("items", "同一物料不可重複申請。"));
    }
    let now = cg_component::php::now();
    let number = format!(
        "MR-{}-{}",
        cg_component::php::date_format(&now, "ymd"),
        laravel::str::random(5).to_uppercase()
    );
    let notes = form
        .notes
        .clone()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty());
    let record = atomically!({
        let record = create!(MaterialRequest {
            number: number.clone(),
            requested_by: user.id,
            warehouse_id: form.warehouse_id,
            approved_by: None::<i64>,
            issued_by: None::<i64>,
            department: form.department.clone(),
            purpose: form.purpose.clone(),
            status: "draft",
            needed_at: needed,
            notes: notes.clone(),
            decision_note: None::<String>,
            submitted_at: None::<Timestamp>,
            approved_at: None::<Timestamp>,
            issued_at: None::<Timestamp>,
        })
        .await?;
        for (product, quantity, note) in &items {
            create!(MaterialRequestItem {
                material_request_id: record.id,
                inventory_product_id: *product,
                requested_quantity: *quantity,
                approved_quantity: 0,
                issued_quantity: 0,
                note: note.clone(),
            })
            .await?;
        }
        Ok(record)
    })?;
    session.flash("success", "物料申請草稿已建立。");
    Ok(Redirect::to(format!("/warehouse/material-requests/{}", record.id)))
}

/// GET /warehouse/material-requests/{materialRequest}
pub async fn requests_show(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<View> {
    let request = MaterialRequest::find(id).await?.or_abort(404)?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let products = products_by_id(items.iter().map(|i| i.inventory_product_id)).await?;
    let warehouse = Warehouse::find(request.warehouse_id).await?;
    let users = super::issue::user_names(&[request.requested_by]).await?;
    Ok(view(
        "pages.warehouse.material-requests.show",
        data! {
            page => page(&session, "material-requests"),
            request => json!({
                "id": request.id,
                "number": request.number,
                "purpose": request.purpose,
                "status": request.status,
                "requester": users.get(&request.requested_by),
                "department": request.department,
                "warehouse": warehouse.map(|w| w.name),
                "needed_at": ymd(request.needed_at),
                "notes": request.notes,
                "decision_note": request.decision_note,
                "can_cancel": (["draft", "submitted"].contains(&request.status.as_str()) && request.requested_by == user.id),
                "items": items.iter().map(|item| {
                    let product = products.get(&item.inventory_product_id);
                    let unit = product.map(|p| p.unit.clone()).unwrap_or_default();
                    json!({
                        "id": item.id,
                        "sku": product.map(|p| p.sku.clone()),
                        "product": product.map(|p| p.name.clone()),
                        "unit": unit,
                        "requested_raw": item.requested_quantity,
                        "requested": number(i64::from(item.requested_quantity)),
                        "approved": number(i64::from(item.approved_quantity)),
                        "issued": number(i64::from(item.issued_quantity)),
                        "note": item.note.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "—".to_owned()),
                    })
                }).collect::<Vec<_>>(),
            }),
        },
    ))
}

/// POST /warehouse/material-requests/{id}/submit
pub async fn requests_submit(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::submit_request(id).await)?;
    Ok(back(&session, "申請已送審。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApproveForm {
    #[serde(default)]
    approved_quantities: BTreeMap<String, String>,
}

/// POST /warehouse/material-requests/{id}/approve
pub async fn requests_approve(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<ApproveForm>,
) -> laravel::Result<Redirect> {
    if form.approved_quantities.is_empty() {
        return Err(invalid(
            "approved_quantities",
            "The approved quantities field is required.",
        ));
    }
    let mut approved = HashMap::new();
    for (key, value) in &form.approved_quantities {
        let item: i64 = key
            .parse()
            .map_err(|_| invalid("approved_quantities", "核准數量格式不正確。"))?;
        let quantity: i64 = value
            .trim()
            .parse()
            .ok()
            .filter(|q| *q >= 0)
            .ok_or_else(|| invalid(&format!("approved_quantities.{key}"), "核准數量必須是 0 以上的整數。"))?;
        approved.insert(item, quantity);
    }
    atomically!(services::approve_request(id, user.id, &approved).await)?;
    Ok(back(&session, "申請已核准，可由倉管執行領料。"))
}

/// POST /warehouse/material-requests/{id}/issue
pub async fn requests_issue(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::issue_request(id, user.id).await)?;
    Ok(back(&session, "領料完成，庫存已扣除並寫入異動帳。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RejectForm {
    #[validate(required, max_length(1000))]
    decision_note: String,
}

/// POST /warehouse/material-requests/{id}/reject
pub async fn requests_reject(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<RejectForm>,
) -> laravel::Result<Redirect> {
    atomically!(services::reject_request(id, user.id, &form.decision_note).await)?;
    Ok(back(&session, "申請已駁回。"))
}

/// POST /warehouse/material-requests/{id}/cancel
pub async fn requests_cancel(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::cancel_request(id, user.id).await)?;
    Ok(back(&session, "申請已取消。"))
}

// ---------------------------------------------------------------- production orders

/// GET /warehouse/production-orders: active orders first, then by due date.
pub async fn orders_index(_: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let status = status_filter(&request, &PRODUCTION_ORDER_STATUSES)?;
    let page_number = page_number(query_param(&request)("page").as_deref());
    let scoped = || {
        let query = ProductionOrder::query();
        match &status {
            Some(status) => query.filter(ProductionOrder::status.eq(status.as_str())),
            None => query,
        }
    };
    let total = scoped().count().await?;
    let mut rows: Vec<ProductionOrder> = scoped().order_by("due_date").order_by("id").get().await?;
    rows.sort_by_key(|o| (!["released", "in_progress"].contains(&o.status.as_str()), o.due_date));
    let start = usize::try_from((page_number - 1) * 25).unwrap_or(usize::MAX);
    let rows: Vec<ProductionOrder> = rows.into_iter().skip(start).take(25).collect();
    let products = products_by_id(rows.iter().map(|o| o.product_id)).await?;
    let warehouses = warehouses_by_id(rows.iter().map(|o| o.warehouse_id)).await?;
    let creators = super::issue::user_names(&rows.iter().map(|o| o.created_by).collect::<Vec<_>>()).await?;
    let locale = crate::lang::locale(&session);
    let keep: Vec<(&str, String)> = status.iter().map(|s| ("status", s.clone())).collect();
    Ok(view(
        "pages.warehouse.production-orders.index",
        data! {
            page => page(&session, "production-orders"),
            status => status.clone().unwrap_or_default(),
            orders => rows.iter().map(|o| {
                let product = products.get(&o.product_id);
                json!({
                    "id": o.id,
                    "number": o.number,
                    "creator": creators.get(&o.created_by),
                    "sku": product.map(|p| p.sku.clone()),
                    "product": product.map(|p| p.name.clone()),
                    "unit": product.map(|p| p.unit.clone()),
                    "warehouse": warehouses.get(&o.warehouse_id).map(|w| w.name.clone()),
                    "planned": number(i64::from(o.planned_quantity)),
                    "completed": number(i64::from(o.completed_quantity)),
                    "start": ymd(o.planned_start_date),
                    "due": ymd(o.due_date),
                    "overdue": (is_past(o.due_date) && !["completed", "cancelled"].contains(&o.status.as_str())),
                    "status": o.status,
                })
            }).collect::<Vec<_>>(),
            pager => pager(&locale, total, 25, page_number, "/warehouse/production-orders", &keep, None),
        },
    ))
}

/// GET /warehouse/production-orders/create: finished goods that have a BOM.
pub async fn orders_create(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let with_bom = laravel::db::table("bills_of_materials").select(["product_id"]);
    let products: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true) & col("type").eq("finished_good") & col("id").is_in(with_bom))
        .order_by("sku")
        .get()
        .await?;
    let now = cg_component::php::now();
    let in_week = now
        .checked_add(laravel::time::Span::new().days(7))
        .unwrap_or_else(|_| now.clone());
    Ok(view(
        "pages.warehouse.production-orders.create",
        data! {
            page => page(&session, "production-orders"),
            warehouses => active_warehouses().await?,
            products => products.iter().map(product_view).collect::<Vec<_>>(),
            today => iso(now.date()),
            default_due => iso(in_week.date()),
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct OrderForm {
    product_id: i64,
    warehouse_id: i64,
    #[validate(min_value(1), max_value(10_000_000))]
    planned_quantity: i64,
    #[validate(required)]
    planned_start_date: String,
    #[validate(required)]
    due_date: String,
    #[serde(default)]
    #[validate(max_length(2000))]
    notes: Option<String>,
}

/// POST /warehouse/production-orders
pub async fn orders_store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<OrderForm>,
) -> laravel::Result<Redirect> {
    let product = InventoryProduct::find(form.product_id)
        .await?
        .ok_or_else(|| invalid("product_id", "The selected product id is invalid."))?;
    if !Warehouse::query()
        .filter(Warehouse::id.eq(form.warehouse_id))
        .exists()
        .await?
    {
        return Err(invalid("warehouse_id", "The selected warehouse id is invalid."));
    }
    let start = date_input("planned_start_date", Some(&form.planned_start_date))?
        .ok_or_else(|| invalid("planned_start_date", "The planned start date field is required."))?;
    let due = date_input("due_date", Some(&form.due_date))?
        .ok_or_else(|| invalid("due_date", "The due date field is required."))?;
    if due < start {
        return Err(invalid(
            "due_date",
            "The due date field must be a date after or equal to planned start date.",
        ));
    }
    if product.r#type != "finished_good" {
        return Err(invalid("product_id", "製令品項必須是成品。"));
    }
    let now = cg_component::php::now();
    let order = create!(ProductionOrder {
        number: format!(
            "MO-{}-{}",
            cg_component::php::date_format(&now, "ymd"),
            laravel::str::random(5).to_uppercase()
        ),
        product_id: product.id,
        warehouse_id: form.warehouse_id,
        created_by: user.id,
        status: "draft",
        planned_quantity: i32::try_from(form.planned_quantity).unwrap_or(0),
        completed_quantity: 0,
        planned_start_date: start,
        due_date: due,
        released_at: None::<Timestamp>,
        started_at: None::<Timestamp>,
        completed_at: None::<Timestamp>,
        notes: form
            .notes
            .clone()
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty()),
    })
    .await?;
    session.flash("success", "製令草稿已建立。");
    Ok(Redirect::to(format!("/warehouse/production-orders/{}", order.id)))
}

/// GET /warehouse/production-orders/{id}: the frozen materials, or the current BOM before release.
pub async fn orders_show(_: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let order = ProductionOrder::find(id).await?.or_abort(404)?;
    let product = InventoryProduct::find(order.product_id).await?.or_abort(404)?;
    let warehouse = Warehouse::find(order.warehouse_id).await?;
    let materials: Vec<ProductionOrderMaterial> = ProductionOrderMaterial::query()
        .filter(ProductionOrderMaterial::production_order_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let rows: Vec<Value> = if materials.is_empty() {
        let bom: Vec<BillOfMaterial> = BillOfMaterial::query()
            .filter(BillOfMaterial::product_id.eq(product.id))
            .order_by("id")
            .get()
            .await?;
        let parts = products_by_id(bom.iter().map(|b| b.material_id)).await?;
        bom.iter()
            .map(|b| {
                json!({
                    "sku": parts.get(&b.material_id).map(|p| p.sku.clone()),
                    "name": parts.get(&b.material_id).map(|p| p.name.clone()),
                    "per_unit": trim_decimal(&b.quantity.to_string()),
                    "scrap": b.scrap_rate.to_string(),
                    "required": "發放時計算",
                    "consumed": "—",
                })
            })
            .collect()
    } else {
        let parts = products_by_id(materials.iter().map(|m| m.inventory_product_id)).await?;
        materials
            .iter()
            .map(|m| {
                json!({
                    "sku": parts.get(&m.inventory_product_id).map(|p| p.sku.clone()),
                    "name": parts.get(&m.inventory_product_id).map(|p| p.name.clone()),
                    "per_unit": trim_decimal(&m.quantity_per_unit.to_string()),
                    "scrap": m.scrap_rate.to_string(),
                    "required": number(i64::from(m.required_quantity)),
                    "consumed": number(i64::from(m.consumed_quantity)),
                })
            })
            .collect()
    };
    Ok(view(
        "pages.warehouse.production-orders.show",
        data! {
            page => page(&session, "production-orders"),
            order => json!({
                "id": order.id,
                "number": order.number,
                "status": order.status,
                "sku": product.sku,
                "product": product.name,
                "unit": product.unit,
                "warehouse": warehouse.map(|w| w.name),
                "planned": number(i64::from(order.planned_quantity)),
                "completed": number(i64::from(order.completed_quantity)),
                "remaining": order.planned_quantity - order.completed_quantity,
                "start": ymd(order.planned_start_date),
                "due": ymd(order.due_date),
                "notes": order.notes,
                "frozen": !materials.is_empty(),
                "rows": rows,
            }),
        },
    ))
}

/// POST /warehouse/production-orders/{id}/release
pub async fn orders_release(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::release_order(id).await)?;
    Ok(back(&session, "製令已發放，BOM 需求已凍結。"))
}

/// POST /warehouse/production-orders/{id}/start
pub async fn orders_start(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::start_order(id, user.id).await)?;
    Ok(back(&session, "製令已開工，物料已依 FEFO 扣庫。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CompleteForm {
    #[validate(min_value(1))]
    quantity: i64,
    #[serde(default)]
    #[validate(max_length(48))]
    batch_number: Option<String>,
}

/// POST /warehouse/production-orders/{id}/complete
pub async fn orders_complete(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<CompleteForm>,
) -> laravel::Result<Redirect> {
    let quantity = i32::try_from(form.quantity).unwrap_or(i32::MAX);
    atomically!(services::complete_order(id, user.id, quantity, form.batch_number.as_deref()).await)?;
    Ok(back(&session, "完工數量已入庫。"))
}

/// POST /warehouse/production-orders/{id}/cancel
pub async fn orders_cancel(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(services::cancel_order(id).await)?;
    Ok(back(&session, "製令已取消。"))
}

// ---------------------------------------------------------------- Linker

/// A service's field errors as a Linker validation response; other errors stay errors.
fn as_validation(error: laravel::Error) -> laravel::Result<LinkerResponse> {
    match error.downcast_ref::<InvalidInput>() {
        Some(input) => {
            let pairs: Vec<(String, String)> = input
                .errors()
                .iter()
                .filter_map(|(field, messages)| messages.first().map(|m| (field.clone(), m.clone())))
                .collect();
            Ok(LinkerResponse::validation(
                pairs.iter().map(|(f, m)| (f.as_str(), m.as_str())),
            ))
        }
        None => Err(error),
    }
}

/// The inventory and ledger pages' Linker (PHP `WarehouseLinker`): stateless.
#[derive(Default, Serialize, Deserialize)]
pub struct WarehouseLinker;

impl WarehouseLinker {
    fn inventory_results(warehouse: Option<i64>, q: &str, page: Option<i64>, fresh: bool) -> Action {
        let mut params = json!({ "mode": "inventory-results" });
        if let Some(warehouse) = warehouse {
            params["warehouse"] = warehouse.to_string().into();
        }
        if !q.trim().is_empty() {
            params["q"] = q.trim().into();
        }
        if let Some(page) = page {
            params["page"] = page.to_string().into();
        }
        super::issue::fragment("#warehouse-inventory-results", FRAGMENT, params, fresh)
    }

    /// `warehouse`, `q` and `page` (PHP `INVENTORY_FILTERS`).
    async fn filters(rules: &mut super::rules::Rules<'_>) -> laravel::Result<(Option<i64>, String, Option<i64>)> {
        let warehouse = rules.integer("warehouse", false);
        let q = rules.string("q", false, 80).unwrap_or_default();
        let page = rules.integer_between("page", false, 1, i64::MAX);
        if let Some(id) = warehouse
            && !Warehouse::query().filter(Warehouse::id.eq(id)).exists().await?
        {
            rules.fail("warehouse", "exists", &[]);
        }
        Ok((warehouse, q, page))
    }
}

impl LinkerComponent for WarehouseLinker {
    const ALIAS: &'static str = "warehouse";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["filterInventory", "filterMovements", "receive", "adjust"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/warehouse/inventory", "/warehouse/movements"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = crate::lang::linker_locale(context);
        let user: i64 = context.user.parse().unwrap_or_default();
        if user == 0 {
            return Ok(LinkerResponse::policy(&crate::lang::trans(
                &locale,
                "linker.unauthenticated",
                &[],
            )));
        }
        let mut rules = super::rules::Rules::new(&args, &locale);
        Ok(match method {
            "filterInventory" => {
                let (warehouse, q, _) = Self::filters(&mut rules).await?;
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                // 換條件一律回第一頁，不然停在第 3 頁可能整頁空白
                LinkerResponse::ok().then(Self::inventory_results(warehouse, &q, Some(1), false))
            }
            "filterMovements" => {
                let warehouse = rules.integer("warehouse", false);
                let product = rules.integer("product", false);
                let r#type = rules.string("type", false, 32);
                if let Some(id) = warehouse
                    && !Warehouse::query().filter(Warehouse::id.eq(id)).exists().await?
                {
                    rules.fail("warehouse", "exists", &[]);
                }
                if let Some(id) = product
                    && !InventoryProduct::query()
                        .filter(InventoryProduct::id.eq(id))
                        .exists()
                        .await?
                {
                    rules.fail("product", "exists", &[]);
                }
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let mut params = json!({ "mode": "movements-results", "page": "1" });
                if let Some(warehouse) = warehouse {
                    params["warehouse"] = warehouse.to_string().into();
                }
                if let Some(product) = product {
                    params["product"] = product.to_string().into();
                }
                if let Some(r#type) = r#type.filter(|t| !t.is_empty()) {
                    params["type"] = r#type.into();
                }
                LinkerResponse::ok().then(super::issue::fragment(
                    "#warehouse-movements-results",
                    FRAGMENT,
                    params,
                    false,
                ))
            }
            "receive" => {
                let warehouse_id = rules.integer("warehouse_id", true);
                let product_id = rules.integer("inventory_product_id", true);
                let batch = rules.string("batch_number", true, 48);
                let quantity = rules.integer_between("quantity", true, 1, 100_000_000);
                let expires = rules.string("expires_at", false, 32);
                let note = rules.string("note", false, 500).unwrap_or_default();
                let (warehouse, q, _) = Self::filters(&mut rules).await?;
                let (Some(warehouse_id), Some(product_id), Some(batch), Some(quantity)) =
                    (warehouse_id, product_id, batch, quantity)
                else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                // 留空的日期欄位送來的是 ""，直接寫進 date 欄位 PostgreSQL 會拒絕
                let result = match date_input("expires_at", expires.as_deref()) {
                    Ok(expires) => do_receive(user, warehouse_id, product_id, &batch, quantity, expires, &note).await,
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    return as_validation(error);
                }
                LinkerResponse::ok()
                    .then(Action::toast("success", "入庫完成，庫存異動已記錄。"))
                    .then(Action::reset(Some("#warehouse-receive-form")))
                    .then(Self::inventory_results(warehouse, &q, Some(1), true))
            }
            _ => {
                let stock = rules.integer("stock", true);
                let quantity = rules.integer_between("new_quantity", true, 0, 100_000_000);
                let note = rules.string("note", true, 500);
                let (warehouse, q, page) = Self::filters(&mut rules).await?;
                let (Some(stock), Some(quantity), Some(note)) = (stock, quantity, note) else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let quantity = i32::try_from(quantity).unwrap_or(i32::MAX);
                if let Err(error) = atomically!(services::adjust_to(stock, quantity, Some(user), &note).await) {
                    return as_validation(error);
                }
                // 停在原本那一頁：調整的那一列還在畫面上
                LinkerResponse::ok()
                    .then(Action::toast("success", "盤點調整完成。"))
                    .then(Self::inventory_results(warehouse, &q, page, true))
            }
        })
    }
}
