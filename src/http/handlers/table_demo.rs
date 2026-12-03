//! PHP `TableDemoController`: the Table demo page. Development only, like the PHP showcase.

use cg_component::runtime::linker;
use cg_component::table::TableRequest;
use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::view::{Html, View};

use crate::demo::table_demo;
use crate::linker::{TableDemoStatefulLinker, TableDemoStatelessLinker};
use crate::models::User;

pub async fn index(auth: Auth<User>, request: Request) -> laravel::Result<View> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;

    let table_request = TableRequest::with_query_string(table_demo::PATH, request.uri().query().unwrap_or_default());
    let mut page = view("pages.table-demo", data! {}).with_html("content", table_demo::make(&table_request));

    // Linker 端點需要登入：未登入只顯示說明。
    if let Some(user) = auth.user().await? {
        let stateless = linker::mount::<TableDemoStatelessLinker, User>(&user, linker::Args::new()).await?;
        let stateful = linker::mount::<TableDemoStatefulLinker, User>(&user, linker::Args::new()).await?;
        page = page
            .with_html("stateless_attrs", Html::raw(stateless.html()))
            .with_html("stateful_attrs", Html::raw(stateful.html()));
    }

    Ok(page)
}
