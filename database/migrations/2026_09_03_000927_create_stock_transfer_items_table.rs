use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("stock_transfer_items", |table| {
            table.id();
            table
                .foreign_id("stock_transfer_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("warehouse_stock_id")
                .constrained()
                .restrict_on_delete();
            table
                .foreign_id("inventory_product_id")
                .constrained()
                .restrict_on_delete();
            table.string("sku").length(32);
            table.string("product_name").length(160);
            table.string("batch_number").length(48);
            table.string("unit").length(16);
            table.integer("quantity").unsigned();
            table.integer("unit_weight_grams").unsigned();
            table.timestamps();
        })
        .await
}
