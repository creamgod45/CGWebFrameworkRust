//! Feature tests for Warehouse Management (catalog, inventory, movements, material requests,
//! production orders, seeders, and stateless cross-warehouse transfer).

use app::models::{
    BillOfMaterial, InventoryProduct, MaterialRequest, MaterialRequestItem, ProductionOrder, StockMovement, User,
    Warehouse, WarehouseStock,
};
use app::seeders;
use cg_component::runtime::endpoints;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn make_user(name: &str, email: &str) -> laravel::Result<User> {
    create!(User {
        name,
        username: Some(name),
        email,
        email_verified_at: Some(laravel::now()),
        password: "password",
    })
    .await
}

#[laravel::test]
async fn warehouse_seeders_dashboard_catalog_and_inventory_flows(app: Application) -> laravel::Result<()> {
    let user = make_user("wh_user", "wh_user@example.com").await?;

    // Guest redirected.
    app.get("/warehouse").await.assert_redirect_to("/login");

    // Seeders populate warehouses, products, opening stocks, movements, and BOM idempotently.
    app.seed(seeders::warehouse_transfer_demo).await;
    app.seed(seeders::warehouse_management).await;
    app.seed(seeders::warehouse_management).await;

    assert!(Warehouse::query().filter(Warehouse::code.eq("TPE-01")).exists().await?);
    assert!(
        InventoryProduct::query()
            .filter(InventoryProduct::sku.eq("FG-IOT-HUB"))
            .exists()
            .await?
    );
    assert_eq!(BillOfMaterial::query().count().await?, 4);

    // Progressive-loading pages render their auto-load shells, and their fragments deliver live data.
    app.get("/warehouse")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("倉儲與生產營運總覽");
    app.post(endpoints::render_url())
        .acting_as(&user)
        .with_session(json!({ "cg_render_before": ["w1"] }))
        .form(json!({
            "name": "warehouse",
            "method": "components",
            "key": "w1",
            "params[mode]": "dashboard",
        }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("台北中央倉"));

    app.get("/warehouse/inventory").acting_as(&user).await.assert_ok();
    app.post(endpoints::render_url())
        .acting_as(&user)
        .with_session(json!({ "cg_render_before": ["w2"] }))
        .form(json!({
            "name": "warehouse",
            "method": "components",
            "key": "w2",
            "params[mode]": "inventory",
        }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("OPEN-PCB-2609"));

    app.get("/warehouse/movements").acting_as(&user).await.assert_ok();
    app.post(endpoints::render_url())
        .acting_as(&user)
        .with_session(json!({ "cg_render_before": ["w3"] }))
        .form(json!({
            "name": "warehouse",
            "method": "components",
            "key": "w3",
            "params[mode]": "movements",
        }))
        .await
        .assert_ok()
        .assert_json_path_where("html", |html: String| html.contains("OPEN-OPEN-PCB-2609"));

    app.get("/warehouse/catalog")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("FG-IOT-HUB");
    app.get("/test/stateless-transfer")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("TPE-01");

    // Create a new warehouse and a new product via Catalog routes.
    app.post("/warehouse/catalog/warehouses")
        .acting_as(&user)
        .form([("code", "HSZ-01"), ("name", "新竹研發倉"), ("city", "新竹")])
        .await
        .assert_redirect();
    let warehouse = Warehouse::query()
        .filter(Warehouse::code.eq("HSZ-01"))
        .first()
        .await?
        .expect("warehouse created");

    app.post("/warehouse/catalog/products")
        .acting_as(&user)
        .form([
            ("sku", "MAT-BOLT-M3"),
            ("name", "M3 不鏽鋼螺絲"),
            ("category", "機構料"),
            ("type", "material"),
            ("unit", "顆"),
            ("unit_weight_grams", "2"),
            ("minimum_stock", "50"),
        ])
        .await
        .assert_redirect();
    let product = InventoryProduct::query()
        .filter(InventoryProduct::sku.eq("MAT-BOLT-M3"))
        .first()
        .await?
        .expect("product created");

    // Receive stock and adjust stock, verifying StockMovement ledger entries.
    app.post("/warehouse/inventory/receive")
        .acting_as(&user)
        .form([
            ("warehouse_id", warehouse.id.to_string()),
            ("inventory_product_id", product.id.to_string()),
            ("batch_number", "LOT-2026-01".to_owned()),
            ("quantity", "200".to_owned()),
            ("note", "首批入庫".to_owned()),
        ])
        .await
        .assert_redirect();

    let stock = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse.id)
                & WarehouseStock::inventory_product_id.eq(product.id)
                & WarehouseStock::batch_number.eq("LOT-2026-01"),
        )
        .first()
        .await?
        .expect("stock batch created");
    assert_eq!(stock.quantity, 200);

    app.post(format!("/warehouse/inventory/{}/adjust", stock.id))
        .acting_as(&user)
        .form([("new_quantity", "185"), ("note", "月底盤點差異")])
        .await
        .assert_redirect();

    let adjusted = WarehouseStock::find_or_fail(stock.id).await?;
    assert_eq!(adjusted.quantity, 185);
    assert!(
        StockMovement::query()
            .filter(
                StockMovement::warehouse_stock_id.eq(stock.id)
                    & StockMovement::r#type.eq("adjustment")
                    & StockMovement::quantity_delta.eq(-15)
            )
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn material_request_and_production_order_lifecycles(app: Application) -> laravel::Result<()> {
    let user = make_user("wh_ops", "wh_ops@example.com").await?;
    app.seed(seeders::warehouse_management).await;

    let warehouse = Warehouse::query()
        .filter(Warehouse::code.eq("TPE-01"))
        .first()
        .await?
        .expect("seeded warehouse");
    let pcb = InventoryProduct::query()
        .filter(InventoryProduct::sku.eq("MAT-PCB-IOT"))
        .first()
        .await?
        .expect("seeded pcb");
    let finished = InventoryProduct::query()
        .filter(InventoryProduct::sku.eq("FG-IOT-HUB"))
        .first()
        .await?
        .expect("seeded finished good");

    let today = cg_component::php::date_format(&cg_component::php::in_timezone(laravel::now().into()), "Y-m-d");

    // 1. Material Request: create -> submit -> approve -> issue.
    app.get("/warehouse/material-requests/create")
        .acting_as(&user)
        .await
        .assert_ok();

    app.post("/warehouse/material-requests")
        .acting_as(&user)
        .form([
            ("warehouse_id", warehouse.id.to_string()),
            ("department", "硬體研發部".to_owned()),
            ("purpose", "樣機組裝".to_owned()),
            ("needed_at", today.clone()),
            ("items[0][inventory_product_id]", pcb.id.to_string()),
            ("items[0][requested_quantity]", "10".to_owned()),
        ])
        .await
        .assert_redirect();

    let mr = MaterialRequest::query()
        .order_by(MaterialRequest::id.desc())
        .first()
        .await?
        .expect("material request created");
    assert_eq!(mr.status, "draft");

    let mr_item = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(mr.id))
        .first()
        .await?
        .expect("material request item created");

    app.get(format!("/warehouse/material-requests/{}", mr.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("硬體研發部");

    app.post(format!("/warehouse/material-requests/{}/submit", mr.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(MaterialRequest::find_or_fail(mr.id).await?.status, "submitted");

    app.post(format!("/warehouse/material-requests/{}/approve", mr.id))
        .acting_as(&user)
        .form([(format!("approved_quantities[{}]", mr_item.id), "10".to_owned())])
        .await
        .assert_redirect();
    assert_eq!(MaterialRequest::find_or_fail(mr.id).await?.status, "approved");

    app.post(format!("/warehouse/material-requests/{}/issue", mr.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(MaterialRequest::find_or_fail(mr.id).await?.status, "issued");

    // PCB stock dropped from 500 to 490.
    let pcb_stock = WarehouseStock::query()
        .filter(WarehouseStock::warehouse_id.eq(warehouse.id) & WarehouseStock::inventory_product_id.eq(pcb.id))
        .first()
        .await?
        .expect("pcb stock");
    assert_eq!(pcb_stock.quantity, 490);

    // 2. Production Order: create -> release (freezes BOM) -> start (consumes materials) -> complete (adds FG stock).
    app.get("/warehouse/production-orders/create")
        .acting_as(&user)
        .await
        .assert_ok();

    app.post("/warehouse/production-orders")
        .acting_as(&user)
        .form([
            ("product_id", finished.id.to_string()),
            ("warehouse_id", warehouse.id.to_string()),
            ("planned_quantity", "10".to_owned()),
            ("planned_start_date", today.clone()),
            ("due_date", today),
            ("notes", "試產批次".to_owned()),
        ])
        .await
        .assert_redirect();

    let order = ProductionOrder::query()
        .order_by(ProductionOrder::id.desc())
        .first()
        .await?
        .expect("production order created");
    assert_eq!(order.status, "draft");

    app.post(format!("/warehouse/production-orders/{}/release", order.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(ProductionOrder::find_or_fail(order.id).await?.status, "released");

    app.post(format!("/warehouse/production-orders/{}/start", order.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    assert_eq!(ProductionOrder::find_or_fail(order.id).await?.status, "in_progress");

    app.post(format!("/warehouse/production-orders/{}/complete", order.id))
        .acting_as(&user)
        .form([("quantity", "10"), ("batch_number", "FG-2026-001")])
        .await
        .assert_redirect();

    let completed = ProductionOrder::find_or_fail(order.id).await?;
    assert_eq!(completed.status, "completed");
    assert_eq!(completed.completed_quantity, 10);

    // Finished goods batch created with 10 units.
    let fg_stock = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse.id)
                & WarehouseStock::inventory_product_id.eq(finished.id)
                & WarehouseStock::batch_number.eq("FG-2026-001"),
        )
        .first()
        .await?
        .expect("finished goods stock created");
    assert_eq!(fg_stock.quantity, 10);

    Ok(())
}
