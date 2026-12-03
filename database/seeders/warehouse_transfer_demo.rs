//! PHP `WarehouseTransferDemoSeeder`: the cross-warehouse transfer demo's warehouses, products and
//! stock batches. Upserts by natural key, so it can run on the PHP app's database repeatedly.
//!
//! ```text
//! cargo run -- db:seed warehouse_transfer_demo
//! ```

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::Date;

use crate::models::{InventoryProduct, Warehouse, WarehouseStock};

const WAREHOUSES: [(&str, &str, &str); 3] = [
    ("TPE-01", "台北中央倉", "台北"),
    ("TXG-01", "台中轉運倉", "台中"),
    ("KHH-01", "高雄南區倉", "高雄"),
];

const PRODUCTS: [(&str, &str, &str, &str, i32); 5] = [
    ("CG-ROUTER-X1", "企業級邊緣路由器 X1", "網路設備", "台", 1800),
    ("CG-SWITCH-24", "24 埠 PoE 交換器", "網路設備", "台", 3200),
    ("CG-SENSOR-T", "低溫倉儲感測器", "IoT", "盒", 240),
    ("CG-CABLE-C6", "CAT6 網路線 10m", "耗材", "箱", 12500),
    ("CG-UPS-1500", "UPS 不斷電系統 1500VA", "電力設備", "台", 11800),
];

/// (倉庫代碼, SKU, 批號, 數量, 保留量, 到期日)
type StockRow = (&'static str, &'static str, &'static str, i32, i32, Option<&'static str>);

const STOCKS: [StockRow; 9] = [
    ("TPE-01", "CG-ROUTER-X1", "TPE-RX1-2608", 86, 8, None),
    ("TPE-01", "CG-SWITCH-24", "TPE-SW24-2607", 42, 4, None),
    ("TPE-01", "CG-SENSOR-T", "TPE-ST-2609", 180, 12, Some("2028-09-30")),
    ("TXG-01", "CG-ROUTER-X1", "TXG-RX1-2606", 35, 2, None),
    ("TXG-01", "CG-CABLE-C6", "TXG-C6-2608", 72, 5, None),
    ("TXG-01", "CG-UPS-1500", "TXG-UPS-2605", 16, 1, None),
    ("KHH-01", "CG-SWITCH-24", "KHH-SW24-2608", 28, 3, None),
    ("KHH-01", "CG-SENSOR-T", "KHH-ST-2610", 95, 7, Some("2028-10-31")),
    ("KHH-01", "CG-CABLE-C6", "KHH-C6-2607", 54, 6, None),
];

#[seeder(without_events)]
pub async fn warehouse_transfer_demo() -> laravel::Result<()> {
    let mut warehouses = Vec::new();
    for (code, name, city) in WAREHOUSES {
        let warehouse = Warehouse::update_or_create(
            Warehouse::code.eq(code),
            create!(Warehouse {
                name,
                city,
                active: true,
                ..
            }),
        )
        .await?;
        warehouses.push((code, warehouse.id));
    }

    let mut products = Vec::new();
    for (sku, name, category, unit, unit_weight_grams) in PRODUCTS {
        let product = InventoryProduct::update_or_create(
            InventoryProduct::sku.eq(sku),
            create!(InventoryProduct {
                name,
                category,
                unit,
                unit_weight_grams,
                active: true,
                ..
            }),
        )
        .await?;
        products.push((sku, product.id));
    }

    let id = |list: &[(&str, i64)], key: &str| {
        list.iter()
            .find(|(k, _)| *k == key)
            .map(|(_, id)| *id)
            .unwrap_or_default()
    };

    for (warehouse, sku, batch_number, quantity, reserved_quantity, expires_at) in STOCKS {
        let expires_at = expires_at
            .map(str::parse::<Date>)
            .transpose()
            .map_err(|error| laravel::Error::msg(error.to_string()))?;
        WarehouseStock::update_or_create(
            WarehouseStock::warehouse_id.eq(id(&warehouses, warehouse))
                & WarehouseStock::inventory_product_id.eq(id(&products, sku))
                & WarehouseStock::batch_number.eq(batch_number),
            create!(WarehouseStock {
                quantity,
                reserved_quantity,
                expires_at,
                ..
            }),
        )
        .await?;
    }

    Ok(())
}
