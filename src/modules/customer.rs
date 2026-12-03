//! PHP `CustomerController`, `CustomerViewComposer`, `CustomerRequest`, `CustomerPolicy` and
//! `CustomerLinker`: the customer list, detail page and form.

use cg_component::runtime::render::RenderInput;
use laravel::db::col;
use laravel::prelude::*;
use laravel::view::Html;
use serde_json::{Value, json};

use crate::cg::render::{fragment_user, page_path};
use crate::models::{Customer, User};
use crate::pagination::{PagerRender, page_number, pager};
use crate::support::search::like_pattern;

/// The fragments' `data-render-name` (PHP: `CustomerController`).
pub const FRAGMENT: &str = "customer";

const PER_PAGE: u64 = 20;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    crate::linker::customer::register();
}

/// The user's customers matching `keyword`, latest first.
pub(crate) fn query(user: i64, keyword: &str) -> laravel::db::Builder<Customer> {
    let mut query = Customer::query().filter(Customer::user_id.eq(user));
    if !keyword.is_empty() {
        // LIKE 的萬用字元要逃逸，否則使用者輸入 % 就是全表掃描
        let pattern = like_pattern(keyword);
        query = query.filter(col("name").like_case_sensitive(&pattern) | col("email").like_case_sensitive(&pattern));
    }
    query
}

/// What `partials/customer/results.html` reads (PHP `CustomerViewComposer`).
pub(crate) async fn list_data(
    locale: &str,
    user: &User,
    keyword: &str,
    page: u64,
    path: &str,
) -> laravel::Result<Value> {
    let total = query(user.id, keyword).count().await?;
    let customers: Vec<Customer> = query(user.id, keyword)
        .order_by(col("id").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    let render = PagerRender {
        name: FRAGMENT,
        params: vec![("mode", "results".to_owned())],
        target: "#customer-list-results",
    };
    Ok(json!({
        "customers": customers.iter().map(Customer::to_view).collect::<Vec<_>>(),
        "total": total,
        "pager": pager(locale, total, PER_PAGE, page, path, &[("keyword", keyword.to_owned())], Some(&render)),
        "customer_keyword": keyword,
    }))
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    crate::linker::customer::mount(user).await
}

/// The render fragments (PHP `renderCallSafely`): `results`, `list`, `detail`, `page`, or the form.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    // render 端點本身是公開的，授權由這裡負責
    let user = fragment_user(&input).await?;
    let locale = crate::lang::default_locale_for(&input);
    let mode = input.param("mode").unwrap_or("form");
    let keyword = input.param("keyword").unwrap_or_default().trim().to_owned();
    let page = page_number(input.param("page"));
    let standalone = input.method == cg_component::runtime::render::RenderMethod::Page;
    let path = page_path(&input, "/customer/index");

    if mode == "results" || mode == "list" {
        let list = list_data(&locale, &user, &keyword, page, "/customer/index").await?;
        let template = if mode == "results" {
            "partials.customer.results"
        } else {
            "partials.customer.list"
        };
        return view(
            template,
            data! { list => list, customer => Value::Null, standalone => standalone, current_path => path },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    let id: i64 = input.param("id").and_then(|id| id.parse().ok()).unwrap_or(0);
    let customer = if id > 0 {
        let customer = Customer::find(id).await?.or_abort(404)?;
        laravel::abort_unless(customer.user_id == user.id, 403)?;
        Some(customer)
    } else {
        None
    };

    if mode == "detail" || mode == "page" {
        let customer = customer.ok_or_else(|| laravel::abort(404))?;
        let template = if mode == "page" {
            "partials.customer.page"
        } else {
            "partials.customer.detail"
        };
        return view(
            template,
            data! { customer => customer.to_view(), standalone => mode == "page", current_path => path, menu_detail => customer.name.clone() },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    view(
        "partials.customer.form",
        data! { customer => customer.as_ref().map(Customer::to_view) },
    )
    .render()
}
