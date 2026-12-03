use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{
    auth, calculator_demo, chart_demo, component_demo, component_showcase, dom_transport, linker_test, locale,
    render_demo, runtime_demo, shop_demo, table_demo, welcome,
};
use crate::models::User;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/components", component_showcase::show);
    route.get("/runtime", runtime_demo::show);
    route.post("/runtime/login", runtime_demo::login);

    // Demo pages ported from the PHP app (routes/web.php).
    route.get("/render-demo", render_demo::index);
    route.get("/calculator-demo", calculator_demo::index);
    route.get("/table-demo", table_demo::index);
    route.get("/chart-demo", chart_demo::index);
    route.get("/component-catalog", component_demo::catalog);
    route.get("/component-product-demo", component_demo::product);
    route.get("/shop-demo", shop_demo::index);
    route.get("/shop-demo/products/{slug}", shop_demo::product);
    route.get("/shop-demo/cart", shop_demo::cart);
    route.post("/shop-demo/cart/{slug}/add", shop_demo::add);
    route.post("/shop-demo/cart/{slug}", shop_demo::update);
    route.get("/shop-demo/checkout", shop_demo::checkout);
    route.post("/shop-demo/checkout", shop_demo::place_order);
    route.get("/shop-demo/complete", shop_demo::complete);
    route.get("/locale/{locale}", locale::switch);

    // PHP routes/auth.php: the PHP app's users log in with the same accounts.
    route.get("/logout", auth::logout);
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show);
        route.post("/login", auth::login);
        route.get("/register", crate::http::handlers::accounts::show_register);
        route.post("/register", crate::http::handlers::accounts::store_register);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/test/index", linker_test::index);

        // 個人資料與 Email 驗證（PHP ProfileController / AuthController）
        route.get("/profile", crate::http::handlers::accounts::show_profile);
        route.post("/profile", crate::http::handlers::accounts::update_profile);
        route.get("/email/verify", crate::http::handlers::accounts::verify_notice);
        route.get("/email/verify/{id}/{hash}", crate::http::handlers::accounts::verify);
        route.post("/verification/send", crate::http::handlers::accounts::resend);
        route.get("/demo-email-invite", crate::http::handlers::accounts::demo_email);

        // 客戶（PHP CustomerController）。update / delete 會改變狀態，必須是 POST
        route.get("/customer/index", crate::http::handlers::customers::index);
        route.get("/customer/view/{customer}", crate::http::handlers::customers::show);
        route.post("/customer/create", crate::http::handlers::customers::store);
        route.post("/customer/update/{customer}", crate::http::handlers::customers::update);
        route.post("/customer/delete/{customer}", crate::http::handlers::customers::destroy);

        // Notebook 小筆記（PHP NoteController）：讀取走 GET，改變狀態的一律 POST
        route.get("/note/index", crate::http::handlers::notes::index);
        route.get("/note/view/{note}", crate::http::handlers::notes::show);
        route.post("/note/create", crate::http::handlers::notes::store);
        route.post("/note/update/{note}", crate::http::handlers::notes::update);
        route.post("/note/archive/{note}", crate::http::handlers::notes::archive);
        route.post("/note/delete/{note}", crate::http::handlers::notes::destroy);
        route.get("/warehouse/index", async || Redirect::to("/warehouse"));
        route.get("/warehouse", crate::http::handlers::warehouse::inventory::index);
        route.get(
            "/warehouse/inventory",
            crate::http::handlers::warehouse::inventory::inventory,
        );
        route.post(
            "/warehouse/inventory/receive",
            crate::http::handlers::warehouse::inventory::receive,
        );
        route.post(
            "/warehouse/inventory/{stock}/adjust",
            crate::http::handlers::warehouse::inventory::adjust,
        );
        route.get(
            "/warehouse/movements",
            crate::http::handlers::warehouse::inventory::movements,
        );
        route.get("/warehouse/catalog", crate::http::handlers::warehouse::catalog::catalog);
        route.post(
            "/warehouse/catalog/warehouses",
            crate::http::handlers::warehouse::catalog::store_warehouse,
        );
        route.post(
            "/warehouse/catalog/products",
            crate::http::handlers::warehouse::catalog::store_product,
        );
        route.post(
            "/warehouse/catalog/products/{product}/bom",
            crate::http::handlers::warehouse::catalog::update_bom,
        );
        route.get(
            "/warehouse/material-requests",
            crate::http::handlers::warehouse::material_requests::requests_index,
        );
        route.get(
            "/warehouse/material-requests/create",
            crate::http::handlers::warehouse::material_requests::requests_create,
        );
        route.post(
            "/warehouse/material-requests",
            crate::http::handlers::warehouse::material_requests::requests_store,
        );
        route.get(
            "/warehouse/material-requests/{materialRequest}",
            crate::http::handlers::warehouse::material_requests::requests_show,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/submit",
            crate::http::handlers::warehouse::material_requests::requests_submit,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/approve",
            crate::http::handlers::warehouse::material_requests::requests_approve,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/issue",
            crate::http::handlers::warehouse::material_requests::requests_issue,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/reject",
            crate::http::handlers::warehouse::material_requests::requests_reject,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/cancel",
            crate::http::handlers::warehouse::material_requests::requests_cancel,
        );
        route.get(
            "/warehouse/production-orders",
            crate::http::handlers::warehouse::production_orders::orders_index,
        );
        route.get(
            "/warehouse/production-orders/create",
            crate::http::handlers::warehouse::production_orders::orders_create,
        );
        route.post(
            "/warehouse/production-orders",
            crate::http::handlers::warehouse::production_orders::orders_store,
        );
        route.get(
            "/warehouse/production-orders/{productionOrder}",
            crate::http::handlers::warehouse::production_orders::orders_show,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/release",
            crate::http::handlers::warehouse::production_orders::orders_release,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/start",
            crate::http::handlers::warehouse::production_orders::orders_start,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/complete",
            crate::http::handlers::warehouse::production_orders::orders_complete,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/cancel",
            crate::http::handlers::warehouse::production_orders::orders_cancel,
        );
        route.get("/budget/index", crate::http::handlers::budgets::index);
        route.get("/ticket/index", crate::http::handlers::tickets::index);
        route.get("/ticket/view/{ticket}", crate::http::handlers::tickets::show);
        route.get("/issue/index", crate::http::handlers::issues::index);
        route.get("/issue/view/{issue}", crate::http::handlers::issues::show);
        route.get("/admin/issue", crate::http::handlers::issue_admin::index);
        route.get("/file/index", crate::http::handlers::files::index);
        route.get("/file/view/{file}", crate::http::handlers::files::show);
        route.post("/file/update/{file}", crate::http::handlers::files::update);
        route.post("/file/delete/{file}", crate::http::handlers::files::destroy);

        // FileDrop：分塊上傳。每個端點都要帶 uploadId + token（FileDropToken 發的）
        route.post("/file-drop/init", crate::filedrop::endpoints::init);
        route.post("/file-drop/chunk", crate::filedrop::endpoints::chunk);
        route.post("/file-drop/complete", crate::filedrop::endpoints::complete);
        route.post("/file-drop/abort", crate::filedrop::endpoints::abort);
        route.post("/file-drop/remove", crate::filedrop::endpoints::remove);
        route.get("/file-drop/status", crate::filedrop::endpoints::status);
        route.get("/test/stateless-transfer", linker_test::stateless_transfer);
        route.get("/test/dom-transport-benchmark", dom_transport::benchmark);
        route.get("/test/dom-transport-pos", dom_transport::pos);
        route.get("/test/dom-transport-pos/stream", dom_transport::stream);
    });

    // cg-component render and Linker endpoints, under the APP_KEY-derived prefix.
    cg_component::runtime::routes::<User>(route);

    // 不設 fallback：路由會蓋過 disk 的 mount，/storage 的檔案就拿不到了；沒有路由的路徑框架本來就回 404。
}
