//! What every component shares, as PHP's `Node` with `HasAttributes` and `HasInteractions`:
//! extra attributes, a key, visibility, and the runtime interactions (render fragments and
//! Linker) mounted on the component's root element.

use std::fmt::Write;

use crate::attributes::{AttributeValue, Attributes};
use crate::html::escape;
use crate::runtime::linker::LinkerMount;
use crate::runtime::render::RenderMethod;
use crate::runtime::{self, Allow};

#[derive(Clone, Debug)]
pub struct NodeParts {
    pub(crate) attributes: Attributes,
    pub(crate) key: Option<String>,
    pub(crate) visible: bool,
    render_object: Option<Attributes>,
    linker: Option<Attributes>,
    render_blade: Option<Attributes>,
    render_auto: Option<Attributes>,
}

impl Default for NodeParts {
    fn default() -> Self {
        Self {
            attributes: Attributes::default(),
            key: None,
            visible: true,
            render_object: None,
            linker: None,
            render_blade: None,
            render_auto: None,
        }
    }
}

impl NodeParts {
    pub(crate) fn set_render_object(&mut self, name: &str, allow: &[Allow]) {
        assert!(!name.is_empty(), "@renderObject 需要名稱（狀態命名空間用它）");
        self.render_object = Some(runtime::render_object(name, allow));
    }

    pub(crate) fn set_linker(&mut self, mount: &LinkerMount, stateless: bool) {
        let is_stateless = matches!(
            mount.attributes.get("data-linker-mode"),
            Some(AttributeValue::Text(mode)) if mode == "stateless"
        );
        let alias = match mount.attributes.get("data-linker") {
            Some(AttributeValue::Text(alias)) => alias.clone(),
            _ => String::new(),
        };
        assert!(
            is_stateless == stateless,
            "Linker [{alias}] 是 {}，不能用 {} helper 掛載。",
            if is_stateless { "stateless" } else { "stateful" },
            if stateless { "stateless" } else { "stateful" },
        );
        self.linker = Some(mount.attributes.clone());
    }

    pub(crate) fn set_render_blade(
        &mut self,
        name: &str,
        method: RenderMethod,
        params: &[(&str, &str)],
        target: Option<&str>,
    ) {
        assert!(
            self.render_auto.is_none(),
            "renderBlade() 與 renderAuto() 不能用在同一個節點：兩者寫同一組 data-render-* 屬性。"
        );
        self.render_blade = Some(runtime::render_trigger(name, method, target, params));
    }

    pub(crate) fn set_render_auto(&mut self, name: &str, method: RenderMethod, params: &[(&str, &str)]) {
        assert!(
            self.render_blade.is_none(),
            "renderBlade() 與 renderAuto() 不能用在同一個節點：兩者寫同一組 data-render-* 屬性。"
        );
        self.render_auto = Some(runtime::render_auto(name, method, params));
    }

    /// Whether a Linker (stateful or stateless) is mounted.
    pub(crate) const fn has_linker(&self) -> bool {
        self.linker.is_some()
    }

    /// Appends space-separated tokens to an attribute, keeping each once (PHP `attributeTokens`).
    pub(crate) fn add_tokens(&mut self, name: &str, tokens: &str) {
        let mut all: Vec<String> = match self.attributes.get(name) {
            Some(AttributeValue::Text(current)) => current.split_whitespace().map(str::to_owned).collect(),
            _ => Vec::new(),
        };
        for token in tokens.split_whitespace() {
            let mut chars = token.chars();
            let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'));
            assert!(valid, "HTML token 屬性 [{name}] 包含不合法 token。");
            if !all.iter().any(|existing| existing == token) {
                all.push(token.to_owned());
            }
        }
        self.attributes.set(name, all.join(" "));
    }

    /// The runtime attributes, in PHP `interactionAttributes()` order.
    ///
    /// # Panics
    ///
    /// Panics when `render_auto` has no `id` to render into, as PHP throws.
    pub(crate) fn interaction_html(&self) -> String {
        if self.render_auto.is_some() {
            let has_id = matches!(self.attributes.get("id"), Some(AttributeValue::Text(id)) if !id.trim().is_empty());
            assert!(
                has_id,
                "renderAuto() 需要節點 id（內容會塞進 #id）：請先呼叫 .attribute(\"id\", \"…\")。"
            );
        }

        let mut html = String::new();
        for attributes in [&self.render_object, &self.linker, &self.render_blade, &self.render_auto]
            .into_iter()
            .flatten()
        {
            html.push_str(&attributes.render(&[]));
        }
        html
    }

    /// ` class="defaults extra" …extra attributes… …interactions…`
    pub(crate) fn render(&self, default_classes: &[&str]) -> String {
        self.render_with(&self.attributes, default_classes)
    }

    /// Like [`render`](Self::render), with the template's adjusted copy of the attributes.
    pub(crate) fn render_with(&self, attributes: &Attributes, default_classes: &[&str]) -> String {
        attributes.render(default_classes) + &self.interaction_html()
    }

    /// ` data-component-key="…"` when a key is set (Card's template prints it).
    pub(crate) fn key_html(&self) -> String {
        let mut html = String::new();
        if let Some(key) = &self.key {
            let _ = write!(html, " data-component-key=\"{}\"", escape(key));
        }
        html
    }
}

/// The PHP `Node` builder methods. `$($path).+` names the [`NodeParts`] field.
macro_rules! node_builders {
    ($type:ty, $($path:ident).+) => {
        impl $type {
            /// Sets the node key (PHP `key($key)`); containers and state scopes use it.
            #[must_use]
            pub fn key(mut self, key: impl Into<String>) -> Self {
                self.$($path).+.key = Some(key.into());
                self
            }

            /// The node key (PHP `key()`).
            #[must_use]
            pub fn get_key(&self) -> Option<&str> {
                self.$($path).+.key.as_deref()
            }

            /// Renders nothing unless `visible` (PHP `visible()`).
            #[must_use]
            pub const fn visible(mut self, visible: bool) -> Self {
                self.$($path).+.visible = visible;
                self
            }

            /// Renders nothing when `hidden` (PHP `hidden()`).
            #[must_use]
            pub const fn hidden(mut self, hidden: bool) -> Self {
                self.$($path).+.visible = !hidden;
                self
            }

            #[must_use]
            pub const fn is_visible(&self) -> bool {
                self.$($path).+.visible
            }

            /// Makes this element a render-fragment container (`data-render-blade-object`) whose
            /// fragments may do what `allow` lists (PHP `renderObject()`).
            ///
            /// # Panics
            ///
            /// Panics when the name is empty.
            #[must_use]
            pub fn render_object(mut self, name: &str, allow: &[$crate::runtime::Allow]) -> Self {
                self.$($path).+.set_render_object(name, allow);
                self
            }

            /// Mounts a stateful Linker component from
            /// [`linker::mount`](crate::runtime::linker::mount) (PHP `linker()`).
            ///
            /// # Panics
            ///
            /// Panics when the mount is stateless.
            #[must_use]
            pub fn linker(mut self, mount: &$crate::runtime::linker::LinkerMount) -> Self {
                self.$($path).+.set_linker(mount, false);
                self
            }

            /// Mounts a stateless Linker component (PHP `stateless()`).
            ///
            /// # Panics
            ///
            /// Panics when the mount is stateful.
            #[must_use]
            pub fn stateless(mut self, mount: &$crate::runtime::linker::LinkerMount) -> Self {
                self.$($path).+.set_linker(mount, true);
                self
            }

            /// Renders fragment `name` into `target` when clicked (PHP `renderBlade()`). Extra
            /// `data-*` attributes go through [`attribute`](Self::attribute).
            ///
            /// # Panics
            ///
            /// Panics when `render_auto` is already set.
            #[must_use]
            pub fn render_blade(
                mut self,
                name: &str,
                method: $crate::runtime::render::RenderMethod,
                params: &[(&str, &str)],
                target: Option<&str>,
            ) -> Self {
                self.$($path).+.set_render_blade(name, method, params, target);
                self
            }

            /// Renders fragment `name` into this element after the page loads (PHP
            /// `renderAuto()`). The element needs an `id`.
            ///
            /// # Panics
            ///
            /// Panics when `render_blade` is already set.
            #[must_use]
            pub fn render_auto(
                mut self,
                name: &str,
                method: $crate::runtime::render::RenderMethod,
                params: &[(&str, &str)],
            ) -> Self {
                self.$($path).+.set_render_auto(name, method, params);
                self
            }

            /// Merges a set of extra attributes, as PHP's `attributes([...])`.
            #[must_use]
            pub fn attributes(mut self, attributes: $crate::Attributes) -> Self {
                self.$($path).+.attributes.merge(attributes);
                self
            }

            #[must_use]
            pub fn attribute(mut self, name: &str, value: impl Into<$crate::AttributeValue>) -> Self {
                self.$($path).+.attributes.set(name, value);
                self
            }

            /// Appends space-separated tokens (ARIA id refs, `rel`, …) to an attribute, each once.
            ///
            /// # Panics
            ///
            /// Panics on a token outside `^[A-Za-z][A-Za-z0-9_:.-]*$`.
            #[must_use]
            pub fn attribute_tokens(mut self, name: &str, tokens: &str) -> Self {
                self.$($path).+.add_tokens(name, tokens);
                self
            }

            #[must_use]
            pub fn get_attribute(&self, name: &str) -> Option<&$crate::AttributeValue> {
                self.$($path).+.attributes.get(name)
            }

            #[must_use]
            pub fn class(mut self, classes: &str) -> Self {
                self.$($path).+.attributes.add_classes(classes.split_whitespace());
                self
            }
        }
    };
}

pub(crate) use node_builders;

/// One `data-linker-bind` trigger (PHP `linkerCall()`): calls `method` on the nearest Linker
/// host. Defaults match PHP: on `click`, preventing the default action.
///
/// ```
/// use cg_component::{Button, Component, LinkerCall};
///
/// let html = Button::new("Delete")
///     .linker_call(LinkerCall::new("destroy").args("id").confirm("Delete it?"))
///     .render();
/// assert!(html.as_str().contains("data-linker-bind"));
/// ```
#[derive(Clone, Debug)]
pub struct LinkerCall {
    method: String,
    on: String,
    args: Option<serde_json::Value>,
    value: Option<String>,
    extra: Option<serde_json::Value>,
    debounce: Option<u32>,
    prevent: bool,
    confirm: Option<serde_json::Value>,
}

impl LinkerCall {
    /// # Panics
    ///
    /// Panics on a method outside `^[a-zA-Z][a-zA-Z0-9]*$`.
    #[must_use]
    pub fn new(method: &str) -> Self {
        let mut chars = method.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric());
        assert!(valid, "@linkerBind 第 0 組的 call 不合法：{method}");
        Self {
            method: method.to_owned(),
            on: "click".to_owned(),
            args: None,
            value: None,
            extra: None,
            debounce: None,
            prevent: true,
            confirm: None,
        }
    }

    /// The DOM event (`click`, `input`, `change`, `cg:rendered`, …).
    ///
    /// # Panics
    ///
    /// Panics on an event outside `^[a-zA-Z][a-zA-Z0-9:._-]*$`.
    #[must_use]
    pub fn on(mut self, event: &str) -> Self {
        let mut chars = event.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | '_' | '-'));
        assert!(valid, "@linkerBind 第 0 組的 on 不合法：{event}");
        self.on = event.to_owned();
        self
    }

    /// `'form'`, field names (`'a,b'`), JSON text, or a JSON array/object of names or literals.
    #[must_use]
    pub fn args(mut self, args: impl Into<serde_json::Value>) -> Self {
        self.args = Some(args.into());
        self
    }

    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Extra arguments merged into the call, a JSON object.
    #[must_use]
    pub fn extra(mut self, extra: serde_json::Value) -> Self {
        self.extra = Some(extra);
        self
    }

    #[must_use]
    pub const fn debounce(mut self, milliseconds: u32) -> Self {
        self.debounce = Some(milliseconds);
        self
    }

    #[must_use]
    pub const fn prevent(mut self, prevent: bool) -> Self {
        self.prevent = prevent;
        self
    }

    /// Asks before calling.
    #[must_use]
    pub fn confirm(mut self, message: &str) -> Self {
        self.confirm = Some(serde_json::json!({ "message": message }));
        self
    }

    /// Asks with a full dialog: `message` plus `title`, `label`, `target`, `danger`.
    ///
    /// # Panics
    ///
    /// Panics on another key or without a `message`.
    #[must_use]
    pub fn confirm_with(mut self, confirm: serde_json::Value) -> Self {
        const KEYS: &[&str] = &["message", "title", "label", "target", "danger"];
        let object = confirm.as_object().expect("confirm 要是物件");
        if let Some(bad) = object.keys().find(|key| !KEYS.contains(&key.as_str())) {
            panic!("@linkerBind 第 0 組的 confirm 有認不得的 key：{bad}");
        }
        assert!(
            object
                .get("message")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|m| !m.is_empty()),
            "@linkerBind 第 0 組的 confirm 需要 message"
        );
        self.confirm = Some(confirm);
        self
    }

    /// The attribute value, in PHP `LinkerAttributes::bindingValue`'s key order.
    pub(crate) fn to_attribute(&self) -> String {
        let json = |value: &serde_json::Value| value.to_string();
        let text = |text: &str| serde_json::Value::from(text).to_string();

        let mut out = format!(r#"[{{"call":{},"on":{}"#, text(&self.method), text(&self.on));
        if let Some(args) = &self.args {
            let _ = write!(out, r#","args":{}"#, json(args));
        }
        if let Some(value) = &self.value {
            let _ = write!(out, r#","value":{}"#, text(value));
        }
        if let Some(extra) = &self.extra {
            let _ = write!(out, r#","extra":{}"#, json(extra));
        }
        if let Some(debounce) = self.debounce {
            let _ = write!(out, r#","debounce":{debounce}"#);
        }
        let _ = write!(out, r#","prevent":{}"#, self.prevent);
        if let Some(confirm) = &self.confirm {
            let _ = write!(out, r#","confirm":{}"#, json(confirm));
        }
        out.push_str("}]");
        out
    }
}

impl From<&str> for LinkerCall {
    fn from(method: &str) -> Self {
        Self::new(method)
    }
}

#[cfg(test)]
mod tests {
    use crate::runtime::Allow;
    use crate::runtime::linker::LinkerMount;
    use crate::runtime::render::RenderMethod;
    use crate::{Attributes, Badge, Card, Component, Content, Stack, TextInput};

    fn mount(stateless: bool) -> LinkerMount {
        let mut attributes = Attributes::default();
        attributes.set("data-linker", "counter");
        if stateless {
            attributes.set("data-linker-mode", "stateless");
        } else {
            attributes.set("data-linker-instance", "i-1");
        }
        LinkerMount { attributes }
    }

    #[test]
    fn linker_mounts_land_on_the_root() {
        let html = Badge::new("x").linker(&mount(false)).render();
        assert!(
            html.as_str()
                .contains(r#"data-linker="counter" data-linker-instance="i-1""#)
        );

        let html = Badge::new("x").stateless(&mount(true)).render();
        assert!(html.as_str().contains(r#"data-linker-mode="stateless""#));
    }

    #[test]
    #[should_panic(expected = "不能用 stateful helper 掛載")]
    fn a_stateless_mount_needs_the_stateless_helper() {
        let _ = Badge::new("x").linker(&mount(true));
    }

    #[test]
    #[should_panic(expected = "不能用在同一個節點")]
    fn render_blade_and_render_auto_exclude_each_other() {
        let _ = Badge::new("x")
            .render_blade("clock", RenderMethod::Components, &[], None)
            .render_auto("clock", RenderMethod::Components, &[]);
    }

    #[test]
    #[should_panic(expected = "renderAuto() 需要節點 id")]
    fn render_auto_needs_an_id() {
        let _ = Stack::new()
            .render_auto("clock", RenderMethod::Components, &[])
            .render();
    }

    #[test]
    fn keys_getters_and_mixed_children() {
        let input = TextInput::new("user.email").key("k");
        assert_eq!(input.get_key(), Some("k"));
        assert_eq!(input.get_name(), "user.email");
        assert_eq!(input.get_id(), "cg-field-user-email");
        assert_eq!(input.clone().id("email").get_id(), "email");

        let children: Vec<Box<dyn Component>> = vec![Box::new(Badge::new("A")), Box::new(Content::from("<b>"))];
        let card = Card::new("T").components(children);
        assert!(card.get_body().as_str().contains("&lt;b&gt;"));
        assert_eq!(card.get_title().and_then(Content::as_text), Some("T"));
        assert!(!card.is_collapsible());
    }

    #[test]
    fn a_collapsible_card_replaces_the_callers_render_object() {
        let html = Card::new("T")
            .render_object("mine", &[Allow::Render])
            .collapsible(true, false)
            .render();

        assert!(!html.as_str().contains(r#"data-render-blade-object="mine""#));
        assert!(html.as_str().contains(r#"data-render-allow="state:read state:write""#));
    }
}
