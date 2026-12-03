//! PHP `TestController`：Linker 測試頁。

use cg_component::runtime::linker;
use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::{Html, View};

use crate::linker::warehouse_transfer;
use crate::linker::{TestLinker, WarehouseTransferLinker};
use crate::models::User;

pub async fn index(user: Authenticated<User>) -> laravel::Result<View> {
    let mount = linker::mount::<TestLinker, User>(&user, linker::Args::new()).await?;

    Ok(view("pages.test.index", data! {}).with_html("linker_attrs", Html::raw(mount.html())))
}

/// PHP `TestWarehouseTransferController::index`: the stateless cross-warehouse transfer demo.
pub async fn stateless_transfer(user: Authenticated<User>) -> laravel::Result<View> {
    let mount = linker::mount::<WarehouseTransferLinker, User>(&user, linker::Args::new()).await?;

    Ok(view(
        "pages.test.stateless-transfer",
        data! {
            warehouses => warehouse_transfer::warehouses(0).await?,
            request_id => laravel::str::uuid().to_string(),
        },
    )
    .with_html("linker_attrs", Html::raw(mount.html())))
}
