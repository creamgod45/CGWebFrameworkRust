//! Same name as the PHP migration, so a database the PHP app already migrated skips it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // 存相對路徑（例如 avatars/xxx.jpg）
            table.string("avatar").nullable();
        })
        .await
}
