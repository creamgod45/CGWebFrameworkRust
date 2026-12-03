use laravel::foundation::ApplicationBuilder;
use laravel::http::layer;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware, share_layout};
use crate::models::User;
use crate::routes;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{DefaultPredicate, NotForContentType, Predicate};

pub fn configure() -> ApplicationBuilder {
    crate::cg::register();
    crate::linker::register();
    crate::modules::register();
    // 表格日期的顯示與篩選用 PHP config('app.timezone') 同一個時區。
    cg_component::php::set_timezone(&crate::config::startup_timezone());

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
            middleware.append(layer(compression()));
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware)
                    .append(cg_component::runtime::share_head)
                    .append(share_layout);
            });
        })
}

/// 依 `Accept-Encoding` 以 br 或 gzip 壓縮回應。預設已跳過小於 32 bytes、圖片、gRPC 與
/// `text/event-stream`；DOM transport 串流的封包本身已壓縮，再壓只會讓封包延後送出，也一併跳過。
fn compression() -> CompressionLayer<impl Predicate> {
    CompressionLayer::new()
        .no_deflate()
        .no_zstd()
        .compress_when(compression_predicate())
}

fn compression_predicate() -> impl Predicate {
    DefaultPredicate::new().and(NotForContentType::const_new("application/vnd.cg-dom-stream"))
}

pub fn create() -> Application {
    configure().create()
}

#[cfg(test)]
mod tests {
    use tower_http::compression::predicate::Predicate;

    fn response(content_type: &str) -> http::Response<String> {
        http::Response::builder()
            .header("content-type", content_type)
            .body("x".repeat(4_096))
            .unwrap()
    }

    #[test]
    fn compresses_html_but_not_the_dom_stream() {
        let predicate = super::compression_predicate();
        assert!(predicate.should_compress(&response("text/html; charset=utf-8")));
        assert!(!predicate.should_compress(&response("application/vnd.cg-dom-stream")));
    }
}
