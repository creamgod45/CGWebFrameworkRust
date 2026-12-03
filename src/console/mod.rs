pub mod filedrop_prune;
mod inspire;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    // 中斷 / 斷線留下的上傳暫存檔，abort 端點清不到的由這裡兜底（PHP routes/console.php）
    schedule.command("filedrop:prune").hourly();
}
