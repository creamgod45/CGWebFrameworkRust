use crate::actions::warehouse::invalid;
use laravel::time::civil::Date;

pub mod catalog;
pub mod inventory;
pub mod material_requests;
pub mod production_orders;

#[laravel::query]
pub struct StatusPageQuery {
    pub(super) status: Option<String>,
    pub(super) page: Option<String>,
}

fn status_filter(status: Option<&str>, allowed: &[&str]) -> laravel::Result<Option<String>> {
    match status.map(str::to_owned).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(status) if allowed.contains(&status.as_str()) => Ok(Some(status)),
        Some(_) => Err(invalid("status", "The selected status is invalid.")),
    }
}

pub(super) fn filled(value: Option<&String>) -> Option<&str> {
    value.map(|value| value.trim()).filter(|value| !value.is_empty())
}

pub(super) fn date_input(field: &str, text: Option<&str>) -> laravel::Result<Option<Date>> {
    match text.map(str::trim).filter(|text| !text.is_empty()) {
        None => Ok(None),
        Some(text) => text
            .parse::<Date>()
            .map(Some)
            .map_err(|_| crate::actions::warehouse::invalid(field, format!("The {field} field must be a valid date."))),
    }
}
