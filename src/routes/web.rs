use laravel::prelude::*;

use crate::http::handlers::{component_showcase, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    route.get("/components", component_showcase::show);

    route.fallback(async || laravel::abort(404));
}
