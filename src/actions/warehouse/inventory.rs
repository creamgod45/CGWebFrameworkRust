use laravel::db::col;
use laravel::model::create;
use laravel::time::civil::Date;

use super::{Entry, invalid, today};
use crate::models::{InventoryProduct, StockMovement, Warehouse, WarehouseStock};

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

/// Loads the source records and applies a user initiated receipt in one transaction.
pub async fn receive_for_user(
    user: i64,
    warehouse_id: i64,
    product_id: i64,
    batch: &str,
    quantity: i64,
    expires_at: Option<Date>,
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
        receive(
            &warehouse,
            &product,
            quantity,
            &batch,
            expires_at,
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
