use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_transfers", |table| {
            table.id();
            table.uuid("request_id");
            table.string("number").length(32).unique();
            table.foreign_id("requested_by").references("users").cascade_on_delete();
            table
                .foreign_id("source_warehouse_id")
                .references("warehouses")
                .restrict_on_delete();
            table
                .foreign_id("destination_warehouse_id")
                .references("warehouses")
                .restrict_on_delete();
            table.string("status").length(24).default("pending");
            table.string("shipping_method").length(24);
            table.string("reason").length(160);
            table.text("notes").nullable();
            table.integer("total_quantity").unsigned();
            table.big_integer("total_weight_grams").unsigned();
            table.decimal("estimated_shipping_cost", 12, 2);
            table.date("expected_arrival_date");
            table.timestamps();

            table.unique(["requested_by", "request_id"]);
            table.index(["requested_by", "created_at"]);
            table.index(["status", "created_at"]);
        })
        .await
}
