//! Server-side state of stateful Linker instances, ported from PHP `InstanceStore`.
//!
//! One cache entry per instance, `linker:{user}:{uuid}`. The entry lives for the idle time and is
//! renewed by use, at most every [`RENEW_INTERVAL`] seconds, and never past the absolute lifetime.

use std::time::{SystemTime, UNIX_EPOCH};

use laravel::cache;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Seconds an unused instance survives (PHP `linker.instance.idle_minutes`, 30).
pub const IDLE: i64 = 30 * 60;
/// Seconds between renewals of an instance that is being used (PHP 90).
pub const RENEW_INTERVAL: i64 = 90;
/// Seconds an instance lives at most, used or not (PHP `max_lifetime_minutes`, 480).
pub const MAX_LIFETIME: i64 = 480 * 60;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Record {
    pub alias: String,
    pub state: Value,
    pub rev: u64,
    pub created_at: i64,
    pub renewed_at: i64,
    pub expires_at: i64,
    pub absolute_expires_at: i64,
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
}

#[must_use]
pub fn key(user: &str, instance: &str) -> String {
    format!("linker:{user}:{instance}")
}

/// Stores a new instance; returns its uuid.
pub async fn create(user: &str, alias: &str, state: Value) -> laravel::Result<String> {
    let now = now();
    let record = Record {
        alias: alias.to_owned(),
        state,
        rev: 0,
        created_at: now,
        renewed_at: now,
        expires_at: now + IDLE,
        absolute_expires_at: now + MAX_LIFETIME,
    };

    loop {
        let instance = laravel::str::uuid().to_string();
        if cache::add(&key(user, &instance), &record, IDLE.seconds()).await? {
            return Ok(instance);
        }
    }
}

/// The instance's record, unless it is missing or past its absolute lifetime.
pub async fn find(user: &str, instance: &str) -> laravel::Result<Option<Record>> {
    let record = cache::get::<Record>(&key(user, instance)).await?;
    Ok(record.filter(|record| record.absolute_expires_at > now()))
}

/// Saves new state and revision, renewing the idle time. `false` when the instance has reached
/// its absolute lifetime.
pub async fn update(user: &str, instance: &str, mut record: Record) -> laravel::Result<bool> {
    let now = now();
    if record.absolute_expires_at <= now {
        return Ok(false);
    }
    record.renewed_at = now;
    record.expires_at = (now + IDLE).min(record.absolute_expires_at);
    cache::put(&key(user, instance), &record, (record.expires_at - now).seconds()).await?;
    Ok(true)
}

/// Extends the idle time without changing state, at most every [`RENEW_INTERVAL`] seconds.
pub async fn renew(user: &str, instance: &str, record: Record) -> laravel::Result<bool> {
    if now() - record.renewed_at < RENEW_INTERVAL {
        return Ok(true);
    }
    update(user, instance, record).await
}
