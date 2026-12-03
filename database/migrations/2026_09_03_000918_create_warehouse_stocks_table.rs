use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("warehouse_stocks", |table| {
            table.id();
            table.foreign_id("warehouse_id").constrained().cascade_on_delete();
            table
                .foreign_id("inventory_product_id")
                .constrained()
                .cascade_on_delete();
            table.string("batch_number").length(48);
            table.integer("quantity").unsigned();
            table.integer("reserved_quantity").unsigned().default(0);
            table.date("expires_at").nullable();
            table.timestamps();

            table.unique(["warehouse_id", "inventory_product_id", "batch_number"]);
            table.index(["warehouse_id", "quantity"]);
        })
        .await
}
