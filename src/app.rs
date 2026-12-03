use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware, share_layout};
use crate::models::User;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    crate::cg::register();
    crate::linker::register();
    crate::modules::register();
    // 表格日期的顯示與篩選用 PHP config('app.timezone') 同一個時區。
    cg_component::php::set_timezone(&crate::support::timezone());

    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_views(|views, _| {
            cg_component::register(views);
            crate::lang::register(views);
            crate::lang::register_filters(views);
            crate::menu::register(views);
            crate::filedrop::register(views);
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware)
                    .append(cg_component::runtime::share_head)
                    .append(share_layout);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
