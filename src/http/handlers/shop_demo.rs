//! PHP `ShopDemoController` and `ShopDemoFragmentController`: the shop demo's pages, cart
//! actions, checkout and the renderBlade recommendation fragment. Development only, as in PHP.

use cg_component::Component;
use cg_component::runtime::linker::{self, Args};
use cg_component::runtime::render::{RenderInput, RenderMethod};
use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::{Html, View};
use serde_json::json;

use crate::demo::shop::{self, Cart, NOTICE_KEY, ORDER_KEY, Order};
use crate::linker::ShopDemoLinker;
use crate::models::User;

fn guard() -> laravel::Result<()> {
    laravel::abort_unless(laravel::config().app.debug, 404)
}

fn page(cluster: &cg_component::Cluster) -> View {
    view("pages.shop-demo", data! { hide_menu => true }).with_html("cluster", cluster.render())
}

#[laravel::query]
pub struct IndexQuery {
    category: Option<String>,
}

/// GET /shop-demo
pub async fn index(session: Session, Query(query): Query<IndexQuery>) -> laravel::Result<View> {
    guard()?;
    let category = query.category.unwrap_or_else(|| "all".to_owned());
    laravel::abort_unless(shop::has_category(&category), 404)?;
    Ok(page(&shop::home(&category, Cart::new(&session).count())))
}

/// GET /shop-demo/products/{slug}
pub async fn product(auth: Auth<User>, session: Session, Params(slug): Params<String>) -> laravel::Result<View> {
    guard()?;
    let product = shop::find(&slug).or_abort(404)?;
    // Linker instance 依登入使用者隔離：未登入只顯示說明
    let mount = match auth.user().await? {
        Some(user) => {
            let mut params = Args::new();
            params.insert("slug".into(), json!(product.slug));
            params.insert("name".into(), json!(product.name));
            params.insert("stock".into(), json!(product.stock));
            Some(linker::mount::<ShopDemoLinker, User>(&user, params).await?)
        }
        None => None,
    };
    let count = Cart::new(&session).count();
    Ok(page(&shop::product(product, count, &session.token(), mount.as_ref())))
}

/// GET /shop-demo/cart
pub async fn cart(session: Session) -> laravel::Result<View> {
    guard()?;
    let notice = session.get::<String>(NOTICE_KEY);
    Ok(page(&shop::cart(&Cart::new(&session), notice, &session.token())))
}

#[laravel::input]
#[validate(anyone)]
pub struct AddForm {
    #[validate(min_value(1), max_value(10))]
    quantity: i64,
}

/// POST /shop-demo/cart/{slug}/add
pub async fn add(
    session: Session,
    Params(slug): Params<String>,
    Valid(form): Valid<AddForm>,
) -> laravel::Result<Redirect> {
    guard()?;
    shop::find(&slug).or_abort(404)?;
    Cart::new(&session).add(&slug, form.quantity);
    session.flash(NOTICE_KEY, "商品已加入購物車。");
    Ok(Redirect::to("/shop-demo/cart"))
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateForm {
    #[validate(required, one_of("update", "remove"))]
    action: String,
    #[serde(default)]
    #[validate(min_value(1), max_value(10))]
    quantity: Option<i64>,
}

/// POST /shop-demo/cart/{slug}
pub async fn update(
    session: Session,
    Params(slug): Params<String>,
    Valid(form): Valid<UpdateForm>,
) -> laravel::Result<Redirect> {
    guard()?;
    shop::find(&slug).or_abort(404)?;
    let cart = Cart::new(&session);
    if form.action == "remove" {
        cart.remove(&slug);
        session.flash(NOTICE_KEY, "商品已移除。");
    } else {
        cart.update(&slug, form.quantity.unwrap_or(1));
        session.flash(NOTICE_KEY, "購物車數量已更新。");
    }
    Ok(Redirect::to("/shop-demo/cart"))
}

/// GET /shop-demo/checkout
pub async fn checkout(session: Session) -> laravel::Result<Response> {
    guard()?;
    let cart = Cart::new(&session);
    if cart.is_empty() {
        session.flash(NOTICE_KEY, "購物車目前是空的。");
        return Ok(Redirect::to("/shop-demo/cart").into_response());
    }
    Ok(page(&shop::checkout(&cart, &session.token())).into_response())
}

#[laravel::input]
#[validate(anyone)]
pub struct CheckoutForm {
    #[validate(required, max_length(80))]
    name: String,
    #[validate(required, email, max_length(120))]
    email: String,
    #[validate(required, max_length(30))]
    phone: String,
    #[validate(required, max_length(200))]
    address: String,
    #[validate(required, one_of("home", "store"))]
    delivery: String,
    #[validate(required, one_of("demo-card", "cash"))]
    payment: String,
    #[serde(default)]
    #[validate(accepted)]
    terms: Option<String>,
}

/// POST /shop-demo/checkout
pub async fn place_order(session: Session, Valid(form): Valid<CheckoutForm>) -> laravel::Result<Redirect> {
    guard()?;
    let cart = Cart::new(&session);
    if cart.is_empty() {
        return Ok(Redirect::to("/shop-demo/cart"));
    }
    let order = Order {
        number: format!("DEMO-{}", laravel::str::random(8).to_uppercase()),
        name: form.name,
        email: form.email,
        delivery: form.delivery,
        payment: form.payment,
        items: cart.items(),
        subtotal: cart.subtotal(),
        shipping: cart.shipping(),
        total: cart.total(),
    };
    session.put(ORDER_KEY, &order);
    cart.clear();
    Ok(Redirect::to("/shop-demo/complete"))
}

/// GET /shop-demo/complete
pub async fn complete(session: Session) -> laravel::Result<Response> {
    guard()?;
    match session.get::<Order>(ORDER_KEY) {
        Some(order) => Ok(page(&shop::complete(&order)).into_response()),
        None => Ok(Redirect::to("/shop-demo").into_response()),
    }
}

/// The renderBlade recommendations (PHP `ShopDemoFragmentController::renderCallSafely`): known
/// products and allowlisted intents only.
pub async fn recommendations(input: RenderInput) -> laravel::Result<Html> {
    laravel::abort_unless(
        laravel::config().app.debug && input.method == RenderMethod::Components,
        404,
    )?;
    let current = input.param("current").unwrap_or_default();
    let intent = input.param("intent").unwrap_or("focus");
    shop::find(current).or_abort(404)?;
    laravel::abort_unless(["focus", "unwind", "discover"].contains(&intent), 404)?;
    let mut html = String::new();
    for component in shop::recommendation_components(current, intent) {
        component.write_html(&mut html);
    }
    Ok(Html::raw(html))
}
