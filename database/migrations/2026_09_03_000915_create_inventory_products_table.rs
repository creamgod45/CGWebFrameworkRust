use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("inventory_products", |table| {
            table.id();
            table.string("sku").length(32).unique();
            table.string("name").length(160);
            table.string("category").length(64);
            table.string("unit").length(16);
            table.integer("unit_weight_grams").unsigned();
            table.boolean("active").default(true);
            table.timestamps();

            table.index(["active", "name"]);
        })
        .await
}
