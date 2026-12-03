//! The server side of the PHP cg-component JavaScript runtime: render fragments
//! (`renderBlade` / `renderAuto` / `renderObject`) and Linker.
//!
//! Wiring, in the application:
//!
//! ```ignore
//! // src/routes/web.rs
//! cg_component::runtime::routes::<User>(route);
//!
//! // src/app.rs, in the web middleware group (after the session starts)
//! web.append(cg_component::runtime::share_head);
//! ```
//!
//! and in the layout: `<html{{ cg_html_attrs() }}>` and `{{ cg_head() }}` inside `<head>`.

pub mod endpoints;
pub mod linker;
pub mod render;

use laravel::auth::Authenticatable;
use laravel::http::middleware::Throttle;
use laravel::http::{Method, Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::Attributes;

/// Registers the render and Linker endpoints under the `APP_KEY`-derived prefix. `U` is the
/// application's user model: Linker calls need a logged-in user.
pub fn routes<U: Authenticatable>(route: &mut Router) {
    route.post("/{prefix}/render", render::render::<U>);
    route
        .post("/{prefix}/render/token", render::token)
        .middleware(Throttle::per_minute(60));
    route
        .post("/{prefix}/linker", linker::stateful::<U>)
        .middleware(Throttle::per_minute(120));
    route
        .post("/{prefix}/linker/stateless/{alias}/call", linker::stateless::<U>)
        .middleware(Throttle::per_minute(120));
}

/// View variable holding the head tags (CSRF, render token, endpoints).
pub const HEAD_VARIABLE: &str = "cg_head_tags";
/// View variable holding ` data-cg-endpoints="…"` for `<html>`.
pub const HTML_ATTRIBUTE_VARIABLE: &str = "cg_html_attribute";

/// Web middleware: issues a render token for page requests and shares the head tags with views
/// (PHP `SiteEndpoints::headTags()` in the layout).
#[middleware]
pub async fn share_head(request: Request, next: Next) -> Response {
    if request.method() == Method::GET
        && !request.ajax()
        && let Ok(session) = request.session()
    {
        let token = render::issue(session);
        laravel::view::share(HEAD_VARIABLE, endpoints::head_tags(&session.token(), &token));
        laravel::view::share(HTML_ATTRIBUTE_VARIABLE, endpoints::html_attribute());
    }
    next.run(request).await
}

// ---------------------------------------------------------------- attributes (PHP RenderAttributes)

/// What a `data-render-blade-object` container lets fragments inside it do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allow {
    Render,
    StateRead,
    StateWrite,
}

impl std::str::FromStr for Allow {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "render" => Ok(Self::Render),
            "state:read" => Ok(Self::StateRead),
            "state:write" => Ok(Self::StateWrite),
            _ => Err(format!("renderObject 不認得的權限：{value}")),
        }
    }
}

impl Allow {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Render => "render",
            Self::StateRead => "state:read",
            Self::StateWrite => "state:write",
        }
    }
}

/// `data-render-blade-object` + `data-render-allow` (PHP `RenderAttributes::object`).
#[must_use]
pub fn render_object(name: &str, allow: &[Allow]) -> Attributes {
    let mut attributes = Attributes::default();
    attributes.set("data-render-blade-object", name);
    if !allow.is_empty() {
        let allow: Vec<&str> = allow.iter().map(|a| a.as_str()).collect();
        attributes.set("data-render-allow", allow.join(" "));
    }
    attributes
}

/// A trigger that renders `name` into `target` on click (PHP `RenderAttributes::render`).
#[must_use]
pub fn render_trigger(
    name: &str,
    method: render::RenderMethod,
    target: Option<&str>,
    params: &[(&str, &str)],
) -> Attributes {
    let mut attributes = Attributes::default();
    attributes.set("data-cg-event", "renderBlade");
    attributes.set("data-render-name", name);
    attributes.set("data-render-method", method.as_str());
    if let Some(target) = target.filter(|t| !t.is_empty()) {
        attributes.set("data-render-target", target);
    }
    set_params(&mut attributes, params);
    attributes
}

/// A container that renders `name` into itself after the page loads (PHP `RenderAttributes::auto`).
#[must_use]
pub fn render_auto(name: &str, method: render::RenderMethod, params: &[(&str, &str)]) -> Attributes {
    let mut attributes = Attributes::default();
    attributes.set("data-render-auto", true);
    attributes.set("data-render-name", name);
    attributes.set("data-render-method", method.as_str());
    set_params(&mut attributes, params);
    attributes
}

fn set_params(attributes: &mut Attributes, params: &[(&str, &str)]) {
    for (name, value) in params {
        if !value.is_empty() {
            // PHP `RenderAttributes::kebab`: `Str::kebab` keeps `_`, the attribute name doesn't.
            attributes.set(&format!("data-param-{}", kebab(name).replace('_', "-")), *value);
        }
    }
}

/// Laravel `Str::kebab`: `pageSize` → `page-size`.
#[must_use]
pub fn kebab(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (index, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribute_helpers_match_php_render_attributes() {
        assert_eq!(
            render_auto(
                "clock",
                render::RenderMethod::Components,
                &[("pageSize", "10"), ("empty", "")]
            )
            .render(&[]),
            r#" data-render-auto="" data-render-name="clock" data-render-method="components" data-param-page-size="10""#
        );
        assert_eq!(
            render_object("demo", &[Allow::Render, Allow::StateRead]).render(&[]),
            r#" data-render-blade-object="demo" data-render-allow="render state:read""#
        );
        assert_eq!(
            render_trigger("clock", render::RenderMethod::Toast, Some("#out"), &[]).render(&[]),
            r##" data-cg-event="renderBlade" data-render-name="clock" data-render-method="toast" data-render-target="#out""##
        );
    }
}
