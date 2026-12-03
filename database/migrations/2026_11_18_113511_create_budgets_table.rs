use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("budgets", |table| {
            table.id();
            table.string("threshold");
            table.string("value");
            table.foreign_id("user_id");
            table.timestamps();
        })
        .await
}
