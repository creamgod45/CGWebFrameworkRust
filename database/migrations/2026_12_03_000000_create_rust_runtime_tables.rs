//! The Rust server's own session, cache and queue tables.
//!
//! The PHP app shares this database, and its `sessions`, `cache` and `jobs` tables store times as
//! Unix integers where laravel-rust stores timestamps. `.env` points the Rust server at these
//! `rust_*` copies (SESSION_TABLE, DB_CACHE_TABLE, DB_CACHE_LOCK_TABLE, DB_QUEUE_TABLE,
//! DB_QUEUE_FAILED_TABLE), with the same columns as laravel-rust's own `tables!()` migrations.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("rust_sessions", |table| {
            table.string("id").primary();
            table.big_integer("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await?;

    tx.schema()
        .create("rust_cache", |table| {
            table.string("key").primary();
            table.medium_text("value");
            table.timestamp("expiration").index();
        })
        .await?;

    tx.schema()
        .create("rust_cache_locks", |table| {
            table.string("key").primary();
            table.string("owner");
            table.timestamp("expiration").index();
        })
        .await?;

    tx.schema()
        .create("rust_jobs", |table| {
            table.id();
            table.string("queue").index();
            table.long_text("payload");
            table.integer("attempts").default(0);
            table.timestamp("reserved_at").nullable();
            table.timestamp("available_at");
            table.timestamp("created_at");
        })
        .await?;

    tx.schema()
        .create("rust_failed_jobs", |table| {
            table.id();
            table.string("job_id").length(36).unique();
            table.string("connection");
            table.string("queue");
            table.long_text("payload");
            table.long_text("error");
            table.timestamp("failed_at");
            table.index(["connection", "queue", "failed_at"]);
        })
        .await
}
