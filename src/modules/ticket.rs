//! PHP `TicketController`, `TicketViewComposer`, `TicketLinker` and `TicketPolicy`: the ticket
//! list with two versions of the new-ticket wizard.
//!
//! | | server `next()` / `submit()` | local `quickSubmit()` |
//! |---|---|---|
//! | step changes | one round trip each | client only, no request |
//! | draft | on the server (the browser can't see or change it) | client state (gone on reload) |
//! | flow guard | skipping a step is a conflict | none: the server doesn't know the step |
//! | validation | every step, and again on submit | once, on submit |

use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::db::col;
use laravel::prelude::*;
use laravel::view::Html;
use serde_json::{Value, json};

use super::issue::{Filters, label, options, user_names};
use crate::cg::render::fragment_user;
use crate::lang;
use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES};
use crate::models::{Ticket, User};
use crate::pagination::{PagerRender, page_number, pager};
use crate::support::format_php_datetime;
use crate::support::search::like_pattern;

/// The fragments' `data-render-name` (PHP: `TicketController`).
pub const FRAGMENT: &str = "ticket";

/// The wizard's steps; the last one is the review page and has no fields.
pub const STEPS: i64 = 3;
pub const LIST_SCOPE: &str = "ticketList";
/// Server wizard: one round trip per step.
pub const SCOPE: &str = "ticketWizard";
pub const MODAL: &str = "newTicket";
/// Local wizard: no request before submitting.
pub const QUICK_SCOPE: &str = "ticketQuickWizard";
pub const QUICK_MODAL: &str = "quickTicket";

const PER_PAGE: u64 = 10;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    cg_component::runtime::render::register("App\\Http\\Controllers\\TicketController", render);
    crate::linker::ticket::register();
}

/// PHP `TicketPolicy::view` / `update`: the reporter or the assignee. The render endpoint takes
/// ids from the browser, so this is what stops "change the number, read someone else's".
pub(crate) fn owns(user: &User, ticket: &Ticket) -> bool {
    ticket.user_id == user.id || ticket.assign_user_id == Some(user.id)
}

/// Not soft-deleted tickets.
fn tickets() -> laravel::db::Builder<Ticket> {
    Ticket::query().filter(col("deleted_at").is_null())
}

pub(crate) async fn find(id: i64) -> laravel::Result<Option<Ticket>> {
    tickets().filter(Ticket::id.eq(id)).first().await
}

/// The reporter's tickets matching the filters.
pub(crate) fn query(user: i64, filters: &Filters) -> laravel::db::Builder<Ticket> {
    let mut query = tickets().filter(Ticket::user_id.eq(user));
    let keyword = filters.keyword.trim();
    if !keyword.is_empty() {
        let pattern = like_pattern(keyword);
        query = query.filter(
            col("code").like_case_sensitive(&pattern)
                | col("title").like_case_sensitive(&pattern)
                | col("description").like_case_sensitive(&pattern),
        );
    }
    if !filters.status.is_empty() {
        query = query.filter(Ticket::status.eq(filters.status.as_str()));
    }
    if !filters.product.is_empty() {
        query = query.filter(Ticket::product.eq(filters.product.as_str()));
    }
    query
}

fn chips(locale: &str, ticket: &Ticket) -> Value {
    json!({
        "id": ticket.id,
        "code": ticket.code,
        "status": ticket.status,
        "status_label": label(locale, "status", &ticket.status),
        "product_label": label(locale, "product", &ticket.product),
        "category_label": label(locale, "category", &ticket.category),
        "enable": ticket.enable,
        "title": ticket.title,
        "description": ticket.description,
        "updated_at": format_php_datetime(ticket.updated_at),
    })
}

/// What `partials/ticket/{list,results}.html` read (PHP `TicketViewComposer`).
pub(crate) async fn list_data(locale: &str, user: &User, filters: &Filters, page: u64) -> laravel::Result<Value> {
    let total = query(user.id, filters).count().await?;
    let rows: Vec<Ticket> = query(user.id, filters)
        .order_by(col("updated_at").desc())
        .for_page(page, PER_PAGE)
        .get()
        .await?;
    let assignees = user_names(&rows.iter().filter_map(|t| t.assign_user_id).collect::<Vec<_>>()).await?;
    let tickets: Vec<Value> = rows
        .iter()
        .map(|ticket| {
            let mut view = chips(locale, ticket);
            view["excerpt"] = Value::from(cg_component::php::str_limit(
                ticket.description.as_deref().unwrap_or_default(),
                120,
                "...",
            ));
            view["assignee"] = ticket.assign_user_id.and_then(|id| assignees.get(&id).cloned()).into();
            view
        })
        .collect();
    let mut render_params = vec![("mode", "results".to_owned())];
    render_params.extend(filters.pairs().into_iter().filter(|(_, v)| !v.is_empty()));
    let render = PagerRender {
        name: FRAGMENT,
        params: render_params,
        target: "#ticket-list-results",
    };
    Ok(json!({
        "tickets": tickets,
        "total": total,
        "pager": pager(locale, total, PER_PAGE, page, "/ticket/index", &filters.pairs(), Some(&render)),
        "state_init": {
            "keyword": filters.keyword, "status": filters.status, "product": filters.product, "matchCount": total,
            // 四個視窗預設關閉；寫出來是為了「這一頁有哪些視窗」看模板就知道
            MODAL: false, QUICK_MODAL: false, "ticketPreview": false, "ticketGuide": false,
        },
        "statuses": options(locale, "status", &STATUSES),
        "products": options(locale, "product", &PRODUCTS),
    }))
}

/// The wizard's options and step headings.
pub(crate) fn wizard_data(locale: &str, variant: &str) -> Value {
    let t = |key: &str| lang::trans(locale, key, &[]);
    json!({
        // 白名單：variant 來自 render 的 params，認不得就走比較嚴的伺服器版
        "variant": if variant == "local" { "local" } else { "server" },
        "steps": (1..=STEPS).map(|n| json!({ "label": t(&format!("ticket.wizard.step{n}")), "hint": t(&format!("ticket.wizard.step{n}_hint")) })).collect::<Vec<_>>(),
        "products": options(locale, "product", &PRODUCTS),
        "categories": options(locale, "category", &CATEGORIES),
    })
}

pub(crate) async fn detail_data(locale: &str, ticket: &Ticket) -> laravel::Result<Value> {
    let mut ids = vec![ticket.user_id];
    ids.extend(ticket.assign_user_id);
    let names = user_names(&ids).await?;
    let mut view = chips(locale, ticket);
    view["reporter"] = names.get(&ticket.user_id).cloned().into();
    view["assignee"] = ticket.assign_user_id.and_then(|id| names.get(&id).cloned()).into();
    Ok(view)
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    crate::linker::ticket::mount(user).await
}

/// The render fragments: `list`, `results`, `detail`, `page`, or the wizard (`form`).
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    let user = fragment_user(&input).await?;
    let locale = lang::default_locale_for(&input);
    let mode = input.param("mode").unwrap_or("form");

    if mode == "list" || mode == "results" {
        let filters = Filters::from(
            input.param("keyword").unwrap_or_default(),
            input.param("status").unwrap_or_default(),
            input.param("product").unwrap_or_default(),
        );
        let list = list_data(&locale, &user, &filters, page_number(input.param("page"))).await?;
        if mode == "results" {
            return view("partials.ticket.results", data! { list => list }).render();
        }
        return view(
            "partials.ticket.list",
            data! {
                list => list,
                server_wizard => wizard_data(&locale, "server"),
                local_wizard => wizard_data(&locale, "local"),
                standalone => input.method == RenderMethod::Page,
                current_path => "/ticket/index",
            },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    let id: i64 = input.param("id").and_then(|id| id.parse().ok()).unwrap_or(0);
    let ticket = if id > 0 {
        Some(find(id).await?.or_abort(404)?)
    } else {
        None
    };
    if let Some(ticket) = &ticket {
        laravel::abort_unless(owns(&user, ticket), 403)?;
    }

    if mode == "detail" || mode == "page" {
        let ticket = ticket.ok_or_else(|| laravel::abort(404))?;
        let detail = detail_data(&locale, &ticket).await?;
        if mode == "detail" {
            return view(
                "partials.ticket.detail",
                data! { ticket => detail, standalone => false },
            )
            .render();
        }
        return view(
            "partials.ticket.page",
            data! {
                ticket => detail,
                standalone => true,
                current_path => format!("/ticket/view/{}", ticket.id),
                menu_detail => ticket.code.clone(),
            },
        )
        .with_html("linker_attrs", mount(&user).await?)
        .render();
    }

    let wizard = wizard_data(&locale, input.param("variant").unwrap_or("server"));
    view("partials.ticket.form", data! { wizard => wizard }).render()
}
