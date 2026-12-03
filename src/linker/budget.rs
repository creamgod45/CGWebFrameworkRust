use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use laravel::model::create;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lang;
use crate::linker::validation::Rules;
use crate::models::{Budget, User};
use crate::modules::budget::{EDIT_MODAL, EDIT_STATE, SCOPE, page};

pub fn register() {
    linker::register::<BudgetLinker>();
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<BudgetLinker, User>(user, Args::new()).await?.html(),
    ))
}

// ---------------------------------------------------------------- Linker

/// `Y-m` (`<input type="month">`) → (`"2026"`, `"03"`), strictly.
fn year_month(text: &str) -> Option<(String, String)> {
    let (year, month) = text.split_once('-')?;
    let valid = year.len() == 4 && month.len() == 2 && year.bytes().chain(month.bytes()).all(|b| b.is_ascii_digit());
    let number: u32 = month.parse().ok()?;
    (valid && (1..=12).contains(&number)).then(|| (year.to_owned(), month.to_owned()))
}

/// PHP `is_numeric`.
fn numeric(text: &str) -> bool {
    let text = text.trim_start();
    !text.is_empty() && text.trim_end().len() == text.len() && text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// The form fields of `create` / `update`: month, threshold and value.
fn fields(rules: &mut Rules<'_>) -> Option<(String, String, String, String)> {
    let mouth = rules.string("mouth", true, usize::MAX);
    let threshold = rules.value("budget_threshold").map(value_text);
    let value = rules.value("budget_value").map(value_text);
    let parsed = mouth.as_deref().and_then(year_month);
    if mouth.is_some() && parsed.is_none() {
        rules.fail("mouth", "date_format", &[("format", "Y-m".to_owned())]);
    }
    for (field, text) in [("budget_threshold", &threshold), ("budget_value", &value)] {
        match text.as_deref() {
            None | Some("") => rules.fail(field, "required", &[]),
            Some(text) if !numeric(text) => rules.fail(field, "numeric", &[]),
            Some(_) => {}
        }
    }
    let (year, month) = parsed?;
    if !rules.passes() {
        return None;
    }
    Some((year, month, threshold?, value?))
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

/// The budget panel's Linker (PHP `BudgetLinker`): stateless, it keeps nothing between calls.
#[derive(Default, Serialize, Deserialize)]
pub struct BudgetLinker;

impl BudgetLinker {
    /// Only the user's own: not found and not yours look the same, so ids don't leak.
    async fn own(id: i64, user: i64) -> laravel::Result<Option<Budget>> {
        Budget::query()
            .filter(Budget::id.eq(id) & Budget::user_id.eq(user))
            .first()
            .await
    }

    async fn listing(user: i64, page_number: u64) -> laravel::Result<LinkerResponse> {
        Ok(LinkerResponse::ok().then(
            Action::new(
                "dom.repeat",
                json!({ "ref": "budget", "items": page(user, page_number).await? }),
            )
            .expect("dom.repeat arguments"),
        ))
    }
}

impl LinkerComponent for BudgetLinker {
    const ALIAS: &'static str = "budget";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["create", "show", "edit", "update", "delete"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/budget/index"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = lang::linker_locale(context);
        let user: i64 = context.user.parse().unwrap_or_default();
        if user == 0 {
            return Ok(LinkerResponse::policy(&lang::trans(
                &locale,
                "linker.unauthenticated",
                &[],
            )));
        }
        let mut rules = Rules::new(&args, &locale);
        let not_found = || {
            LinkerResponse::fail(linker::FailureKind::Service).message(&lang::trans(&locale, "budget.not_found", &[]))
        };
        Ok(match method {
            "create" => {
                let Some((year, mouth, threshold, value)) = fields(&mut rules) else {
                    return Ok(rules.failed());
                };
                create!(Budget {
                    year,
                    mouth,
                    value,
                    threshold,
                    user_id: user
                })
                .await?;
                // 建好就清空新增表單，連續輸入下一筆不用自己刪
                Self::listing(user, 1).await?.then(Action::reset(Some(".budget-form")))
            }
            "show" => {
                let page = rules.integer_between("page", false, 1, i64::MAX);
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                Self::listing(user, page.and_then(|p| u64::try_from(p).ok()).unwrap_or(1)).await?
            }
            "edit" => {
                let Some(id) = rules.integer("id", true) else {
                    return Ok(rules.failed());
                };
                let Some(budget) = Self::own(id, user).await? else {
                    return Ok(not_found());
                };
                // 先填再開 —— 反過來的話視窗會先閃一下上一筆的值
                let month = format!(
                    "{:04}-{:02}",
                    budget.year.trim().parse::<i64>().unwrap_or(0),
                    budget.mouth.trim().parse::<i64>().unwrap_or(0)
                );
                let mut response = LinkerResponse::ok();
                for (field, value) in [
                    ("id", Value::from(budget.id)),
                    ("mouth", Value::from(month)),
                    ("budget_threshold", Value::from(budget.threshold)),
                    ("budget_value", Value::from(budget.value)),
                ] {
                    response = response.then(Action::state_set(SCOPE, &format!("{EDIT_STATE}.{field}"), value));
                }
                response.then(Action::state_set(SCOPE, EDIT_MODAL, true))
            }
            "update" => {
                let id = rules.integer("id", true);
                let fields = fields(&mut rules);
                let (Some(id), Some((year, mouth, threshold, value))) = (id, fields) else {
                    return Ok(rules.failed());
                };
                let Some(mut budget) = Self::own(id, user).await? else {
                    return Ok(not_found());
                };
                laravel::model::update!(budget {
                    year,
                    mouth,
                    threshold,
                    value
                })
                .await?;
                Self::listing(user, 1)
                    .await?
                    .then(Action::state_set(SCOPE, EDIT_MODAL, false))
                    .then(Action::toast("success", &lang::trans(&locale, "budget.saved", &[])))
            }
            _ => {
                let Some(id) = rules.integer("id", true) else {
                    return Ok(rules.failed());
                };
                let Some(budget) = Self::own(id, user).await? else {
                    return Ok(not_found());
                };
                budget.delete().await?;
                Self::listing(user, 1)
                    .await?
                    .then(Action::toast("success", &lang::trans(&locale, "budget.deleted", &[])))
            }
        })
    }
}
