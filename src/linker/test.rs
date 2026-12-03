//! PHP `App\Http\LinkerComponents\TestLinker`：test 頁的業務方法。
//!
//! 這一支不回 HTML、不碰 DOM —— 要換一塊畫面就回 render.fragment。

use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use cg_component::runtime::render::RenderInput;
use laravel::prelude::*;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// spec1 表單片段的 `data-render-name`（PHP `TestSpec1Controller`）
pub const SPEC1: &str = "test-spec1";

#[derive(Default, Serialize, Deserialize)]
pub struct TestLinker {
    keyword: String,
}

impl LinkerComponent for TestLinker {
    const ALIAS: &'static str = "test";
    const METHODS: &'static [&'static str] = &["example", "pow", "loadTestSpec1"];

    async fn call(&mut self, _: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        match method {
            "example" => {
                let keyword = match keyword(&args) {
                    Ok(keyword) => keyword,
                    Err(message) => return Ok(LinkerResponse::validation([("keyword", message)])),
                };
                self.keyword = keyword;
                // data 會寫進呼叫端所在 renderObject 的命名空間，由 data-state-* 自己上畫。
                // PHP 版串的是自訂動作 ui.test（只有 console.log），這裡改用內建的 toast
                Ok(LinkerResponse::ok()
                    .data("keyword", &self.keyword)
                    .then(Action::toast("success", &format!("收到 {}", self.keyword))))
            }
            "pow" => {
                let number = args.get("number").cloned().unwrap_or(Value::Null);
                let output = crate::support::currency(php_float(&number));
                Ok(LinkerResponse::ok().data("number", number).data("output", output))
            }
            _ => {
                if let Err(message) = keyword(&args) {
                    return Ok(LinkerResponse::validation([("keyword", message)]));
                }
                let mut response = LinkerResponse::ok();
                for (key, value) in &args {
                    response = response.data(key, value);
                }
                Ok(response.then(Action::render_fragment("#load-form", SPEC1, json!({}))))
            }
        }
    }
}

/// `#[Validate(['keyword' => 'nullable|string|max:64'])]`
fn keyword(args: &Args) -> Result<String, &'static str> {
    match args.get("keyword") {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(keyword)) if keyword.chars().count() <= 64 => Ok(keyword.clone()),
        Some(Value::String(_)) => Err("keyword 不可超過 64 個字元。"),
        Some(_) => Err("keyword 必須是字串。"),
    }
}

/// PHP `(float) $value`：字串取開頭的數字部分，其餘為 0
fn php_float(value: &Value) -> f64 {
    match value {
        Value::Number(number) => number.as_f64().unwrap_or(0.0),
        Value::Bool(true) => 1.0,
        Value::String(text) => {
            let text = text.trim_start();
            (1..=text.len())
                .rev()
                .filter(|end| text.is_char_boundary(*end))
                .find_map(|end| text[..end].parse::<f64>().ok().filter(|n| n.is_finite()))
                .unwrap_or(0.0)
        }
        _ => 0.0,
    }
}

/// spec1 範例表單（PHP `TestSpec1Controller::renderCallSafely`）
pub async fn spec1(_: RenderInput) -> laravel::Result<Html> {
    view("partials.test.spec1.form", data! {}).render()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casts_like_php() {
        assert_eq!(php_float(&json!("12abc")), 12.0);
        assert_eq!(php_float(&json!("")), 0.0);
    }
}
