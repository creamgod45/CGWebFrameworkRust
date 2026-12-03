use laravel::db::col;
use laravel::model::create;

use super::{Entry, Reference, expect, invalid, issue, receive, today};
use crate::models::{
    BillOfMaterial, InventoryProduct, ProductionOrder, ProductionOrderMaterial, Warehouse, WarehouseStock,
};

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
