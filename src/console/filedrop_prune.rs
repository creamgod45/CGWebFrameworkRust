//! PHP `FileDropPruneCommand`: removes stale `.part` temp files left behind by interrupted uploads.

use std::time::{Duration, SystemTime};

use laravel::console::{Console, command};

use crate::models::human_size;
use crate::storage::public_path;

const TEMP_DIR: &str = "filedrop/tmp";

/// Summary of a prune pass.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PruneReport {
    pub removed: usize,
    pub bytes: u64,
    pub dir_missing: bool,
}

/// Default retention window from `FILEDROP_PRUNE_AFTER`, falling back to 180 minutes.
#[must_use]
pub fn default_prune_minutes() -> u64 {
    laravel::config()
        .section::<crate::config::FileDropSettings>()
        .prune_after_minutes
        .max(1)
}

/// Removes `.part` files under `filedrop/tmp` whose last modification time is older than
/// `minutes` before `now`.
///
/// # Errors
///
/// When reading the temp directory fails.
pub async fn prune_stale_uploads(minutes: u64, now: SystemTime) -> laravel::Result<PruneReport> {
    let dir = public_path(TEMP_DIR);
    if !tokio::fs::try_exists(&dir).await.unwrap_or(false) {
        return Ok(PruneReport {
            removed: 0,
            bytes: 0,
            dir_missing: true,
        });
    }

    let cutoff = now.checked_sub(Duration::from_secs(minutes.saturating_mul(60)));
    let mut entries = tokio::fs::read_dir(&dir)
        .await
        .map_err(|error| laravel::Error::msg(format!("cannot read {TEMP_DIR}: {error}")))?;
    let mut report = PruneReport::default();

    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|error| laravel::Error::msg(format!("cannot scan {TEMP_DIR}: {error}")))?
    {
        let path = entry.path();
        let is_part = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".part"));
        if !is_part {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        // 用最後寫入時間判斷，不是建立時間：大檔案可能傳很久，只要還在寫就不該清掉
        if let (Ok(modified), Some(cutoff)) = (meta.modified(), cutoff)
            && modified > cutoff
        {
            continue;
        }

        let size = meta.len();
        if tokio::fs::remove_file(&path).await.is_ok() {
            report.removed += 1;
            report.bytes += size;
        }
    }

    Ok(report)
}

/// Remove stale FileDrop chunk files.
#[command("filedrop:prune")]
pub async fn filedrop_prune(
    /// 保留幾分鐘，預設讀 FILEDROP_PRUNE_AFTER（180）
    #[arg(long)]
    minutes: Option<u64>,
    console: &mut Console,
) -> laravel::Result<()> {
    let minutes = minutes.filter(|&m| m > 0).unwrap_or_else(default_prune_minutes);
    let now = SystemTime::try_from(laravel::now().timestamp())
        .map_err(|error| laravel::Error::msg(format!("cannot convert the current time: {error}")))?;
    let report = prune_stale_uploads(minutes, now).await?;

    if report.dir_missing {
        console.info("沒有暫存目錄，不需要清理。");
        return Ok(());
    }

    console.info(format!(
        "清掉 {} 個暫存檔，釋放 {}。",
        report.removed,
        human_size(report.bytes as f64)
    ));
    Ok(())
}
