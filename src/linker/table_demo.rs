//! PHP `TableDemoStatelessLinker`, `TableDemoStatefulLinker` and `TableDemoController`'s render
//! fragment: the `/table-demo` tables whose sort, filters and pages go through Linker.

use cg_component::Component;
use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use cg_component::runtime::render::RenderInput;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::demo::table_demo;

/// The fragment's `data-render-name` (PHP: `TableDemoController`).
pub const FRAGMENT: &str = "table-demo";

/// 表格狀態 query string 的長度上限；render 的 params 每個值最多 2048 字。
pub const MAX_QUERY_LENGTH: usize = 2000;

/// Mode → the id of the container the table sits in.
const TARGETS: [(&str, &str); 2] = [
    ("stateless", "table-demo-stateless"),
    ("stateful", "table-demo-stateful"),
];

/// The `render.fragment` action that redraws a mode's table.
fn fragment(mode: &str, query: &str, fresh: bool) -> Action {
    let target = TARGETS.iter().find(|(m, _)| *m == mode).map_or("", |(_, t)| t);
    let mut params = json!({ "mode": mode });
    if !query.is_empty() {
        params["query"] = Value::from(query);
    }
    let mut args = json!({ "target": format!("#{target}"), "name": FRAGMENT, "params": params });
    if fresh {
        args["fresh"] = Value::Bool(true);
    }
    Action::new("render.fragment", args).expect("render.fragment arguments match the table")
}

/// `#[Validate(['query' => 'nullable|string|max:2000'])]`
fn query_arg(args: &Args) -> Result<String, Box<LinkerResponse>> {
    let message = match args.get("query") {
        None | Some(Value::Null) => return Ok(String::new()),
        Some(Value::String(query)) if query.chars().count() <= MAX_QUERY_LENGTH => return Ok(query.clone()),
        Some(Value::String(_)) => "The query field must not be greater than 2000 characters.",
        Some(_) => "The query field must be a string.",
    };
    Err(Box::new(LinkerResponse::validation([("query", message)])))
}

fn shown(query: &str) -> String {
    if query.is_empty() {
        "（預設狀態）".to_owned()
    } else {
        cg_component::query::urldecode(query)
    }
}

/// The server keeps nothing: every call carries the whole target state.
#[derive(Default, Serialize, Deserialize)]
pub struct TableDemoStatelessLinker;

impl LinkerComponent for TableDemoStatelessLinker {
    const ALIAS: &'static str = "tableDemoStateless";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["navigate"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &[table_demo::PATH];

    async fn call(&mut self, _: &LinkerContext, _: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let query = match query_arg(&args) {
            Ok(query) => query,
            Err(response) => return Ok(*response),
        };
        Ok(LinkerResponse::ok()
            .data("statelessQuery", shown(&query))
            .then(fragment("stateless", &query, false)))
    }
}

/// 最多記住幾步，避免 instance 無限長大。
const HISTORY_LIMIT: usize = 20;

/// The table state lives in the server's Linker instance: `refresh` needs no arguments and
/// `back` returns to the previous state without the browser keeping history.
#[derive(Default, Serialize, Deserialize)]
pub struct TableDemoStatefulLinker {
    query: String,
    history: Vec<String>,
}

impl TableDemoStatefulLinker {
    fn redraw(&self) -> LinkerResponse {
        let steps = self.history.len();
        LinkerResponse::ok()
            .data("statefulQuery", shown(&self.query))
            .data("statefulSteps", steps)
            .data("statefulCanGoBack", steps > 0)
            .then(fragment("stateful", &self.query, true))
    }

    fn navigate(&mut self, query: String) -> LinkerResponse {
        if query != self.query {
            self.history.push(std::mem::take(&mut self.query));
            let excess = self.history.len().saturating_sub(HISTORY_LIMIT);
            self.history.drain(..excess);
            self.query = query;
        }
        self.redraw()
    }
}

impl LinkerComponent for TableDemoStatefulLinker {
    const ALIAS: &'static str = "tableDemoStateful";
    const METHODS: &'static [&'static str] = &["navigate", "back", "reset", "refresh"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &[table_demo::PATH];

    async fn call(&mut self, _: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        Ok(match method {
            "navigate" => match query_arg(&args) {
                Ok(query) => self.navigate(query),
                Err(response) => *response,
            },
            "back" => match self.history.pop() {
                Some(previous) => {
                    self.query = previous;
                    self.redraw()
                }
                None => self.redraw().then(Action::toast("warning", "已經是第一步了。")),
            },
            "reset" => self.navigate(String::new()),
            _ => self
                .redraw()
                .then(Action::toast("success", "已依伺服器記住的狀態重新載入。")),
        })
    }
}

/// The Linker table fragment. `params` are untrusted: only `mode` and `query` are read, and the
/// table whitelists the state it parses from `query`.
pub async fn render(input: RenderInput) -> laravel::Result<Html> {
    laravel::abort_unless(laravel::config().app.debug, 404)?;
    let mode = input.param("mode").unwrap_or_default();
    laravel::abort_unless(TARGETS.iter().any(|(m, _)| *m == mode), 404)?;
    let query = input.param("query").unwrap_or_default();
    laravel::abort_if(query.len() > MAX_QUERY_LENGTH, 422)?;

    Ok(table_demo::linker_table(mode, query).render())
}
