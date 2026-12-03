//! The PHP app's warehouse models (`app/Models`), reading the same tables. Only the columns the
//! ported pages use are typed here; the schema itself comes from the PHP migrations
//! (`database/schema/pgsql-schema.sql`).

use laravel::model::model;
use laravel::numeric::Decimal;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// `warehouses`
#[model]
pub struct Warehouse {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub city: String,
    #[default]
    pub active: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `inventory_products`
#[model]
pub struct InventoryProduct {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub category: String,
    #[default]
    pub r#type: String,
    pub unit: String,
    pub unit_weight_grams: i32,
    #[default]
    pub minimum_stock: i32,
    #[default]
    pub active: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `warehouse_stocks`: one batch of a product in a warehouse.
#[model]
pub struct WarehouseStock {
    pub id: i64,
    pub warehouse_id: i64,
    pub inventory_product_id: i64,
    pub batch_number: String,
    pub quantity: i32,
    #[default]
    pub reserved_quantity: i32,
    pub expires_at: Option<Date>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl WarehouseStock {
    /// PHP `availableQuantity()`: what isn't reserved yet.
    #[must_use]
    pub fn available_quantity(&self) -> i32 {
        (self.quantity - self.reserved_quantity).max(0)
    }
}

/// `stock_transfers`
#[model]
pub struct StockTransfer {
    pub id: i64,
    pub request_id: Uuid,
    pub number: String,
    pub requested_by: i64,
    pub source_warehouse_id: i64,
    pub destination_warehouse_id: i64,
    #[default]
    pub status: String,
    pub shipping_method: String,
    pub reason: String,
    pub notes: Option<String>,
    pub total_quantity: i32,
    pub total_weight_grams: i64,
    pub estimated_shipping_cost: Decimal,
    pub expected_arrival_date: Date,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `stock_transfer_items`
#[model]
pub struct StockTransferItem {
    pub id: i64,
    pub stock_transfer_id: i64,
    pub warehouse_stock_id: i64,
    pub inventory_product_id: i64,
    pub sku: String,
    pub product_name: String,
    pub batch_number: String,
    pub unit: String,
    pub quantity: i32,
    pub unit_weight_grams: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `stock_movements`: the append-only inventory ledger. Rows are never updated or deleted.
#[model]
pub struct StockMovement {
    pub id: i64,
    pub warehouse_id: i64,
    pub inventory_product_id: i64,
    pub warehouse_stock_id: Option<i64>,
    pub created_by: Option<i64>,
    pub number: String,
    pub r#type: String,
    pub batch_number: String,
    pub quantity_delta: i32,
    pub balance_after: i32,
    pub reference_type: Option<String>,
    pub reference_id: Option<i64>,
    pub note: Option<String>,
    pub occurred_at: Timestamp,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// PHP `StockMovement::TYPES`: type → label.
pub const MOVEMENT_TYPES: [(&str, &str); 6] = [
    ("receipt", "一般入庫"),
    ("adjustment", "盤點調整"),
    ("material_issue", "申請領料"),
    ("production_consume", "製令投料"),
    ("production_output", "完工入庫"),
    ("issue", "一般出庫"),
];

/// `material_requests`
#[model]
pub struct MaterialRequest {
    pub id: i64,
    pub number: String,
    pub requested_by: i64,
    pub warehouse_id: i64,
    pub approved_by: Option<i64>,
    pub issued_by: Option<i64>,
    pub department: String,
    pub purpose: String,
    #[default]
    pub status: String,
    pub needed_at: Date,
    pub notes: Option<String>,
    pub decision_note: Option<String>,
    pub submitted_at: Option<Timestamp>,
    pub approved_at: Option<Timestamp>,
    pub issued_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// PHP `MaterialRequest::STATUSES`.
pub const MATERIAL_REQUEST_STATUSES: [&str; 6] = ["draft", "submitted", "approved", "issued", "rejected", "cancelled"];

/// `material_request_items`
#[model]
pub struct MaterialRequestItem {
    pub id: i64,
    pub material_request_id: i64,
    pub inventory_product_id: i64,
    pub requested_quantity: i32,
    #[default]
    pub approved_quantity: i32,
    #[default]
    pub issued_quantity: i32,
    pub note: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `production_orders`
#[model]
pub struct ProductionOrder {
    pub id: i64,
    pub number: String,
    pub product_id: i64,
    pub warehouse_id: i64,
    pub created_by: i64,
    #[default]
    pub status: String,
    pub planned_quantity: i32,
    #[default]
    pub completed_quantity: i32,
    pub planned_start_date: Date,
    pub due_date: Date,
    pub released_at: Option<Timestamp>,
    pub started_at: Option<Timestamp>,
    pub completed_at: Option<Timestamp>,
    pub notes: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// PHP `ProductionOrder::STATUSES`.
pub const PRODUCTION_ORDER_STATUSES: [&str; 5] = ["draft", "released", "in_progress", "completed", "cancelled"];

/// `production_order_materials`: the BOM frozen when the order is released.
#[model]
pub struct ProductionOrderMaterial {
    pub id: i64,
    pub production_order_id: i64,
    pub inventory_product_id: i64,
    pub quantity_per_unit: Decimal,
    #[default]
    pub scrap_rate: Decimal,
    pub required_quantity: i32,
    #[default]
    pub consumed_quantity: i32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// `bills_of_materials`: a finished good's standard material use per unit.
#[model(table = "bills_of_materials")]
pub struct BillOfMaterial {
    pub id: i64,
    pub product_id: i64,
    pub material_id: i64,
    pub quantity: Decimal,
    #[default]
    pub scrap_rate: Decimal,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
