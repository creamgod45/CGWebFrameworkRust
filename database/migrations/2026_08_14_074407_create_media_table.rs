use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("media", |table| {
            table.id();
            table.morphs("model");
            table.uuid("uuid").nullable().unique();
            table.string("collection_name");
            table.string("name");
            table.string("file_name");
            table.string("mime_type").nullable();
            table.string("disk");
            table.string("conversions_disk").nullable();
            table.big_integer("size").unsigned();
            table.json("manipulations");
            table.json("custom_properties");
            table.json("generated_conversions");
            table.json("responsive_images");
            table.integer("order_column").unsigned().nullable().index();
            table.timestamps();
        })
        .await
}
