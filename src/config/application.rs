use laravel::config::Section;

#[derive(Clone, Section)]
pub struct AppSettings {
    #[env("APP_LOCALE", default = "en")]
    pub locale: String,
    #[env("TZ", default = "Asia/Taipei")]
    pub timezone: String,
}

#[derive(Clone, Section)]
pub struct IssueSettings {
    #[env("ISSUE_ADMIN_ROLE", default = "admin")]
    pub admin_role: String,
}

#[derive(Clone, Section)]
pub struct FileDropSettings {
    #[env("FILEDROP_CAPACITY", default = 8)]
    pub capacity: usize,
    #[env("FILEDROP_PRUNE_AFTER", default = 180)]
    pub prune_after_minutes: u64,
}

/// Reads the timezone before Laravel builds its configuration.
#[must_use]
pub fn startup_timezone() -> String {
    std::env::var("TZ")
        .ok()
        .filter(|timezone| !timezone.is_empty())
        .unwrap_or_else(|| "Asia/Taipei".to_owned())
}
