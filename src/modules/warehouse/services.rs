//! PHP `App\Services\Warehouse\{InventoryService, MaterialRequestService, ProductionService}`.
//!
//! Every state change locks its rows and runs inside a transaction (the callers wrap these in
//! [`atomically`]). A business rule that fails returns an [`InvalidInput`] error, which rolls the
//! transaction back like PHP's `ValidationException`; form posts redirect back with it, and the
//! Linker turns it into field errors.

use laravel::db::col;
use laravel::model::create;
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;

use crate::models::{
    BillOfMaterial, InventoryProduct, MaterialRequest, MaterialRequestItem, ProductionOrder, ProductionOrderMaterial,
    StockMovement, Warehouse, WarehouseStock,
};

/// A field error that rolls the transaction back.
pub fn invalid(field: &str, message: impl Into<String>) -> laravel::Error {
    InvalidInput::new().with(field, message.into()).into()
}

/// Runs the body in a transaction, retried up to 3 times on deadlocks (PHP `DB::transaction(…, 3)`).
/// An `Err` from the body rolls everything back.
macro_rules! atomically {
    ($body:expr) => {
        laravel::db::transaction_with_attempts(3, async |_| $body).await
    };
}
pub(crate) use atomically;

/// Today in the app's time zone.
pub fn today() -> Date {
    cg_component::php::now().date()
}

/// A source document a movement points at (PHP morph class and key).
#[derive(Clone, Copy)]
pub struct Reference<'a> {
    pub class: &'a str,
    pub id: i64,
}

impl<'a> Reference<'a> {
    pub const fn material_request(id: i64) -> Self {
        Self {
            class: "App\\Models\\MaterialRequest",
            id,
        }
    }

    pub const fn production_order(id: i64) -> Self {
        Self {
            class: "App\\Models\\ProductionOrder",
            id,
        }
    }
}

/// What a movement records besides the stock and quantity.
#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub user: Option<i64>,
    pub note: &'a str,
    pub reference: Option<Reference<'a>>,
    pub r#type: &'a str,
}

/// Writes one ledger row with the batch's balance after the change.
async fn record(stock: &WarehouseStock, delta: i32, entry: Entry<'_>) -> laravel::Result<()> {
    let now = cg_component::php::now();
    create!(StockMovement {
        warehouse_id: stock.warehouse_id,
        inventory_product_id: stock.inventory_product_id,
        warehouse_stock_id: Some(stock.id),
        created_by: entry.user,
        number: format!(
            "MV-{}-{}",
            cg_component::php::date_format(&now, "ymdHis"),
            laravel::str::random(6).to_uppercase()
        ),
        r#type: entry.r#type,
        batch_number: stock.batch_number.clone(),
        quantity_delta: delta,
        balance_after: stock.quantity,
        reference_type: entry.reference.map(|r| r.class.to_owned()),
        reference_id: entry.reference.map(|r| r.id),
        note: Some(entry.note.trim().to_owned()).filter(|note| !note.is_empty()),
        occurred_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn reload(id: i64) -> laravel::Result<WarehouseStock> {
    WarehouseStock::find(id).await?.ok_or_else(|| laravel::abort(404))
}

/// Receives stock into a batch. The same batch number with a different expiry date is refused.
pub async fn receive(
    warehouse: &Warehouse,
    product: &InventoryProduct,
    quantity: i32,
    batch: &str,
    expires_at: Option<Date>,
    entry: Entry<'_>,
) -> laravel::Result<WarehouseStock> {
    if quantity < 1 {
        return Err(invalid("quantity", "入庫數量必須大於 0。"));
    }
    let existing = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse.id)
                & WarehouseStock::inventory_product_id.eq(product.id)
                & WarehouseStock::batch_number.eq(batch),
        )
        .lock_for_update()
        .first()
        .await?;
    let stock = match existing {
        None => {
            create!(WarehouseStock {
                warehouse_id: warehouse.id,
                inventory_product_id: product.id,
                batch_number: batch.to_owned(),
                quantity: 0,
                reserved_quantity: 0,
                expires_at: expires_at,
            })
            .await?
        }
        Some(stock) => {
            if expires_at.is_some() && stock.expires_at != expires_at {
                return Err(invalid("batch_number", "相同批號已存在，但有效日期不同。"));
            }
            stock
        }
    };
    WarehouseStock::query()
        .filter(WarehouseStock::id.eq(stock.id))
        .increment(WarehouseStock::quantity, quantity)
        .await?;
    let stock = reload(stock.id).await?;
    record(&stock, quantity, entry).await?;
    Ok(stock)
}

/// Issues stock FEFO: unexpired batches with the earliest expiry first, batches without expiry
/// last, then the oldest. Returns `(stock id, batch, quantity)` per batch taken.
pub async fn issue(
    warehouse: &Warehouse,
    product: &InventoryProduct,
    quantity: i32,
    entry: Entry<'_>,
) -> laravel::Result<Vec<(i64, String, i32)>> {
    if quantity < 1 {
        return Err(invalid("quantity", "領料數量必須大於 0。"));
    }
    // PostgreSQL 的 ASC 本來就把 NULL 排最後：等同 PHP 的 case when expires_at is null then 1 else 0
    let stocks: Vec<WarehouseStock> = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse.id)
                & WarehouseStock::inventory_product_id.eq(product.id)
                & col("quantity").gt(col("reserved_quantity"))
                & (col("expires_at").is_null() | col("expires_at").ge(today())),
        )
        .order_by(col("expires_at").asc())
        .order_by(col("created_at").asc())
        .lock_for_update()
        .get()
        .await?;
    let available: i32 = stocks.iter().map(WarehouseStock::available_quantity).sum();
    if available < quantity {
        return Err(invalid(
            "stock",
            format!(
                "{} {} 可用庫存僅 {available} {}，需求為 {quantity} {}。",
                product.sku, product.name, product.unit, product.unit
            ),
        ));
    }
    let mut remaining = quantity;
    let mut allocations = Vec::new();
    for stock in stocks {
        let taken = remaining.min(stock.available_quantity());
        if taken < 1 {
            continue;
        }
        WarehouseStock::query()
            .filter(WarehouseStock::id.eq(stock.id))
            .decrement(WarehouseStock::quantity, taken)
            .await?;
        let stock = reload(stock.id).await?;
        record(&stock, -taken, entry).await?;
        allocations.push((stock.id, stock.batch_number.clone(), taken));
        remaining -= taken;
        if remaining == 0 {
            break;
        }
    }
    Ok(allocations)
}

/// A stock count: sets the batch to `new_quantity` and records the difference.
pub async fn adjust_to(
    stock_id: i64,
    new_quantity: i32,
    user: Option<i64>,
    note: &str,
) -> laravel::Result<WarehouseStock> {
    let locked = WarehouseStock::query()
        .filter(WarehouseStock::id.eq(stock_id))
        .lock_for_update()
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    if new_quantity < locked.reserved_quantity {
        return Err(invalid(
            "new_quantity",
            format!("盤點後數量不可低於已保留數量 {}。", locked.reserved_quantity),
        ));
    }
    let delta = new_quantity - locked.quantity;
    if delta == 0 {
        return Err(invalid("new_quantity", "盤點數量與目前庫存相同。"));
    }
    let mut locked = locked;
    laravel::model::update!(locked { quantity: new_quantity }).await?;
    record(
        &locked,
        delta,
        Entry {
            user,
            note,
            reference: None,
            r#type: "adjustment",
        },
    )
    .await?;
    reload(locked.id).await
}

// ---------------------------------------------------------------- material requests

async fn lock_request(id: i64) -> laravel::Result<MaterialRequest> {
    MaterialRequest::query()
        .filter(MaterialRequest::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

fn expect(status: &str, allowed: &[&str], message: &str) -> laravel::Result<()> {
    if allowed.contains(&status) {
        Ok(())
    } else {
        Err(invalid("status", message))
    }
}

pub async fn submit_request(id: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["draft"], "只有草稿可以送審。")?;
    if !MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .exists()
        .await?
    {
        return Err(invalid("items", "申請單至少需要一項物料。"));
    }
    laravel::model::update!(request {
        status: "submitted",
        submitted_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Approves with per-item quantities (missing ones approve the requested quantity).
pub async fn approve_request(
    id: i64,
    approver: i64,
    approved: &std::collections::HashMap<i64, i64>,
) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["submitted"], "只有待審核申請可以核准。")?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .lock_for_update()
        .get()
        .await?;
    let mut total = 0;
    for mut item in items {
        let quantity = approved
            .get(&item.id)
            .copied()
            .unwrap_or_else(|| i64::from(item.requested_quantity));
        if quantity < 0 || quantity > i64::from(item.requested_quantity) {
            return Err(invalid(
                &format!("approved_quantities.{}", item.id),
                "核准數量必須介於 0 與申請數量之間。",
            ));
        }
        let quantity = i32::try_from(quantity).unwrap_or(0);
        laravel::model::update!(item {
            approved_quantity: quantity
        })
        .await?;
        total += quantity;
    }
    if total < 1 {
        return Err(invalid("approved_quantities", "至少需核准一項物料。"));
    }
    laravel::model::update!(request {
        status: "approved",
        approved_by: Some(approver),
        approved_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Issues every approved item from the request's warehouse and marks it issued.
pub async fn issue_request(id: i64, issuer: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["approved"], "只有已核准申請可以領料。")?;
    let warehouse = Warehouse::find(request.warehouse_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let note = format!("物料申請 {}", request.number);
    for mut item in items {
        if item.approved_quantity < 1 {
            continue;
        }
        let product = InventoryProduct::find(item.inventory_product_id)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let entry = Entry {
            user: Some(issuer),
            note: &note,
            reference: Some(Reference::material_request(id)),
            r#type: "material_issue",
        };
        issue(&warehouse, &product, item.approved_quantity, entry).await?;
        let approved = item.approved_quantity;
        laravel::model::update!(item {
            issued_quantity: approved
        })
        .await?;
    }
    laravel::model::update!(request {
        status: "issued",
        issued_by: Some(issuer),
        issued_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

pub async fn reject_request(id: i64, approver: i64, note: &str) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["submitted"], "只有待審核申請可以駁回。")?;
    laravel::model::update!(request {
        status: "rejected",
        approved_by: Some(approver),
        approved_at: Some(laravel::now()),
        decision_note: Some(note.to_owned()),
    })
    .await?;
    Ok(())
}

/// Only the requester may cancel, while it's a draft or waiting for review.
pub async fn cancel_request(id: i64, user: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    laravel::abort_unless(request.requested_by == user, 403)?;
    expect(&request.status, &["draft", "submitted"], "此申請單目前無法取消。")?;
    laravel::model::update!(request { status: "cancelled" }).await?;
    Ok(())
}

// ---------------------------------------------------------------- production orders

async fn lock_order(id: i64) -> laravel::Result<ProductionOrder> {
    ProductionOrder::query()
        .filter(ProductionOrder::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

fn decimal(value: &laravel::numeric::Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

/// Releases a draft: expands the BOM into a frozen material list after checking stock.
pub async fn release_order(id: i64) -> laravel::Result<()> {
    let mut order = lock_order(id).await?;
    expect(&order.status, &["draft"], "只有草稿製令可以發放。")?;
    let bom: Vec<BillOfMaterial> = BillOfMaterial::query()
        .filter(BillOfMaterial::product_id.eq(order.product_id))
        .order_by("id")
        .get()
        .await?;
    if bom.is_empty() {
        return Err(invalid("bom", "成品尚未設定 BOM，無法發放製令。"));
    }
    ProductionOrderMaterial::query()
        .filter(ProductionOrderMaterial::production_order_id.eq(id))
        .delete()
        .await?;
    for item in bom {
        let required =
            (decimal(&item.quantity) * f64::from(order.planned_quantity) * (1.0 + decimal(&item.scrap_rate) / 100.0))
                .ceil() as i32;
        let stocks: Vec<WarehouseStock> = WarehouseStock::query()
            .filter(
                WarehouseStock::warehouse_id.eq(order.warehouse_id)
                    & WarehouseStock::inventory_product_id.eq(item.material_id)
                    & (col("expires_at").is_null() | col("expires_at").ge(today())),
            )
            .get()
            .await?;
        let available: i32 = stocks.iter().map(|s| s.quantity - s.reserved_quantity).sum();
        if available < required {
            let material = InventoryProduct::find(item.material_id)
                .await?
                .ok_or_else(|| laravel::abort(404))?;
            return Err(invalid(
                "stock",
                format!(
                    "{} {} 可用庫存僅 {available} {}，製令需求 {required} {}。",
                    material.sku, material.name, material.unit, material.unit
                ),
            ));
        }
        create!(ProductionOrderMaterial {
            production_order_id: id,
            inventory_product_id: item.material_id,
            quantity_per_unit: item.quantity.clone(),
            scrap_rate: item.scrap_rate.clone(),
            required_quantity: required,
            consumed_quantity: 0,
        })
        .await?;
    }
    laravel::model::update!(order {
        status: "released",
        released_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Starts production: consumes every frozen material FEFO.
pub async fn start_order(id: i64, user: i64) -> laravel::Result<()> {
    let mut order = lock_order(id).await?;
    expect(&order.status, &["released"], "只有已發放製令可以開工。")?;
    let warehouse = Warehouse::find(order.warehouse_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let materials: Vec<ProductionOrderMaterial> = ProductionOrderMaterial::query()
        .filter(ProductionOrderMaterial::production_order_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let note = format!("製令 {} 投料", order.number);
    for mut material in materials {
        let product = InventoryProduct::find(material.inventory_product_id)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let entry = Entry {
            user: Some(user),
            note: &note,
            reference: Some(Reference::production_order(id)),
            r#type: "production_consume",
        };
        issue(&warehouse, &product, material.required_quantity, entry).await?;
        let required = material.required_quantity;
        laravel::model::update!(material {
            consumed_quantity: required
        })
        .await?;
    }
    laravel::model::update!(order {
        status: "in_progress",
        started_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Reports finished quantity into stock; completes the order once the plan is met.
pub async fn complete_order(id: i64, user: i64, quantity: i32, batch: Option<&str>) -> laravel::Result<()> {
    let mut order = lock_order(id).await?;
    expect(&order.status, &["in_progress"], "只有生產中的製令可以報工入庫。")?;
    let remaining = order.planned_quantity - order.completed_quantity;
    if quantity < 1 || quantity > remaining {
        return Err(invalid(
            "quantity",
            format!("完工數量必須介於 1 與剩餘數量 {remaining} 之間。"),
        ));
    }
    let warehouse = Warehouse::find(order.warehouse_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let product = InventoryProduct::find(order.product_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let batch = batch
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map_or_else(|| format!("WO-{}", order.number), str::to_owned);
    let note = format!("製令 {} 完工入庫", order.number);
    let entry = Entry {
        user: Some(user),
        note: &note,
        reference: Some(Reference::production_order(id)),
        r#type: "production_output",
    };
    receive(&warehouse, &product, quantity, &batch, None, entry).await?;
    let completed = order.completed_quantity + quantity;
    let done = completed >= order.planned_quantity;
    laravel::model::update!(order {
        completed_quantity: completed,
        status: if done { "completed" } else { "in_progress" },
        completed_at: done.then(laravel::now),
    })
    .await?;
    Ok(())
}

pub async fn cancel_order(id: i64) -> laravel::Result<()> {
    let mut order = lock_order(id).await?;
    expect(&order.status, &["draft", "released"], "已開工或已完成的製令不可取消。")?;
    laravel::model::update!(order { status: "cancelled" }).await?;
    Ok(())
}
