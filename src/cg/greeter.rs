//! A stateless Linker component: nothing is stored; every call carries what it needs.

use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Serialize, Deserialize)]
pub struct Greeter;

impl LinkerComponent for Greeter {
    const ALIAS: &'static str = "greeter";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["greet"];

    async fn call(&mut self, _: &LinkerContext, _: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if name.is_empty() {
            return Ok(LinkerResponse::validation([("name", "請輸入名字。")]));
        }
        let greeting = format!("你好，{name}！");

        Ok(LinkerResponse::ok()
            .data("greeting", &greeting)
            .then(Action::toast("success", &greeting))
            .then(Action::render_fragment(
                "#greeter-clock",
                "clock",
                json!({ "label": "打招呼時間" }),
            )))
    }
}
