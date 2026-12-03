//! PHP `ComponentCatalogController` and `ComponentProductDemoController`: the Cluster demos.
//! Development surfaces: 404 unless `APP_DEBUG` (PHP `cg-components.showcase.enabled`).

use cg_component::Component;
use laravel::prelude::*;
use laravel::view::View;

use crate::demo::{component_product, component_showcase};

#[laravel::query]
pub struct PageQuery {
    page: Option<String>,
}

/// `?page=` must look like a page key (`^[a-z][a-z0-9-]*$`).
fn active_page(query: PageQuery) -> laravel::Result<String> {
    let page = query.page.unwrap_or_else(|| "overview".to_owned());
    let mut chars = page.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    laravel::abort_unless(valid, 404)?;
    Ok(page)
}

/// GET /component-catalog
pub async fn catalog(Query(query): Query<PageQuery>) -> laravel::Result<View> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;
    let page = active_page(query)?;
    let cluster = component_showcase::make(&page, "/component-catalog");
    laravel::abort_unless(cluster.find_page(&page).is_some(), 404)?;
    Ok(view("pages.component-catalog", data! {}).with_html("cluster", cluster.render()))
}

/// GET /component-product-demo
pub async fn product(Query(query): Query<PageQuery>) -> laravel::Result<View> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;
    let page = active_page(query)?;
    let cluster = component_product::make(&page, "/component-product-demo");
    laravel::abort_unless(cluster.find_page(&page).is_some(), 404)?;
    Ok(view("pages.component-product-demo", data! { hide_menu => true }).with_html("cluster", cluster.render()))
}
