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
        route.get("/register", crate::modules::account::show_register);
        route.post("/register", crate::modules::account::store_register);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/test/index", linker_test::index);

        // 個人資料與 Email 驗證（PHP ProfileController / AuthController）
        route.get("/profile", crate::modules::account::show_profile);
        route.post("/profile", crate::modules::account::update_profile);
        route.get("/email/verify", crate::modules::account::verify_notice);
        route.get("/email/verify/{id}/{hash}", crate::modules::account::verify);
        route.post("/verification/send", crate::modules::account::resend);
        route.get("/demo-email-invite", crate::modules::account::demo_email);

        // 客戶（PHP CustomerController）。update / delete 會改變狀態，必須是 POST
        route.get("/customer/index", crate::modules::customer::index);
        route.get("/customer/view/{customer}", crate::modules::customer::show);
        route.post("/customer/create", crate::modules::customer::store);
        route.post("/customer/update/{customer}", crate::modules::customer::update);
        route.post("/customer/delete/{customer}", crate::modules::customer::destroy);

        // Notebook 小筆記（PHP NoteController）：讀取走 GET，改變狀態的一律 POST
        route.get("/note/index", crate::modules::note::index);
        route.get("/note/view/{note}", crate::modules::note::show);
        route.post("/note/create", crate::modules::note::store);
        route.post("/note/update/{note}", crate::modules::note::update);
        route.post("/note/archive/{note}", crate::modules::note::archive);
        route.post("/note/delete/{note}", crate::modules::note::destroy);
        route.get("/warehouse/index", async || Redirect::to("/warehouse"));
        route.get("/warehouse", crate::modules::warehouse::index);
        route.get("/warehouse/inventory", crate::modules::warehouse::inventory);
        route.post("/warehouse/inventory/receive", crate::modules::warehouse::receive);
        route.post("/warehouse/inventory/{stock}/adjust", crate::modules::warehouse::adjust);
        route.get("/warehouse/movements", crate::modules::warehouse::movements);
        route.get("/warehouse/catalog", crate::modules::warehouse::catalog);
        route.post(
            "/warehouse/catalog/warehouses",
            crate::modules::warehouse::store_warehouse,
        );
        route.post("/warehouse/catalog/products", crate::modules::warehouse::store_product);
        route.post(
            "/warehouse/catalog/products/{product}/bom",
            crate::modules::warehouse::update_bom,
        );
        route.get(
            "/warehouse/material-requests",
            crate::modules::warehouse::requests_index,
        );
        route.get(
            "/warehouse/material-requests/create",
            crate::modules::warehouse::requests_create,
        );
        route.post(
            "/warehouse/material-requests",
            crate::modules::warehouse::requests_store,
        );
        route.get(
            "/warehouse/material-requests/{materialRequest}",
            crate::modules::warehouse::requests_show,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/submit",
            crate::modules::warehouse::requests_submit,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/approve",
            crate::modules::warehouse::requests_approve,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/issue",
            crate::modules::warehouse::requests_issue,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/reject",
            crate::modules::warehouse::requests_reject,
        );
        route.post(
            "/warehouse/material-requests/{materialRequest}/cancel",
            crate::modules::warehouse::requests_cancel,
        );
        route.get("/warehouse/production-orders", crate::modules::warehouse::orders_index);
        route.get(
            "/warehouse/production-orders/create",
            crate::modules::warehouse::orders_create,
        );
        route.post("/warehouse/production-orders", crate::modules::warehouse::orders_store);
        route.get(
            "/warehouse/production-orders/{productionOrder}",
            crate::modules::warehouse::orders_show,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/release",
            crate::modules::warehouse::orders_release,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/start",
            crate::modules::warehouse::orders_start,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/complete",
            crate::modules::warehouse::orders_complete,
        );
        route.post(
            "/warehouse/production-orders/{productionOrder}/cancel",
            crate::modules::warehouse::orders_cancel,
        );
        route.get("/budget/index", crate::modules::budget::index);
        route.get("/ticket/index", crate::modules::ticket::index);
        route.get("/ticket/view/{ticket}", crate::modules::ticket::show);
        route.get("/issue/index", crate::modules::issue::index);
        route.get("/issue/view/{issue}", crate::modules::issue::show);
        route.get("/admin/issue", crate::modules::issue_admin::index);
        route.get("/file/index", crate::modules::file::index);
        route.get("/file/view/{file}", crate::modules::file::show);
        route.post("/file/update/{file}", crate::modules::file::update);
        route.post("/file/delete/{file}", crate::modules::file::destroy);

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
