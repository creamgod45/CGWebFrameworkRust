use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::view::View;
use serde_json::{Value, json};

use crate::actions::warehouse::{self, atomically, invalid};
use crate::models::{
    BillOfMaterial, InventoryProduct, PRODUCTION_ORDER_STATUSES, ProductionOrder, ProductionOrderMaterial, User,
    Warehouse,
};
use crate::pagination::{page_number, pager};

use super::{StatusPageQuery, status_filter};
use crate::modules::warehouse::{active_warehouses, iso};

use super::date_input;
use crate::modules::warehouse::{
    back, is_past, number, page, product_view, products_by_id, trim_decimal, warehouses_by_id, ymd,
};

// ---------------------------------------------------------------- production orders

/// GET /warehouse/production-orders: active orders first, then by due date.
pub async fn orders_index(
    _: Authenticated<User>,
    session: Session,
    Query(query): Query<StatusPageQuery>,
) -> laravel::Result<View> {
    let status = status_filter(query.status.as_deref(), &PRODUCTION_ORDER_STATUSES)?;
    let page_number = page_number(query.page.as_deref());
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
    let creators = crate::modules::issue::user_names(&rows.iter().map(|o| o.created_by).collect::<Vec<_>>()).await?;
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
    atomically!(warehouse::release_order(id).await)?;
    Ok(back(&session, "製令已發放，BOM 需求已凍結。"))
}

/// POST /warehouse/production-orders/{id}/start
pub async fn orders_start(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::start_order(id, user.id).await)?;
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
    atomically!(warehouse::complete_order(id, user.id, quantity, form.batch_number.as_deref()).await)?;
    Ok(back(&session, "完工數量已入庫。"))
}

/// POST /warehouse/production-orders/{id}/cancel
pub async fn orders_cancel(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::cancel_order(id).await)?;
    Ok(back(&session, "製令已取消。"))
}
