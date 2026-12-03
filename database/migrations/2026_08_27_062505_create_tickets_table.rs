use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tickets", |table| {
            table.id();
            table.string("code").length(16).unique();
            table.string("title");
            table.string("description").nullable();
            table.enumeration("product", ["core", "portal", "mobile", "integration"]);
            table.enumeration("category", ["bug", "question", "feature", "billing", "other"]);
            table
                .enumeration("status", ["open", "progress", "pending", "resolved", "closed"])
                .default("open");
            table.big_integer("user_id").unsigned();
            table.boolean("enable");
            table.big_integer("assign_user_id").unsigned().nullable();
            table.timestamp("closed_at").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["user_id", "updated_at"]);
            table.index(["status", "updated_at"]);
            table.index(["product", "status"]);
        })
        .await
}
