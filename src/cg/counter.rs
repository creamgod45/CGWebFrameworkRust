//! A stateful Linker component: the count lives on the server, keyed by the page's instance.

use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Default, Serialize, Deserialize)]
pub struct Counter {
    pub count: i64,
    pub step: i64,
}

impl LinkerComponent for Counter {
    const ALIAS: &'static str = "counter";
    const METHODS: &'static [&'static str] = &["increment", "reset", "setStep"];

    async fn mount(&mut self, _: &LinkerContext, params: &Args) -> laravel::Result<()> {
        self.count = params.get("start").and_then(Value::as_i64).unwrap_or(0);
        self.step = 1;
        Ok(())
    }

    async fn call(&mut self, _: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        match method {
            "increment" => self.count += self.step,
            "reset" => {
                self.count = 0;
                return Ok(self.state().then(Action::toast("info", "已歸零")));
            }
            "setStep" => {
                let step = args
                    .get("step")
                    .and_then(|v| v.as_str()?.parse::<i64>().ok().or(v.as_i64()));
                match step {
                    Some(step) if (1..=100).contains(&step) => self.step = step,
                    _ => return Ok(LinkerResponse::validation([("step", "步長必須是 1 到 100 的整數。")])),
                }
            }
            _ => unreachable!("METHODS lists every method"),
        }
        Ok(self.state())
    }
}

impl Counter {
    fn state(&self) -> LinkerResponse {
        LinkerResponse::ok()
            .data("count", self.count)
            .data("step", json!(self.step))
    }
}
