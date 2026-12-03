use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("inventory_products", |table| {
            table.string("type").length(24).default("material").after("category");
            table
                .integer("minimum_stock")
                .unsigned()
                .default(0)
                .after("unit_weight_grams");
        })
        .await?;

    tx.schema()
        .create("stock_movements", |table| {
            table.id();
            table.foreign_id("warehouse_id").constrained().restrict_on_delete();
            table
                .foreign_id("inventory_product_id")
                .constrained()
                .restrict_on_delete();
            table
                .foreign_id("warehouse_stock_id")
                .nullable()
                .constrained()
                .null_on_delete();
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("number").length(40).unique();
            table.string("type").length(32);
            table.string("batch_number").length(48);
            table.integer("quantity_delta");
            table.integer("balance_after").unsigned();
            table.nullable_morphs("reference");
            table.text("note").nullable();
            table.timestamp("occurred_at");
            table.timestamps();

            table.index(["warehouse_id", "occurred_at"]);
            table.index(["inventory_product_id", "occurred_at"]);
        })
        .await?;

    tx.schema()
        .create("material_requests", |table| {
            table.id();
            table.string("number").length(32).unique();
            table.foreign_id("requested_by").references("users").restrict_on_delete();
            table.foreign_id("warehouse_id").constrained().restrict_on_delete();
            table
                .foreign_id("approved_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("issued_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("department").length(80);
            table.string("purpose").length(180);
            table.string("status").length(24).default("draft");
            table.date("needed_at");
            table.text("notes").nullable();
            table.text("decision_note").nullable();
            table.timestamp("submitted_at").nullable();
            table.timestamp("approved_at").nullable();
            table.timestamp("issued_at").nullable();
            table.timestamps();

            table.index(["status", "needed_at"]);
            table.index(["requested_by", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("material_request_items", |table| {
            table.id();
            table
                .foreign_id("material_request_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("inventory_product_id")
                .constrained()
                .restrict_on_delete();
            table.integer("requested_quantity").unsigned();
            table.integer("approved_quantity").unsigned().default(0);
            table.integer("issued_quantity").unsigned().default(0);
            table.string("note").length(180).nullable();
            table.timestamps();

            table.unique(["material_request_id", "inventory_product_id"]);
        })
        .await?;

    tx.schema()
        .create("bills_of_materials", |table| {
            table.id();
            table
                .foreign_id("product_id")
                .references("inventory_products")
                .cascade_on_delete();
            table
                .foreign_id("material_id")
                .references("inventory_products")
                .restrict_on_delete();
            table.decimal("quantity", 12, 4);
            table.decimal("scrap_rate", 5, 2).default(0);
            table.timestamps();

            table.unique(["product_id", "material_id"]);
        })
        .await?;

    tx.schema()
        .create("production_orders", |table| {
            table.id();
            table.string("number").length(32).unique();
            table
                .foreign_id("product_id")
                .references("inventory_products")
                .restrict_on_delete();
            table.foreign_id("warehouse_id").constrained().restrict_on_delete();
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.string("status").length(24).default("draft");
            table.integer("planned_quantity").unsigned();
            table.integer("completed_quantity").unsigned().default(0);
            table.date("planned_start_date");
            table.date("due_date");
            table.timestamp("released_at").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("completed_at").nullable();
            table.text("notes").nullable();
            table.timestamps();

            table.index(["status", "due_date"]);
        })
        .await?;

    tx.schema()
        .create("production_order_materials", |table| {
            table.id();
            table
                .foreign_id("production_order_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("inventory_product_id")
                .constrained()
                .restrict_on_delete();
            table.decimal("quantity_per_unit", 12, 4);
            table.decimal("scrap_rate", 5, 2).default(0);
            table.integer("required_quantity").unsigned();
            table.integer("consumed_quantity").unsigned().default(0);
            table.timestamps();

            table.unique(["production_order_id", "inventory_product_id"]);
        })
        .await
}
