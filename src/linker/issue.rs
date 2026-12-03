use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::issues::IssueData;
use crate::lang;
use crate::linker::actions::{action, fragment};
use crate::linker::validation::Rules;
use crate::models::issue_enum::{CATEGORIES, PRODUCTS, STATUSES};
use crate::models::{Customer, Issue, User};
use crate::modules::issue::{self, FRAGMENT, Filters};

// ---------------------------------------------------------------- Linker

/// The browser's file ids: an array, or FileDrop's comma-separated hidden field.
fn file_ids(value: Option<&Value>) -> Vec<i64> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()))
            .collect(),
        Some(Value::String(text)) => text.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        Some(Value::Number(n)) => n.as_i64().into_iter().collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|id| *id > 0)
    .collect()
}

fn policy(locale: &str) -> LinkerResponse {
    LinkerResponse::policy(&lang::trans(locale, "linker.policy", &[]))
}

fn service(message: String) -> LinkerResponse {
    LinkerResponse::fail(linker::FailureKind::Service).message(&message)
}

/// The reporter side (PHP `IssueLinker`): own issues, open new ones, add details, confirm
/// closing. It answers data and `render.fragment` actions, never HTML.
#[derive(Default, Serialize, Deserialize)]
pub struct IssueLinker {
    editing: Option<i64>,
    filters: Filters,
}

impl LinkerComponent for IssueLinker {
    const ALIAS: &'static str = "issue";
    const METHODS: &'static [&'static str] = &["filter", "edit", "reset", "save", "changeStatus", "reply"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/issue/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let user_id: i64 = context.user.parse().unwrap_or_default();
        let Some(user) = User::find(user_id).await? else {
            return Ok(policy(&lang::linker_locale(context)));
        };
        let locale = lang::linker_locale(context);
        let mut rules = Rules::new(&args, &locale);
        Ok(match method {
            "filter" => {
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                let status = rules.string("status", false, 255).unwrap_or_default();
                let product = rules.string("product", false, 255).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.filters = Filters::from(&keyword, &status, &product);
                let count = issue::query(user.id, &self.filters).count().await?;
                let mut params = json!({ "mode": "results" });
                for (key, value) in self.filters.pairs() {
                    params[key] = Value::from(value);
                }
                LinkerResponse::ok()
                    .data("matchCount", count)
                    .data("hasFilter", self.filters != Filters::default())
                    .then(fragment("#issue-list-results", FRAGMENT, params, false))
            }
            "edit" => {
                let Some(id) = rules.integer("id", true) else {
                    return Ok(rules.failed());
                };
                match Issue::find(id).await? {
                    Some(issue) if issue.can_be_updated_by(&user).await? => {}
                    _ => return Ok(policy(&locale)),
                }
                self.editing = Some(id);
                LinkerResponse::ok()
                    .data("editing", id)
                    .then(action("state.clear", json!({ "scope": "issueForm" })))
                    .then(fragment(
                        "#issue-form-host",
                        FRAGMENT,
                        json!({ "mode": "form", "id": id.to_string() }),
                        true,
                    ))
                    .then(action("dom.scrollTo", json!({ "target": "#issue-form-host" })))
                    .then(action("form.focus", json!({ "target": "[name=subject]" })))
            }
            "reset" => {
                self.editing = None;
                LinkerResponse::ok()
                    .data("editing", Value::Null)
                    .then(action("state.clear", json!({ "scope": "issueForm" })))
                    .then(fragment("#issue-form-host", FRAGMENT, json!({ "mode": "form" }), true))
            }
            "save" => self.save(&user, &locale, &args).await?,
            "changeStatus" => {
                let id = rules.integer("id", true);
                let status = rules.string("status", true, 255);
                let (Some(id), Some(status)) = (id, status) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                };
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                }
                if !issue.can_be_transitioned_by(&user).await? {
                    return Ok(policy(&locale));
                }
                let from = issue::label(&locale, "status", &issue.status);
                if !crate::actions::issues::transition(&locale, &mut issue, &user, &status, false).await? {
                    return Ok(service(lang::trans(
                        &locale,
                        "issue.transition_denied",
                        &[("from", from), ("to", issue::label(&locale, "status", &status))],
                    )));
                }
                LinkerResponse::ok()
                    .data("status", &status)
                    .then(Action::toast(
                        "success",
                        &lang::trans(
                            &locale,
                            "issue.status_changed",
                            &[("status", issue::label(&locale, "status", &status))],
                        ),
                    ))
                    .then(fragment(
                        "#issue-detail-host",
                        FRAGMENT,
                        json!({ "mode": "detail", "id": issue.id.to_string() }),
                        false,
                    ))
            }
            _ => {
                let id = rules.integer("id", true);
                let body = rules.string("body", true, 4000);
                let internal = rules.boolean("internal");
                let (Some(id), Some(body)) = (id, body) else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(service(lang::trans(&locale, "issue.missing", &[])));
                };
                if !issue.can_be_commented_on_by(&user).await? {
                    let message = if issue.is_closed() {
                        lang::trans(&locale, "issue.closed_no_comment", &[])
                    } else {
                        lang::trans(&locale, "linker.policy", &[])
                    };
                    return Ok(LinkerResponse::policy(&message));
                }
                // 開單者把 internal 打勾（或直接送 true）也不算數
                if internal && !issue.can_be_viewed_internally_by(&user).await? {
                    return Ok(policy(&locale));
                }
                crate::actions::issues::comment(&locale, &mut issue, &user, &body, internal).await?;
                LinkerResponse::ok()
                    .data("replied", true)
                    .then(Action::toast("success", &lang::trans(&locale, "issue.replied", &[])))
                    .then(action("state.clear", json!({ "scope": "issueReply" })))
                    .then(fragment(
                        "#issue-detail-host",
                        FRAGMENT,
                        json!({ "mode": "detail", "id": issue.id.to_string() }),
                        false,
                    ))
            }
        })
    }
}

impl IssueLinker {
    /// Opens or updates: which one is the server's choice (`editing`), not the browser's.
    async fn save(&mut self, user: &User, locale: &str, args: &Args) -> laravel::Result<LinkerResponse> {
        let mut rules = Rules::new(args, locale);
        let subject = rules.string("subject", true, 160);
        let description = rules.string("description", true, 8000);
        let product = rules.string("product", true, 255);
        let category = rules.string("category", true, 255);
        let customer_id = rules.integer("customer_id", false);
        let (Some(subject), Some(description), Some(product), Some(category)) =
            (subject, description, product, category)
        else {
            return Ok(rules.failed());
        };
        if !rules.passes() {
            return Ok(rules.failed());
        }

        let mut existing = None;
        if let Some(id) = self.editing {
            let Some(issue) = Issue::find(id).await? else {
                return Ok(LinkerResponse::fail(linker::FailureKind::Expired));
            };
            if !issue.can_be_updated_by(user).await? {
                return Ok(policy(locale));
            }
            existing = Some(issue);
        }

        // 下拉選單的值要驗，而且客戶必須是自己的（寫入型 IDOR）
        let mut errors: Vec<(&str, String)> = Vec::new();
        if !PRODUCTS.contains(&product.as_str()) {
            errors.push(("product", lang::trans(locale, "issue.validation.product", &[])));
        }
        if !CATEGORIES.contains(&category.as_str()) {
            errors.push(("category", lang::trans(locale, "issue.validation.category", &[])));
        }
        let customer_id = customer_id.filter(|id| *id != 0);
        if let Some(id) = customer_id
            && !Customer::query()
                .filter(Customer::id.eq(id) & Customer::user_id.eq(user.id))
                .exists()
                .await?
        {
            errors.push(("customer_id", lang::trans(locale, "issue.validation.customer", &[])));
        }
        if !errors.is_empty() {
            return Ok(LinkerResponse::validation(
                errors.iter().map(|(field, message)| (*field, message.as_str())),
            ));
        }

        let data = IssueData {
            subject,
            description,
            product,
            category,
            customer_id,
        };
        let files = file_ids(args.get("files"));
        let editing = existing.is_some();
        let code = match existing {
            Some(mut issue) => {
                crate::actions::issues::update_issue(locale, &mut issue, user, data, &files).await?;
                issue.code
            }
            None => crate::actions::issues::create_issue(user, data, &files).await?.code,
        };
        self.editing = None;

        let mut params = json!({ "mode": "results" });
        for (key, value) in self.filters.pairs() {
            params[key] = Value::from(value);
        }
        Ok(LinkerResponse::ok()
            .data("editing", Value::Null)
            .data("savedCode", &code)
            .then(Action::toast(
                "success",
                &lang::trans(
                    locale,
                    if editing { "issue.updated" } else { "issue.created" },
                    &[("code", code.clone())],
                ),
            ))
            .then(action("state.clear", json!({ "scope": "issueForm" })))
            .then(fragment("#issue-form-host", FRAGMENT, json!({ "mode": "form" }), true))
            .then(fragment("#issue-list-results", FRAGMENT, params, false)))
    }
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<IssueLinker, User>(user, Args::new()).await?.html(),
    ))
}
