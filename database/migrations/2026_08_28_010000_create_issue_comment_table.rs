use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issue_comment", |table| {
            table.id();
            table.foreign_id("issue_id").references("issue").cascade_on_delete();
            table
                .foreign_id("user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("user_name").length(128);
            table.text("body");
            table.boolean("internal").default(false);
            table.timestamps();

            table.index(["issue_id", "created_at"]);
        })
        .await
}
