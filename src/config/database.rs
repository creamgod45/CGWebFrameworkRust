use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);

    database
        .add_connection(
            "sqlite",
            ConnectionConfig::new("sqlite://storage/app/database.sqlite?mode=rwc"),
        )
        .add_connection("pgsql", ConnectionConfig::new(pgsql_url(env)))
        .apply_env(env);

    database
}

/// The PHP project's `DB_*` variables as a Postgres URL, so its `.env` values work unchanged.
/// The defaults are `compose-db.yaml`'s published port.
fn pgsql_url(env: &Env) -> String {
    let get = |key: &str, default: &str| env.get::<String>(key).unwrap_or_else(|| default.to_owned());

    format!(
        "postgres://{}:{}@{}:{}/{}",
        encode(&get("DB_USERNAME", "root")),
        encode(&get("DB_PASSWORD", "")),
        get("DB_HOST", "127.0.0.1"),
        get("DB_PORT", "5432"),
        encode(&get("DB_DATABASE", "laravel")),
    )
}

/// Percent-encodes everything but URL-unreserved characters.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
