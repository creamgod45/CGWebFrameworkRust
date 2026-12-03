//! PHP `TicketController`, `TicketViewComposer`, `TicketLinker` and `TicketPolicy`: the ticket
//! list with two versions of the new-ticket wizard.
//!
//! | | server `next()` / `submit()` | local `quickSubmit()` |
//! |---|---|---|
//! | step changes | one round trip each | client only, no request |
//! | draft | on the server (the browser can't see or change it) | client state (gone on reload) |
//! | flow guard | skipping a step is a conflict | none: the server doesn't know the step |
//! | validation | every step, and again on submit | once, on submit |

use cg_component::runtime::linker::{self, Action, Args, FailureKind, LinkerComponent, LinkerContext, LinkerResponse};
use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::issue::{Filters, action, format_time, fragment, label, options, user_names};
use super::{PagerRender, fragment_user, like_pattern, page_number, pager};
use crate::lang;
use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES};
use crate::models::{Ticket, User};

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
    linker::register::<TicketLinker>();
}

/// PHP `TicketPolicy::view` / `update`: the reporter or the assignee. The render endpoint takes
/// ids from the browser, so this is what stops "change the number, read someone else's".
fn owns(user: &User, ticket: &Ticket) -> bool {
    ticket.user_id == user.id || ticket.assign_user_id == Some(user.id)
}

/// Not soft-deleted tickets.
fn tickets() -> laravel::db::Builder<Ticket> {
    Ticket::query().filter(col("deleted_at").is_null())
}

async fn find(id: i64) -> laravel::Result<Option<Ticket>> {
    tickets().filter(Ticket::id.eq(id)).first().await
}

/// The reporter's tickets matching the filters.
fn query(user: i64, filters: &Filters) -> laravel::db::Builder<Ticket> {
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
        "updated_at": format_time(ticket.updated_at),
    })
}

/// What `partials/ticket/{list,results}.html` read (PHP `TicketViewComposer`).
async fn list_data(locale: &str, user: &User, filters: &Filters, page: u64) -> laravel::Result<Value> {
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
fn wizard_data(locale: &str, variant: &str) -> Value {
    let t = |key: &str| lang::trans(locale, key, &[]);
    json!({
        // 白名單：variant 來自 render 的 params，認不得就走比較嚴的伺服器版
        "variant": if variant == "local" { "local" } else { "server" },
        "steps": (1..=STEPS).map(|n| json!({ "label": t(&format!("ticket.wizard.step{n}")), "hint": t(&format!("ticket.wizard.step{n}_hint")) })).collect::<Vec<_>>(),
        "products": options(locale, "product", &PRODUCTS),
        "categories": options(locale, "category", &CATEGORIES),
    })
}

async fn detail_data(locale: &str, ticket: &Ticket) -> laravel::Result<Value> {
    let mut ids = vec![ticket.user_id];
    ids.extend(ticket.assign_user_id);
    let names = user_names(&ids).await?;
    let mut view = chips(locale, ticket);
    view["reporter"] = names.get(&ticket.user_id).cloned().into();
    view["assignee"] = ticket.assign_user_id.and_then(|id| names.get(&id).cloned()).into();
    Ok(view)
}

async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<TicketLinker, User>(user, Args::new()).await?.html(),
    ))
}

/// GET /ticket/index
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let text = |key: &str| query.get(key).and_then(|v| v.as_text()).unwrap_or_default().to_owned();
    let filters = Filters::from(&text("keyword"), &text("status"), &text("product"));
    Ok(view(
        "pages.ticket.index",
        data! {
            list => list_data(&locale, &user, &filters, page_number(Some(&text("page")))).await?,
            server_wizard => wizard_data(&locale, "server"),
            local_wizard => wizard_data(&locale, "local"),
        },
    )
    .with_html("linker_attrs", mount(&user).await?))
}

/// GET /ticket/view/{ticket}
pub async fn show(user: Authenticated<User>, session: Session, Params(id): Params<i64>) -> laravel::Result<View> {
    let ticket = find(id).await?.or_abort(404)?;
    laravel::abort_unless(owns(&user, &ticket), 403)?;
    let locale = lang::locale(&session);
    Ok(view("pages.ticket.view", data! { ticket => detail_data(&locale, &ticket).await?, standalone => true, menu_detail => ticket.code.clone() })
        .with_html("linker_attrs", mount(&user).await?))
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

// ---------------------------------------------------------------- Linker

/// Each step's own rules (PHP `stepErrors`): empty when the step passes.
fn step_errors(locale: &str, step: i64, values: &Map<String, Value>) -> Vec<(&'static str, String)> {
    let text = |key: &str| match values.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    let mut errors = Vec::new();
    match step {
        1 => {
            if !PRODUCTS.contains(&text("product").as_str()) {
                errors.push(("product", lang::trans(locale, "ticket.validation.product", &[])));
            }
            if !CATEGORIES.contains(&text("category").as_str()) {
                errors.push(("category", lang::trans(locale, "ticket.validation.category", &[])));
            }
        }
        2 => {
            let title = text("title");
            let title = title.trim();
            if title.is_empty() || title.chars().count() > 160 {
                errors.push(("title", lang::trans(locale, "ticket.validation.title", &[])));
            }
            // 上限跟著 migration 的 string()（255）走
            if text("description").chars().count() > 255 {
                errors.push(("description", lang::trans(locale, "ticket.validation.description", &[])));
            }
        }
        _ => {}
    }
    errors
}

/// PHP `filter_var($v, FILTER_VALIDATE_BOOL)` with a default of true.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"),
        Some(_) => false,
    }
}

/// The fields a step keeps in the draft. Anything else the browser sends is dropped.
fn step_values(step: i64, values: &Map<String, Value>) -> Map<String, Value> {
    let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut out = Map::new();
    match step {
        1 => {
            out.insert("product".into(), text("product").into());
            out.insert("category".into(), text("category").into());
            out.insert("enable".into(), truthy(values.get("enable")).into());
        }
        2 => {
            out.insert("title".into(), text("title").trim().into());
            let description = text("description");
            let description = description.trim();
            out.insert(
                "description".into(),
                if description.is_empty() {
                    Value::Null
                } else {
                    description.into()
                },
            );
        }
        _ => {}
    }
    out
}

fn validation(errors: &[(&str, String)]) -> LinkerResponse {
    LinkerResponse::validation(errors.iter().map(|(field, message)| (*field, message.as_str())))
}

/// The ticket side (PHP `TicketLinker`). `max_step` is the furthest validated step, the real
/// gate; which card the browser shows (`step`) is display only.
#[derive(Serialize, Deserialize)]
pub struct TicketLinker {
    max_step: i64,
    draft: Map<String, Value>,
    filters: Filters,
}

impl Default for TicketLinker {
    fn default() -> Self {
        Self {
            max_step: 1,
            draft: Map::new(),
            filters: Filters::default(),
        }
    }
}

impl LinkerComponent for TicketLinker {
    const ALIAS: &'static str = "ticket";
    const METHODS: &'static [&'static str] = &["filter", "next", "submit", "quickSubmit", "restart"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/ticket/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = lang::linker_locale(context);
        let user: i64 = context.user.parse().unwrap_or_default();
        Ok(match method {
            "filter" => {
                let mut rules = super::rules::Rules::new(&args, &locale);
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                let status = rules.string("status", false, 255).unwrap_or_default();
                let product = rules.string("product", false, 255).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.filters = Filters::from(&keyword, &status, &product);
                let count = query(user, &self.filters).count().await?;
                LinkerResponse::ok().data("matchCount", count).then(fragment(
                    "#ticket-list-results",
                    FRAGMENT,
                    self.results_params(),
                    false,
                ))
            }
            "next" => {
                let mut rules = super::rules::Rules::new(&args, &locale);
                let Some(step) = rules.integer_between("step", true, 1, STEPS) else {
                    return Ok(rules.failed());
                };
                // 只能送「已經解鎖過」的那幾步：跳步只可能是改屬性或兩個分頁同時操作
                if step > self.max_step {
                    return Ok(LinkerResponse::fail(FailureKind::Conflict));
                }
                let errors = step_errors(&locale, step, &args);
                if !errors.is_empty() {
                    return Ok(validation(&errors));
                }
                // 同一步再走一次就是覆蓋：回頭改過的值要蓋掉舊的
                self.draft.extend(step_values(step, &args));
                let next = (step + 1).min(STEPS);
                self.max_step = self.max_step.max(next);
                LinkerResponse::ok().data("step", next).data("maxStep", self.max_step)
            }
            "submit" => {
                if self.max_step < STEPS {
                    return Ok(LinkerResponse::fail(FailureKind::Conflict));
                }
                // 寫進資料庫之前，整份草稿每一步再驗一次
                for step in 1..STEPS {
                    let errors = step_errors(&locale, step, &self.draft);
                    if !errors.is_empty() {
                        return Ok(validation(&errors));
                    }
                }
                let draft = std::mem::take(&mut self.draft);
                let ticket = create_ticket(user, &draft).await?;
                self.max_step = 1;
                LinkerResponse::ok()
                    .data("step", 1)
                    .data("maxStep", 1)
                    .data("savedCode", &ticket.code)
                    .then(Action::toast(
                        "success",
                        &lang::trans(&locale, "ticket.created", &[("code", ticket.code.clone())]),
                    ))
                    // 關掉彈出視窗、清掉精靈的草稿、換回乾淨的第一步、重畫清單
                    .then(Action::state_set(LIST_SCOPE, MODAL, false))
                    .then(Action::state_clear(SCOPE))
                    .then(fragment(
                        "#ticket-wizard-host",
                        FRAGMENT,
                        json!({ "mode": "form", "variant": "server" }),
                        true,
                    ))
                    .then(fragment("#ticket-list-results", FRAGMENT, self.results_params(), false))
            }
            "quickSubmit" => {
                let mut draft = Map::new();
                for step in 1..STEPS {
                    let errors = step_errors(&locale, step, &args);
                    if !errors.is_empty() {
                        // catch：整通呼叫是失敗的。把客戶端的 step 拉回出問題的那一張卡片，
                        // 否則錯誤訊息畫在 hidden 的面板裡
                        return Ok(validation(&errors).catch(Action::state_set(QUICK_SCOPE, "step", step)));
                    }
                    for (key, value) in step_values(step, &args) {
                        draft.entry(key).or_insert(value);
                    }
                }
                let ticket = create_ticket(user, &draft).await?;
                LinkerResponse::ok()
                    .data("step", 1)
                    .data("savedCode", &ticket.code)
                    .then(Action::toast(
                        "success",
                        &lang::trans(&locale, "ticket.created", &[("code", ticket.code.clone())]),
                    ))
                    .then(Action::state_set(LIST_SCOPE, QUICK_MODAL, false))
                    .then(Action::state_clear(QUICK_SCOPE))
                    .then(fragment(
                        "#ticket-quick-wizard-host",
                        FRAGMENT,
                        json!({ "mode": "form", "variant": "local" }),
                        true,
                    ))
                    .then(fragment("#ticket-list-results", FRAGMENT, self.results_params(), false))
            }
            _ => {
                self.max_step = 1;
                self.draft.clear();
                LinkerResponse::ok()
                    .data("step", 1)
                    .data("maxStep", 1)
                    .then(action("state.clear", json!({ "scope": SCOPE })))
                    .then(fragment(
                        "#ticket-wizard-host",
                        FRAGMENT,
                        json!({ "mode": "form", "variant": "server" }),
                        true,
                    ))
            }
        })
    }
}

impl TicketLinker {
    fn results_params(&self) -> Value {
        let mut params = json!({ "mode": "results" });
        for (key, value) in self.filters.pairs() {
            params[key] = Value::from(value);
        }
        params
    }
}

/// The write both wizards share. The code is max id + 1; a collision on the unique index
/// retries with a fresh number.
async fn create_ticket(user: i64, draft: &Map<String, Value>) -> laravel::Result<Ticket> {
    let text = |key: &str| draft.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut attempt = 0;
    loop {
        let result = create!(Ticket {
            code: Ticket::next_code().await?,
            title: text("title"),
            description: draft.get("description").and_then(Value::as_str).map(str::to_owned),
            product: text("product"),
            category: text("category"),
            status: "open",
            user_id: user,
            enable: draft.get("enable").and_then(Value::as_bool).unwrap_or(true),
            assign_user_id: None::<i64>,
            closed_at: None::<laravel::time::Timestamp>,
            deleted_at: None::<laravel::time::Timestamp>,
        })
        .await;
        match result {
            Ok(ticket) => return Ok(ticket),
            Err(_) if attempt < 2 => attempt += 1,
            Err(error) => return Err(error),
        }
    }
}
