//! PHP `WarehouseManagementSeeder`: seeds the central warehouse, raw materials / finished good,
//! opening stock + movements and BOM for the industrial IoT gateway.
//!
//! ```text
//! cargo run -- db:seed warehouse_management
//! ```

use laravel::db::seeder;
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::time::civil::Date;

use crate::models::{BillOfMaterial, InventoryProduct, StockMovement, Warehouse, WarehouseStock};

/// (sku, name, category, type, unit, unit_weight_grams, minimum_stock)
type ProductSeed = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i32,
    i32,
);

const PRODUCTS: [ProductSeed; 5] = [
    ("MAT-PCB-IOT", "IoT 控制板", "電子料", "material", "片", 85, 100),
    ("MAT-CASE-AL", "鋁合金外殼", "機構料", "material", "組", 420, 80),
    ("MAT-POWER-24", "24V 電源模組", "電子料", "material", "組", 180, 80),
    ("CON-PACK-IOT", "IoT 成品包材", "包裝耗材", "consumable", "套", 95, 150),
    (
        "FG-IOT-HUB",
        "工業 IoT 邊緣閘道器",
        "IoT 成品",
        "finished_good",
        "台",
        980,
        30,
    ),
];

const OPENING_STOCKS: [(&str, &str, i32); 4] = [
    ("MAT-PCB-IOT", "OPEN-PCB-2609", 500),
    ("MAT-CASE-AL", "OPEN-CASE-2609", 320),
    ("MAT-POWER-24", "OPEN-PWR-2609", 350),
    ("CON-PACK-IOT", "OPEN-PACK-2609", 600),
];

const BOM_LINES: [(&str, i64, i64); 4] = [
    ("MAT-PCB-IOT", 1, 2),
    ("MAT-CASE-AL", 1, 1),
    ("MAT-POWER-24", 1, 2),
    ("CON-PACK-IOT", 1, 0),
];

#[seeder(without_events)]
pub async fn warehouse_management() -> laravel::Result<()> {
    let warehouse = Warehouse::update_or_create(
        Warehouse::code.eq("TPE-01"),
        create!(Warehouse {
            name: "台北中央倉",
            city: "台北",
            active: true,
            ..
        }),
    )
    .await?;

    let mut product_ids = Vec::new();
    for (sku, name, category, kind, unit, unit_weight_grams, minimum_stock) in PRODUCTS {
        let product = InventoryProduct::update_or_create(
            InventoryProduct::sku.eq(sku),
            create!(InventoryProduct {
                name,
                category,
                r#type: kind,
                unit,
                unit_weight_grams,
                minimum_stock,
                active: true,
                ..
            }),
        )
        .await?;
        product_ids.push((sku, product.id));
    }

    for sku in ["CG-ROUTER-X1", "CG-SWITCH-24", "CG-SENSOR-T", "CG-UPS-1500"] {
        InventoryProduct::query()
            .filter(InventoryProduct::sku.eq(sku))
            .update()
            .r#type("finished_good")
            .minimum_stock(10)
            .await?;
    }
    InventoryProduct::query()
        .filter(InventoryProduct::sku.eq("CG-CABLE-C6"))
        .update()
        .r#type("consumable")
        .minimum_stock(20)
        .await?;

    let product_id = |sku: &str| {
        product_ids
            .iter()
            .find(|(k, _)| *k == sku)
            .map(|(_, id)| *id)
            .unwrap_or_default()
    };

    for (sku, batch, quantity) in OPENING_STOCKS {
        let pid = product_id(sku);
        let stock = WarehouseStock::update_or_create(
            WarehouseStock::warehouse_id.eq(warehouse.id)
                & WarehouseStock::inventory_product_id.eq(pid)
                & WarehouseStock::batch_number.eq(batch),
            create!(WarehouseStock {
                quantity,
                reserved_quantity: 0,
                expires_at: None::<Date>,
                ..
            }),
        )
        .await?;

        let number = format!("OPEN-{batch}");
        StockMovement::first_or_create(
            StockMovement::number.eq(number.as_str()),
            create!(StockMovement {
                warehouse_id: warehouse.id,
                inventory_product_id: pid,
                warehouse_stock_id: Some(stock.id),
                created_by: None::<i64>,
                r#type: "receipt",
                batch_number: batch,
                quantity_delta: quantity,
                balance_after: quantity,
                reference_type: None::<String>,
                reference_id: None::<i64>,
                note: Some("系統導入期初庫存"),
                occurred_at: laravel::now(),
                ..
            }),
        )
        .await?;
    }

    let finished_id = product_id("FG-IOT-HUB");
    for (material_sku, quantity, scrap_rate) in BOM_LINES {
        BillOfMaterial::update_or_create(
            BillOfMaterial::product_id.eq(finished_id) & BillOfMaterial::material_id.eq(product_id(material_sku)),
            create!(BillOfMaterial {
                quantity: Decimal::from(quantity),
                scrap_rate: Decimal::from(scrap_rate),
                ..
            }),
        )
        .await?;
    }

    Ok(())
}
