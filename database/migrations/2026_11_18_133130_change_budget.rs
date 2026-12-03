use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for table_name in ["budgets", "budget_items"] {
        tx.schema()
            .alter(table_name, |table| {
                table.string("mouth").default("01");
                table.string("year").default("2026");
            })
            .await?;
    }

    Ok(())
}
