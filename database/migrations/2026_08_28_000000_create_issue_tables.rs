use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issue", |table| {
            table.id();
            table.string("code").length(16).unique();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table
                .foreign_id("customer_id")
                .nullable()
                .references("customer")
                .null_on_delete();
            table
                .foreign_id("handler_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.enumeration("product", ["core", "portal", "mobile", "integration"]);
            table.enumeration("category", ["bug", "question", "feature", "billing", "other"]);
            table
                .enumeration("status", ["open", "progress", "pending", "resolved", "closed"])
                .default("open");
            table.string("subject").length(160);
            table.text("description");
            table.timestamp("closed_at").nullable();
            table.timestamps();

            table.index(["user_id", "updated_at"]);
            table.index(["status", "updated_at"]);
            table.index(["handler_id", "status"]);
            table.index(["product", "status"]);
        })
        .await?;

    tx.schema()
        .create("issue_revision", |table| {
            table.id();
            table.foreign_id("issue_id").references("issue").cascade_on_delete();
            table
                .foreign_id("user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("user_name").length(128);
            table.json("changes");
            table.string("note").length(255).nullable();
            table.timestamp("created_at").use_current();

            table.index(["issue_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("pivot_issue_assignee", |table| {
            table.id();
            table.foreign_id("issue_id").references("issue").cascade_on_delete();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["issue_id", "user_id"]);
            table.index("user_id");
        })
        .await?;

    tx.schema()
        .create("pivot_issue_file", |table| {
            table.id();
            table.foreign_id("issue_id").references("issue").cascade_on_delete();
            table.foreign_id("file_id").references("file").cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["issue_id", "file_id"]);
        })
        .await
}
