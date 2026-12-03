use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notebook", |table| {
            table.id();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table.string("name").length(64);
            table
                .enumeration("color", ["slate", "red", "amber", "green", "blue", "violet"])
                .default("slate");
            table.timestamps();

            table.unique(["user_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("note", |table| {
            table.id();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table
                .foreign_id("notebook_id")
                .nullable()
                .references("notebook")
                .null_on_delete();
            table.string("title").length(128);
            table.text("body").nullable();
            table.boolean("pinned").default(false);
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index(["user_id", "pinned", "updated_at"]);
            table.index(["user_id", "archived_at"]);
        })
        .await?;

    tx.schema()
        .create("note_tag", |table| {
            table.id();
            table.foreign_id("user_id").references("users").cascade_on_delete();
            table.string("name").length(32);
            table.timestamps();

            table.unique(["user_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("pivot_note_tag", |table| {
            table.id();
            table.foreign_id("note_id").references("note").cascade_on_delete();
            table
                .foreign_id("note_tag_id")
                .references("note_tag")
                .cascade_on_delete();

            table.unique(["note_id", "note_tag_id"]);
            table.index("note_tag_id");
        })
        .await
}
