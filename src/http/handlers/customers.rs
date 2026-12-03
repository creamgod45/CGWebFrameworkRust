//! HTTP handlers for customers.

use laravel::auth::Authenticated;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;
use serde_json::Value;

use crate::lang;
use crate::models::{Customer, User};
use crate::modules::customer;
use crate::notify::Notify;
use crate::pagination::page_number;

#[laravel::query]
pub struct CustomerIndexQuery {
    keyword: Option<String>,
    page: Option<String>,
}

/// GET /customer/index
pub async fn index(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<CustomerIndexQuery>,
) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let keyword = query.keyword.unwrap_or_default().trim().to_owned();
    let list = customer::list_data(
        &locale,
        &user,
        &keyword,
        page_number(query.page.as_deref()),
        "/customer/index",
    )
    .await?;
    Ok(
        view("pages.customer.index", data! { list => list, customer => Value::Null })
            .with_html("linker_attrs", customer::mount(&user).await?),
    )
}

/// GET /customer/view/{customer}
pub async fn show(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<View> {
    let customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    Ok(view(
        "pages.customer.view",
        data! { customer => customer.to_view(), menu_detail => customer.name.clone() },
    )
    .with_html("linker_attrs", customer::mount(&user).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CustomerForm {
    #[validate(required, max_length(128))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(254))]
    email: String,
    #[serde(default)]
    #[validate(max_length(32))]
    phone: Option<String>,
    #[serde(default)]
    #[validate(max_length(255))]
    address: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    city: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    state: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    country: Option<String>,
    #[serde(default)]
    #[validate(max_length(16))]
    zip_code: Option<String>,
    #[serde(default)]
    avatar: Option<laravel::http::UploadedFile>,
    #[serde(default)]
    avatar_file: Option<i64>,
    #[serde(default)]
    remove_avatar: bool,
}

/// POST /customer/create
pub async fn store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<CustomerForm>,
) -> laravel::Result<Redirect> {
    if crate::actions::customers::email_taken(&form.email, None).await? {
        laravel::validation::invalid!(email => lang::trans(&lang::locale(&session), "validation.unique", &[("attribute", "email".to_owned())]));
    }
    let avatar = crate::actions::customers::sync_avatar(
        None,
        form.remove_avatar,
        form.avatar_file,
        form.avatar.as_ref(),
        user.id,
    )
    .await?;
    let customer = create!(Customer {
        name: form.name,
        email: form.email,
        phone: form.phone,
        address: form.address,
        city: form.city,
        state: form.state,
        country: form.country,
        zip_code: form.zip_code,
        avatar,
        user_id: user.id,
    })
    .await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(
        &locale,
        "customer.created",
        &[("name", customer.name.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::to("/customer/index"))
}

/// POST /customer/update/{customer}
pub async fn update(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<CustomerForm>,
) -> laravel::Result<Redirect> {
    let mut customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    if crate::actions::customers::email_taken(&form.email, Some(id)).await? {
        laravel::validation::invalid!(email => lang::trans(&lang::locale(&session), "validation.unique", &[("attribute", "email".to_owned())]));
    }
    let avatar = crate::actions::customers::sync_avatar(
        customer.avatar.clone(),
        form.remove_avatar,
        form.avatar_file,
        form.avatar.as_ref(),
        user.id,
    )
    .await?;
    laravel::model::update!(customer {
        name: form.name,
        email: form.email,
        phone: form.phone,
        address: form.address,
        city: form.city,
        state: form.state,
        country: form.country,
        zip_code: form.zip_code,
        avatar,
    })
    .await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(
        &locale,
        "customer.updated",
        &[("name", customer.name.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::to("/customer/index"))
}

/// POST /customer/delete/{customer}
pub async fn destroy(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    let name = customer.name.clone();
    if let Some(path) = &customer.avatar {
        crate::storage::delete_public(path).await;
    }
    customer.delete().await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(&locale, "customer.deleted", &[("name", name)]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/customer/index"))
}
