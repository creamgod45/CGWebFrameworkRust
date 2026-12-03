use cg_component::runtime::linker::Action;
use serde_json::Value;

pub(crate) fn fragment(target: &str, name: &str, params: Value, fresh: bool) -> Action {
    let mut args = serde_json::json!({ "target": target, "name": name, "params": params });
    if fresh {
        args["fresh"] = Value::Bool(true);
    }
    Action::new("render.fragment", args).expect("render.fragment arguments")
}

pub(crate) fn action(name: &str, args: Value) -> Action {
    Action::new(name, args).expect("built-in action arguments")
}
