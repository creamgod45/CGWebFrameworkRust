use cg_component::runtime::linker::{self, Action, Args, FailureKind, LinkerComponent, LinkerContext, LinkerResponse};
use laravel::model::create;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::customers::{email_taken, sync_avatar};
use crate::lang;
use crate::linker::actions::action;
use crate::linker::validation::Rules;
use crate::models::{Customer, User};
use crate::modules::customer::{FRAGMENT, query};

pub fn register() {
    linker::register::<CustomerLinker>();
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<CustomerLinker, User>(user, Args::new()).await?.html(),
    ))
}

// ---------------------------------------------------------------- Linker

fn fragment(target: &str, params: Value, fresh: bool) -> Action {
    crate::linker::actions::fragment(target, FRAGMENT, params, fresh)
}

/// The customer page's Linker (PHP `CustomerLinker`). It never returns HTML: it answers data
/// and `render.fragment` actions. Which customer is being edited lives here, on the server.
#[derive(Default, Serialize, Deserialize)]
pub struct CustomerLinker {
    editing: Option<i64>,
    keyword: String,
}

impl LinkerComponent for CustomerLinker {
    const ALIAS: &'static str = "customer";
    const METHODS: &'static [&'static str] = &["search", "checkEmail", "edit", "reset", "save", "remove"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/customer/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let user: i64 = context.user.parse().unwrap_or_default();
        let locale = lang::linker_locale(context);
        let mut rules = Rules::new(&args, &locale);
        Ok(match method {
            "search" => {
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.keyword = keyword.clone();
                let count = query(user, &keyword).count().await?;
                LinkerResponse::ok()
                    .data("keyword", &keyword)
                    .data("matchCount", count)
                    .data("hasKeyword", !keyword.is_empty())
                    .then(fragment(
                        "#customer-list-results",
                        json!({ "mode": "results", "keyword": keyword }),
                        false,
                    ))
            }
            "checkEmail" => {
                let email = rules.email("email", true, 254);
                let id = rules.integer("id", false);
                let Some(email) = email.filter(|_| rules.passes()) else {
                    return Ok(rules.failed());
                };
                let taken = email_taken(&email.to_lowercase(), id).await?;
                LinkerResponse::ok().data("emailTaken", taken).data(
                    "emailHint",
                    if taken {
                        lang::trans(&locale, "customer.validation.email_taken", &[])
                    } else {
                        String::new()
                    },
                )
            }
            "edit" => {
                let Some(id) = rules.integer("id", true) else {
                    return Ok(rules.failed());
                };
                // 只能編輯自己的客戶（PHP CustomerPolicy::update）
                match Customer::find(id).await? {
                    Some(customer) if customer.user_id == user => {}
                    _ => return Ok(LinkerResponse::policy(linker::messages::POLICY)),
                }
                self.editing = Some(id);
                LinkerResponse::ok()
                    .data("editing", id)
                    .data("mode", "edit")
                    .then(action("state.clear", json!({ "scope": "customerForm" })))
                    .then(fragment("#customer-form-host", json!({ "id": id.to_string() }), true))
                    .then(action("dom.scrollTo", json!({ "target": "#customer-form-host" })))
                    .then(action("form.focus", json!({ "target": "[name=name]" })))
            }
            "reset" => {
                self.editing = None;
                LinkerResponse::ok()
                    .data("editing", Value::Null)
                    .data("mode", "create")
                    .then(action("state.clear", json!({ "scope": "customerForm" })))
                    .then(fragment("#customer-form-host", json!({}), true))
            }
            "save" => self.save(user, &locale, &args).await?,
            _ => {
                let id = rules.integer("id", true);
                let back = rules.boolean("back");
                let Some(id) = id.filter(|_| rules.passes()) else {
                    return Ok(rules.failed());
                };
                let Some(customer) = Customer::find(id).await? else {
                    return Ok(LinkerResponse::fail(FailureKind::Service).message(&lang::trans(
                        &locale,
                        "customer.missing",
                        &[],
                    )));
                };
                if customer.user_id != user {
                    return Ok(LinkerResponse::policy(linker::messages::POLICY));
                }
                let name = customer.name.clone();
                if let Some(path) = &customer.avatar {
                    crate::storage::delete_public(path).await;
                }
                customer.delete().await?;
                let response = LinkerResponse::ok().data("deletedId", id).then(Action::toast(
                    "success",
                    &lang::trans(&locale, "customer.deleted", &[("name", name)]),
                ));
                // 明細頁沒有清單可以重畫：換回整頁列表
                if back {
                    response.then(action(
                        "render.page",
                        json!({ "name": FRAGMENT, "params": { "mode": "list" }, "url": "/customer/index" }),
                    ))
                } else {
                    response.then(fragment(
                        "#customer-list-results",
                        json!({ "mode": "results", "keyword": self.keyword }),
                        false,
                    ))
                }
            }
        })
    }
}

impl CustomerLinker {
    /// Creates or updates: which one is the server's choice (`editing`), not the browser's.
    async fn save(&mut self, user: i64, locale: &str, args: &Args) -> laravel::Result<LinkerResponse> {
        let mut rules = Rules::new(args, locale);
        let name = rules.string("name", true, 128);
        let email = rules.email("email", true, 254);
        let mut optional = Vec::new();
        for (field, max) in [
            ("phone", 32),
            ("address", 255),
            ("city", 64),
            ("state", 64),
            ("country", 64),
            ("zip_code", 16),
        ] {
            optional.push(rules.string(field, false, max));
        }
        let avatar_file = rules.integer("avatar_file", false);
        let remove_avatar = rules.boolean("remove_avatar");
        if let Some(file_id) = avatar_file
            && crate::models::File::find(file_id).await?.is_none()
        {
            rules.fail("avatar_file", "exists", &[]);
        }
        let (Some(name), Some(email)) = (name, email) else {
            return Ok(rules.failed());
        };
        if !rules.passes() {
            return Ok(rules.failed());
        }
        let email = email.to_lowercase();

        let existing = match self.editing {
            Some(id) => match Customer::find(id).await? {
                Some(customer) if customer.user_id == user => Some(customer),
                Some(_) => return Ok(LinkerResponse::policy(linker::messages::POLICY)),
                None => return Ok(LinkerResponse::fail(FailureKind::Expired)),
            },
            None => None,
        };
        // email 唯一性要排除自己
        if email_taken(&email, self.editing).await? {
            return Ok(LinkerResponse::validation([(
                "email",
                lang::trans(locale, "customer.validation.email_taken", &[]).as_str(),
            )]));
        }

        let [phone, address, city, state, country, zip_code]: [Option<String>; 6] =
            optional.try_into().unwrap_or_default();
        let current_avatar = existing.as_ref().and_then(|c| c.avatar.clone());
        let avatar = sync_avatar(current_avatar, remove_avatar, avatar_file, None, user).await?;
        let editing = existing.is_some();
        let saved = match existing {
            Some(mut customer) => {
                laravel::model::update!(customer {
                    name,
                    email,
                    phone,
                    address,
                    city,
                    state,
                    country,
                    zip_code,
                    avatar
                })
                .await?;
                customer
            }
            None => {
                create!(Customer {
                    name,
                    email,
                    phone,
                    address,
                    city,
                    state,
                    country,
                    zip_code,
                    avatar,
                    user_id: user
                })
                .await?
            }
        };
        self.editing = None;

        let message = lang::trans(
            locale,
            if editing {
                "customer.updated"
            } else {
                "customer.created"
            },
            &[("name", saved.name.clone())],
        );
        Ok(LinkerResponse::ok()
            .data("editing", Value::Null)
            .data("mode", "create")
            .data("savedId", saved.id)
            .then(Action::toast("success", &message))
            .then(action("state.clear", json!({ "scope": "customerForm" })))
            .then(fragment("#customer-form-host", json!({}), true))
            .then(fragment(
                "#customer-list-results",
                json!({ "mode": "results", "keyword": self.keyword }),
                false,
            )))
    }
}
