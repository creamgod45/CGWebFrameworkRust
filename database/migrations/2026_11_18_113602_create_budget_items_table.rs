use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("budget_items", |table| {
            table.id();
            table.foreign_id("budget_id");
            table.string("value");
            table.foreign_id("user_id");
            table.timestamps();
        })
        .await
}
