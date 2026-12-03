use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("warehouses", |table| {
            table.id();
            table.string("code").length(16).unique();
            table.string("name").length(128);
            table.string("city").length(64);
            table.boolean("active").default(true);
            table.timestamps();
        })
        .await
}
