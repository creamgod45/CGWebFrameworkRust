use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("permissions", |table| {
            table.id();
            table.string("name");
            table.string("guard_name");
            table.timestamps();

            table.unique(["name", "guard_name"]);
        })
        .await?;

    tx.schema()
        .create("roles", |table| {
            table.id();
            table.string("name");
            table.string("guard_name");
            table.timestamps();

            table.unique(["name", "guard_name"]);
        })
        .await?;

    tx.schema()
        .create("model_has_permissions", |table| {
            table
                .foreign_id("permission_id")
                .references("permissions")
                .cascade_on_delete();
            table.string("model_type");
            table.big_integer("model_id").unsigned();

            table
                .index(["model_id", "model_type"])
                .name("model_has_permissions_model_id_model_type_index");
            table
                .primary(["permission_id", "model_id", "model_type"])
                .name("model_has_permissions_permission_model_type_primary");
        })
        .await?;

    tx.schema()
        .create("model_has_roles", |table| {
            table
                .foreign_id("role_id")
                .references("roles")
                .cascade_on_delete();
            table.string("model_type");
            table.big_integer("model_id").unsigned();

            table
                .index(["model_id", "model_type"])
                .name("model_has_roles_model_id_model_type_index");
            table
                .primary(["role_id", "model_id", "model_type"])
                .name("model_has_roles_role_model_type_primary");
        })
        .await?;

    tx.schema()
        .create("role_has_permissions", |table| {
            table
                .foreign_id("permission_id")
                .references("permissions")
                .cascade_on_delete();
            table
                .foreign_id("role_id")
                .references("roles")
                .cascade_on_delete();

            table
                .primary(["permission_id", "role_id"])
                .name("role_has_permissions_permission_id_role_id_primary");
        })
        .await
}
