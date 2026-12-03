use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("customer", |table| {
            table.id();
            table.string("name");
            table.string("email");
            table.string("phone").nullable();
            table.string("address").nullable();
            table.string("city").nullable();
            table.string("state").nullable();
            table.string("country").nullable();
            table.string("zip_code").nullable();
            table.string("avatar").nullable();
            table.big_integer("user_id");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("file", |table| {
            table.id();
            table.enumeration(
                "type",
                ["image", "document", "audio", "video", "archive", "executable", "other"],
            );
            table.string("disk");
            table.string("path");
            table.string("filename");
            table.string("extension");
            table.string("store_name");
            table.string("original_name");
            table.string("size");
            table.string("mime_type");
            table.big_integer("user_id");
            table.timestamps();
        })
        .await
}
