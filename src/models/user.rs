use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::db::{self, col};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    /// The PHP app's login name (`2026_08_17_000000_add_username_to_users_table`).
    pub username: Option<String>,
    pub avatar: Option<String>,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}

impl From<&User> for laravel::mail::Address {
    fn from(user: &User) -> Self {
        Self::new(&user.email)
    }
}

impl User {
    /// The avatar's public URL (PHP `avatarUrl()`).
    #[must_use]
    pub fn avatar_url(&self) -> Option<String> {
        self.avatar
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(crate::storage::public_url)
    }
}

impl User {
    /// Whether this user has the configured administrator role.
    pub async fn is_admin(&self) -> laravel::Result<bool> {
        let role = laravel::config()
            .section::<crate::config::IssueSettings>()
            .admin_role
            .clone();
        let roles = db::table("roles").filter(col("name").eq(role)).select(["id"]);
        let result = db::table("model_has_roles")
            .filter(
                col("model_id").eq(self.id) & col("model_type").eq("App\\Models\\User") & col("role_id").is_in(roles),
            )
            .exists()
            .await;
        match result {
            Err(error) if missing_role_tables(&error) => Ok(false),
            other => other,
        }
    }
}

fn missing_role_tables(error: &laravel::Error) -> bool {
    let message = error.to_string();
    message.contains("no such table") || (message.contains("relation") && message.contains("does not exist"))
}
