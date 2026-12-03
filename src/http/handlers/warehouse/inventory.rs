use super::date_input;
use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::civil::Date;
use laravel::view::View;

use crate::actions::warehouse::{self, atomically};
use crate::models::User;

use crate::modules::warehouse::{InventoryFilters, MovementFilters, auto, back, mount_linker, page};

#[laravel::query]
pub struct InventoryQuery {
    warehouse: Option<String>,
    q: Option<String>,
}

#[laravel::query]
pub struct MovementQuery {
    warehouse: Option<String>,
    product: Option<String>,
    r#type: Option<String>,
}

// ---------------------------------------------------------------- dashboard, inventory, ledger

/// GET /warehouse
pub async fn index(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    Ok(view("pages.warehouse.index", data! { page => page(&session, "index") })
        .with_html("auto_attrs", auto("dashboard", &[])))
}

/// GET /warehouse/inventory
pub async fn inventory(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<InventoryQuery>,
) -> laravel::Result<View> {
    let filters = InventoryFilters::from(|key| match key {
        "warehouse" => query.warehouse.clone(),
        "q" => query.q.clone(),
        _ => None,
    });
    Ok(view(
        "pages.warehouse.inventory",
        data! { page => page(&session, "inventory") },
    )
    .with_html("auto_attrs", auto("inventory", &filters.pairs()))
    .with_html("linker_attrs", mount_linker(&user).await?))
}

/// GET /warehouse/movements
pub async fn movements(
    user: Authenticated<User>,
    session: Session,
    Query(query): Query<MovementQuery>,
) -> laravel::Result<View> {
    let filters = MovementFilters::from(|key| match key {
        "warehouse" => query.warehouse.clone(),
        "product" => query.product.clone(),
        "type" => query.r#type.clone(),
        _ => None,
    });
    Ok(view(
        "pages.warehouse.movements",
        data! { page => page(&session, "movements") },
    )
    .with_html("auto_attrs", auto("movements", &filters.pairs()))
    .with_html("linker_attrs", mount_linker(&user).await?))
}

// ---------------------------------------------------------------- receive / adjust (form posts)

#[laravel::input]
#[validate(authenticated)]
pub struct ReceiveForm {
    warehouse_id: i64,
    inventory_product_id: i64,
    #[validate(required, max_length(48))]
    batch_number: String,
    #[validate(min_value(1), max_value(100_000_000))]
    quantity: i64,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    #[validate(max_length(500))]
    note: Option<String>,
}

/// `Y-m-d` (an `<input type="date">`), or `None` for empty.

async fn do_receive(
    user: i64,
    warehouse_id: i64,
    product_id: i64,
    batch: &str,
    quantity: i64,
    expires: Option<Date>,
    note: &str,
) -> laravel::Result<()> {
    warehouse::receive_for_user(user, warehouse_id, product_id, batch, quantity, expires, note).await
}

/// POST /warehouse/inventory/receive
pub async fn receive(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<ReceiveForm>,
) -> laravel::Result<Redirect> {
    let expires = date_input("expires_at", form.expires_at.as_deref())?;
    do_receive(
        user.id,
        form.warehouse_id,
        form.inventory_product_id,
        &form.batch_number,
        form.quantity,
        expires,
        form.note.as_deref().unwrap_or_default(),
    )
    .await?;
    Ok(back(&session, "入庫完成，庫存異動已記錄。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AdjustForm {
    #[validate(min_value(0), max_value(100_000_000))]
    new_quantity: i64,
    #[validate(required, max_length(500))]
    note: String,
}

/// POST /warehouse/inventory/{stock}/adjust
pub async fn adjust(
    user: Authenticated<User>,
    session: Session,
    Params(stock): Params<i64>,
    Valid(form): Valid<AdjustForm>,
) -> laravel::Result<Redirect> {
    let quantity = i32::try_from(form.new_quantity).unwrap_or(i32::MAX);
    atomically!(warehouse::adjust_to(stock, quantity, Some(user.id), &form.note).await)?;
    Ok(back(&session, "盤點調整完成。"))
}
