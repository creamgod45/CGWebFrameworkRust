//! PHP `App\Models\Customer` (`customer` table).

use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::{Value, json};

#[model(table = "customer")]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub zip_code: Option<String>,
    pub avatar: Option<String>,
    pub user_id: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Customer {
    /// 頭像網址；沒上傳過回 None，讓 view 自己決定 placeholder
    #[must_use]
    pub fn avatar_url(&self) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|a| !a.is_empty())
            .map(crate::storage::public_url)
    }

    /// What the views read: the columns plus the avatar URL, initial and location line.
    #[must_use]
    pub fn to_view(&self) -> Value {
        let location: Vec<&str> = [&self.city, &self.state, &self.country]
            .into_iter()
            .filter_map(|part| part.as_deref().filter(|p| !p.is_empty()))
            .collect();
        json!({
            "id": self.id,
            "name": self.name,
            "email": self.email,
            "phone": self.phone,
            "address": self.address,
            "city": self.city,
            "state": self.state,
            "country": self.country,
            "zip_code": self.zip_code,
            "avatar": self.avatar,
            "avatar_name": self.avatar.as_deref().and_then(|a| a.rsplit('/').next()),
            "avatar_url": self.avatar_url(),
            "initial": self.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
            "location": location.join(", "),
            "created_at": self.created_at.map(|t| cg_component::php::date_format(&cg_component::php::in_timezone(t), "Y-m-d H:i")),
        })
    }
}
