use cg_component::runtime::linker::{self, Action, Args, FailureKind, LinkerComponent, LinkerContext, LinkerResponse};
use laravel::model::create;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::lang;
use crate::linker::actions::{action, fragment};
use crate::models::issue_enum::{CATEGORIES, PRODUCTS};
use crate::models::{Ticket, User};
use crate::modules::issue::Filters;
use crate::modules::ticket::{FRAGMENT, LIST_SCOPE, MODAL, QUICK_MODAL, QUICK_SCOPE, SCOPE, STEPS, query};

pub fn register() {
    linker::register::<TicketLinker>();
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<TicketLinker, User>(user, Args::new()).await?.html(),
    ))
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
                let mut rules = crate::linker::validation::Rules::new(&args, &locale);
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
                let mut rules = crate::linker::validation::Rules::new(&args, &locale);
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
