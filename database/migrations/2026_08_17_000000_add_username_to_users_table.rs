//! Same name as the PHP migration, so a database the PHP app already migrated skips it.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            // 既有列沒有帳號，所以 nullable；unique 允許多筆 NULL
            table.string("username").length(32).nullable().unique();
        })
        .await
}
