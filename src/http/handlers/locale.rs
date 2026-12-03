//! PHP `LocaleController`: writes the chosen locale to the session and goes back.

use laravel::prelude::*;
use laravel::session::Session;

pub async fn switch(Params(locale): Params<String>, session: Session, request: Request) -> laravel::Result<Redirect> {
    // 白名單只認 lang/ 底下真實存在的語系
    laravel::abort_unless(crate::lang::locales().contains(&locale.as_str()), 404)?;
    session.put(crate::lang::SESSION_KEY, locale);

    let back = request
        .headers()
        .get("referer")
        .and_then(|value| value.to_str().ok())
        .filter(|url| cg_component::safe_url::http(url))
        .unwrap_or("/")
        .to_owned();
    Ok(Redirect::to(back))
}
