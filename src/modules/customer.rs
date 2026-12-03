//! PHP `CustomerController`, `CustomerViewComposer`, `CustomerRequest`, `CustomerPolicy` and
//! `CustomerLinker`: the customer list, detail page and form.

use cg_component::runtime::linker::{self, Action, Args, FailureKind, LinkerComponent, LinkerContext, LinkerResponse};
use cg_component::runtime::render::RenderInput;
use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::rules::Rules;
use super::{PagerRender, claim_uploaded_file, fragment_user, like_pattern, page_number, page_path, pager};
use crate::lang;
use crate::models::{Customer, User};
use crate::notify::Notify;

/// The fragments' `data-render-name` (PHP: `CustomerController`).
pub const FRAGMENT: &str = "customer";

const PER_PAGE: u64 = 20;

pub fn register() {
    cg_component::runtime::render::register(FRAGMENT, render);
    linker::register::<CustomerLinker>();
}

/// The user's customers matching `keyword`, latest first.
fn query(user: i64, keyword: &str) -> laravel::db::Builder<Customer> {
    let mut query = Customer::query().filter(Customer::user_id.eq(user));
    if !keyword.is_empty() {
        // LIKE 的萬用字元要逃逸，否則使用者輸入 % 就是全表掃描
        let pattern = like_pattern(keyword);
        query = query.filter(col("name").like_case_sensitive(&pattern) | col("email").like_case_sensitive(&pattern));
    }
    query
}

/// What `partials/customer/results.html` reads (PHP `CustomerViewComposer`).
async fn list_data(locale: &str, user: &User, keyword: &str, page: u64, path: &str) -> laravel::Result<Value> {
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

async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<CustomerLinker, User>(user, Args::new()).await?.html(),
    ))
}

/// GET /customer/index
pub async fn index(user: Authenticated<User>, session: Session, request: Request) -> laravel::Result<View> {
    let locale = lang::locale(&session);
    let query = cg_component::query::parse_str(request.uri().query().unwrap_or_default());
    let text = |key: &str| {
        query
            .get(key)
            .and_then(|v| v.as_text())
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let keyword = text("keyword");
    let list = list_data(
        &locale,
        &user,
        &keyword,
        page_number(Some(&text("page"))),
        "/customer/index",
    )
    .await?;
    Ok(
        view("pages.customer.index", data! { list => list, customer => Value::Null })
            .with_html("linker_attrs", mount(&user).await?),
    )
}

/// GET /customer/view/{customer}
pub async fn show(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<View> {
    let customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    Ok(view(
        "pages.customer.view",
        data! { customer => customer.to_view(), menu_detail => customer.name.clone() },
    )
    .with_html("linker_attrs", mount(&user).await?))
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

// ---------------------------------------------------------------- no-JavaScript form posts

#[laravel::input]
#[validate(authenticated)]
pub struct CustomerForm {
    #[validate(required, max_length(128))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(254))]
    email: String,
    #[serde(default)]
    #[validate(max_length(32))]
    phone: Option<String>,
    #[serde(default)]
    #[validate(max_length(255))]
    address: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    city: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    state: Option<String>,
    #[serde(default)]
    #[validate(max_length(64))]
    country: Option<String>,
    #[serde(default)]
    #[validate(max_length(16))]
    zip_code: Option<String>,
    #[serde(default)]
    avatar: Option<laravel::http::UploadedFile>,
    #[serde(default)]
    avatar_file: Option<i64>,
    #[serde(default)]
    remove_avatar: bool,
}

async fn email_taken(email: &str, except: Option<i64>) -> laravel::Result<bool> {
    let mut query = Customer::query().filter(Customer::email.eq(email));
    if let Some(id) = except {
        query = query.filter(Customer::id.ne(id));
    }
    query.exists().await
}

/// 頭像的新增 / 置換 / 移除（PHP `syncAvatar`），表單與 Linker 共用。
async fn sync_avatar(
    current: Option<String>,
    remove: bool,
    file_id: Option<i64>,
    upload: Option<&laravel::http::UploadedFile>,
    owner: i64,
) -> laravel::Result<Option<String>> {
    let mut avatar = current;
    if remove {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        avatar = None;
    }
    if let Some(file_id) = file_id {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        return Ok(Some(claim_uploaded_file(file_id, "customers", owner, "image/").await?));
    }
    if let Some(upload) = upload {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        let name = format!("{}.{}", laravel::str::random(40), upload.extension().unwrap_or("bin"));
        tokio::fs::create_dir_all(crate::storage::public_path("customers"))
            .await
            .map_err(|error| laravel::Error::msg(error.to_string()))?;
        tokio::fs::copy(upload.path(), crate::storage::public_path(&format!("customers/{name}")))
            .await
            .map_err(|error| laravel::Error::msg(format!("Failed to write customer avatar: {error}")))?;
        avatar = Some(format!("customers/{name}"));
    }
    Ok(avatar)
}

/// POST /customer/create
pub async fn store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<CustomerForm>,
) -> laravel::Result<Redirect> {
    if email_taken(&form.email, None).await? {
        laravel::validation::invalid!(email => lang::trans(&lang::locale(&session), "validation.unique", &[("attribute", "email".to_owned())]));
    }
    let avatar = sync_avatar(
        None,
        form.remove_avatar,
        form.avatar_file,
        form.avatar.as_ref(),
        user.id,
    )
    .await?;
    let customer = create!(Customer {
        name: form.name,
        email: form.email,
        phone: form.phone,
        address: form.address,
        city: form.city,
        state: form.state,
        country: form.country,
        zip_code: form.zip_code,
        avatar,
        user_id: user.id,
    })
    .await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(
        &locale,
        "customer.created",
        &[("name", customer.name.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::to("/customer/index"))
}

/// POST /customer/update/{customer}
pub async fn update(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<CustomerForm>,
) -> laravel::Result<Redirect> {
    let mut customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    if email_taken(&form.email, Some(id)).await? {
        laravel::validation::invalid!(email => lang::trans(&lang::locale(&session), "validation.unique", &[("attribute", "email".to_owned())]));
    }
    let avatar = sync_avatar(
        customer.avatar.clone(),
        form.remove_avatar,
        form.avatar_file,
        form.avatar.as_ref(),
        user.id,
    )
    .await?;
    laravel::model::update!(customer {
        name: form.name,
        email: form.email,
        phone: form.phone,
        address: form.address,
        city: form.city,
        state: form.state,
        country: form.country,
        zip_code: form.zip_code,
        avatar,
    })
    .await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(
        &locale,
        "customer.updated",
        &[("name", customer.name.clone())],
    ))
    .success()
    .flash(&session);
    Ok(Redirect::to("/customer/index"))
}

/// POST /customer/delete/{customer}
pub async fn destroy(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    let customer = Customer::find(id).await?.or_abort(404)?;
    laravel::abort_unless(customer.user_id == user.id, 403)?;
    let name = customer.name.clone();
    if let Some(path) = &customer.avatar {
        crate::storage::delete_public(path).await;
    }
    customer.delete().await?;
    let locale = lang::locale(&session);
    Notify::toast(lang::trans(&locale, "customer.deleted", &[("name", name)]))
        .success()
        .flash(&session);
    Ok(Redirect::to("/customer/index"))
}

// ---------------------------------------------------------------- Linker

fn fragment(target: &str, params: Value, fresh: bool) -> Action {
    let mut args = json!({ "target": target, "name": FRAGMENT, "params": params });
    if fresh {
        args["fresh"] = Value::Bool(true);
    }
    Action::new("render.fragment", args).expect("render.fragment arguments")
}

fn action(name: &str, args: Value) -> Action {
    Action::new(name, args).expect("built-in action arguments")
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
