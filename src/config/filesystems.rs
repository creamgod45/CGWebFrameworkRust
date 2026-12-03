use laravel::config::filesystems::{Filesystems, LocalDisk};
use laravel::config::{self, Env};

/// The `public` disk served at `/storage`. `PUBLIC_DISK_ROOT` points it at the PHP app's
/// `storage/app/public`, so the files the shared database refers to (avatars, uploads) resolve
/// in both apps.
#[config::section]
fn filesystems(env: &Env) -> Filesystems {
    let mut filesystems = Filesystems::from_env(env);
    let root = public_root(env);
    crate::storage::configure_public_root(root.clone());
    filesystems.add_disk("public", LocalDisk::new(root).mount("/storage").public());
    filesystems
}

/// `PUBLIC_DISK_ROOT` from the `Env` the section gets: the process environment may not have the
/// `.env` values yet while the configuration is built.
fn public_root(env: &Env) -> String {
    env.get::<String>("PUBLIC_DISK_ROOT")
        .filter(|root| !root.is_empty())
        .unwrap_or_else(|| "storage/app/public".to_owned())
}
