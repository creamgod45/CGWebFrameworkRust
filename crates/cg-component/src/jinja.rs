use std::str::FromStr;

use laravel::view::ViewConfig;
use laravel::view::minijinja::value::{Kwargs, ValueKind};
use laravel::view::minijinja::{Environment, Error, ErrorKind, State, Value};

use crate::Component;
use crate::attributes::{AttributeValue, Attributes, validate_name};
use crate::badge::Badge;
use crate::button::{Button, ButtonValue};
use crate::html::Content;
use crate::icon::{Icon, IconDefinition};

/// Registers the template functions `cg_badge`, `cg_button` and `cg_icon`.
///
/// Call it from `with_views` in `src/app.rs` (or a package's service provider):
///
/// ```ignore
/// .with_views(|views, _| {
///     cg_component::register(views);
/// })
/// ```
pub fn register(views: &mut ViewConfig) {
    views.minijinja(add_functions);
}

/// Adds the component functions to a bare MiniJinja environment.
pub fn add_functions(environment: &mut Environment<'static>) {
    environment.add_function("cg_badge", badge);
    environment.add_function("cg_button", button);
    environment.add_function("cg_icon", icon);
    environment.add_function("cg_head", head);
    environment.add_function("cg_html_attrs", html_attrs);
}

/// `cg_head()`: the CSRF, render-token and endpoint meta tags that
/// [`share_head`](crate::runtime::share_head) prepared for this request. Empty without it.
fn head(state: &State) -> Value {
    shared_markup(state, crate::runtime::HEAD_VARIABLE)
}

/// `<html{{ cg_html_attrs() }}>`: ` data-cg-endpoints="m-…"`.
fn html_attrs(state: &State) -> Value {
    shared_markup(state, crate::runtime::HTML_ATTRIBUTE_VARIABLE)
}

fn shared_markup(state: &State, name: &str) -> Value {
    let markup = state
        .lookup(name)
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default();
    Value::from_safe_string(markup)
}

/// `cg_badge(label, color=, size=, icon=, rounded=, attrs={})`
fn badge(label: Value, kwargs: Kwargs) -> Result<Value, Error> {
    let mut badge = Badge::new(content(&label));

    if let Some(color) = kwargs.get::<Option<&str>>("color")? {
        badge = badge.color(parse(color)?);
    }
    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        badge = badge.size(parse(size)?);
    }
    if let Some(name) = kwargs.get::<Option<&str>>("icon")? {
        badge = badge.icon(small_icon(name)?);
    }
    if let Some(rounded) = kwargs.get::<Option<bool>>("rounded")? {
        badge = badge.rounded(rounded);
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&badge.attributes(attributes)))
}

/// `cg_button(label, color=, size=, variant=, icon=, icon_position=, icon_only=, disabled=,
/// type=, name=, value=, attrs={})`. `icon_only` is `true` or the accessible label.
fn button(label: Value, kwargs: Kwargs) -> Result<Value, Error> {
    let mut button = Button::new(content(&label));

    if let Some(color) = kwargs.get::<Option<&str>>("color")? {
        button = button.color(parse(color)?);
    }
    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        button = button.size(parse(size)?);
    }
    if let Some(variant) = kwargs.get::<Option<&str>>("variant")? {
        button = button.variant(parse(variant)?);
    }
    if let Some(name) = kwargs.get::<Option<&str>>("icon")? {
        button = button.icon(small_icon(name)?);
    }
    if let Some(position) = kwargs.get::<Option<&str>>("icon_position")? {
        button = button.icon_position(parse(position)?);
    }
    if let Some(icon_only) = kwargs.get::<Option<Value>>("icon_only")? {
        match icon_only.as_str() {
            Some(label) => button = button.icon_only(Some(label)),
            None if icon_only.is_true() => button = button.icon_only(None),
            None => {}
        }
    }
    if let Some(disabled) = kwargs.get::<Option<bool>>("disabled")? {
        button = button.disabled(disabled);
    }
    if let Some(button_type) = kwargs.get::<Option<&str>>("type")? {
        button = button.button_type(parse(button_type)?);
    }
    if let Some(name) = kwargs.get::<Option<&str>>("name")? {
        button = button.name(name);
    }
    if let Some(value) = kwargs.get::<Option<Value>>("value")? {
        button = button.value(button_value(&value));
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    let button = button.attributes(attributes);
    button.validate().map_err(invalid)?;

    Ok(safe(&button))
}

/// `cg_icon(name, size=, label=, attrs={})`
fn icon(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    IconDefinition::find(name).map_err(invalid)?;
    let mut icon = Icon::new(name);

    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        icon = icon.size(parse(size)?);
    }
    if let Some(label) = kwargs.get::<Option<&str>>("label")? {
        icon = icon.label(label);
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&icon.attributes(attributes)))
}

fn safe(component: &impl Component) -> Value {
    Value::from_safe_string(component.render().into_string())
}

/// Safe strings (such as `caller()` output or values marked `|safe`) stay markup; anything else
/// is text and gets escaped...
fn content(label: &Value) -> Content {
    if label.is_safe() {
        Content::Html(laravel::view::Html::raw(label.to_string()))
    } else {
        Content::Text(label.to_string())
    }
}

fn small_icon(name: &str) -> Result<Icon, Error> {
    IconDefinition::find(name).map_err(invalid)?;
    Ok(Icon::new(name).size(crate::IconSize::Sm))
}

fn button_value(value: &Value) -> ButtonValue {
    match value.kind() {
        ValueKind::Bool => ButtonValue::from(value.is_true()),
        _ => ButtonValue::from(value.to_string()),
    }
}

/// Reads `attrs={...}`: strings and numbers become values, `true` a bare attribute, `false` and
/// `none` are skipped, and `class` takes a string or a list.
fn attributes(map: Option<Value>) -> Result<Attributes, Error> {
    let mut attributes = Attributes::default();
    let Some(map) = map.filter(|map| !map.is_none() && !map.is_undefined()) else {
        return Ok(attributes);
    };

    if map.kind() != ValueKind::Map {
        return Err(invalid("attrs 必須是 map，例如 attrs={\"data-x\": 1}。".to_owned()));
    }

    for key in map.try_iter()? {
        let name = key.to_string();
        validate_name(&name).map_err(invalid)?;
        let value = map.get_item(&key)?;

        if name == "class" {
            let classes: Vec<String> = match value.kind() {
                ValueKind::Seq => value.try_iter()?.map(|class| class.to_string()).collect(),
                ValueKind::None | ValueKind::Undefined => Vec::new(),
                _ => value.to_string().split_whitespace().map(str::to_owned).collect(),
            };
            attributes.add_classes(classes);
            continue;
        }

        match value.kind() {
            ValueKind::None | ValueKind::Undefined => {}
            ValueKind::Bool => attributes.set(&name, AttributeValue::Flag(value.is_true())),
            ValueKind::String | ValueKind::Number => attributes.set(&name, value.to_string()),
            _ => return Err(invalid(format!("HTML 屬性 [{name}] 的值必須是字串、數字或布林。"))),
        }
    }

    Ok(attributes)
}

fn parse<T: FromStr<Err = String>>(value: &str) -> Result<T, Error> {
    value.parse().map_err(invalid)
}

fn invalid(message: String) -> Error {
    Error::new(ErrorKind::InvalidOperation, message)
}
