use std::str::FromStr;

use laravel::view::ViewConfig;
use laravel::view::minijinja::value::{Kwargs, ValueKind};
use laravel::view::minijinja::{Environment, Error, ErrorKind, State, Value};

use crate::Component;
use crate::alert::Alert;
use crate::attributes::{AttributeValue, Attributes, validate_name};
use crate::badge::Badge;
use crate::button::{Button, ButtonValue};
use crate::card::Card;
use crate::choice::{Checkbox, Toggle};
use crate::field::{Label, valid_id, valid_name};
use crate::field_set::FieldSet;
use crate::html::Content;
use crate::icon::{Icon, IconDefinition};
use crate::link::Link;
use crate::modal::Modal;
use crate::progress_bar::ProgressBar;
use crate::select::{SegmentedControl, Select};
use crate::stack::Stack;
use crate::text_input::{TextArea, TextInput};

/// The options every action takes: `color=`, `size=`, `variant=`, `icon=`, `icon_position=`,
/// `icon_only=` (`true` or the accessible label), `disabled=`.
macro_rules! apply_action_options {
    ($action:ident, $kwargs:ident) => {
        if let Some(color) = $kwargs.get::<Option<&str>>("color")? {
            $action = $action.color(parse(color)?);
        }
        if let Some(size) = $kwargs.get::<Option<&str>>("size")? {
            $action = $action.size(parse(size)?);
        }
        if let Some(variant) = $kwargs.get::<Option<&str>>("variant")? {
            $action = $action.variant(parse(variant)?);
        }
        if let Some(name) = $kwargs.get::<Option<&str>>("icon")? {
            $action = $action.icon(small_icon(name)?);
        }
        if let Some(position) = $kwargs.get::<Option<&str>>("icon_position")? {
            $action = $action.icon_position(parse(position)?);
        }
        if let Some(icon_only) = $kwargs.get::<Option<Value>>("icon_only")? {
            match icon_only.as_str() {
                Some(label) => $action = $action.icon_only(Some(label)),
                None if icon_only.is_true() => $action = $action.icon_only(None),
                None => {}
            }
        }
        if let Some(disabled) = $kwargs.get::<Option<bool>>("disabled")? {
            $action = $action.disabled(disabled);
        }
    };
}

/// The options every field takes: `label=`, `id=`, `helper_text=`, `error=`, `required=`,
/// `disabled=`, `read_only=`, `state=`, `live=`, `attrs={}`.
macro_rules! apply_field_options {
    ($field:ident, $kwargs:ident) => {
        if let Some(label) = $kwargs.get::<Option<Value>>("label")? {
            $field = $field.label(content(&label));
        }
        if let Some(id) = $kwargs.get::<Option<&str>>("id")? {
            check(valid_id(id), &format!("Field id 不合法 [{id}]。"))?;
            $field = $field.id(id);
        }
        if let Some(text) = $kwargs.get::<Option<&str>>("helper_text")? {
            $field = $field.helper_text(text);
        }
        if let Some(error) = $kwargs.get::<Option<&str>>("error")? {
            $field = $field.error(error);
        }
        if let Some(required) = $kwargs.get::<Option<bool>>("required")? {
            $field = $field.required(required);
        }
        if let Some(disabled) = $kwargs.get::<Option<bool>>("disabled")? {
            $field = $field.disabled(disabled);
        }
        if let Some(read_only) = $kwargs.get::<Option<bool>>("read_only")? {
            $field = $field.read_only(read_only);
        }
        if let Some(key) = $kwargs.get::<Option<&str>>("state")? {
            crate::button::validate_state_key(key).map_err(invalid)?;
            $field = $field.state(key);
        }
        if let Some(method) = $kwargs.get::<Option<&str>>("live")? {
            $field = $field.live(method);
        }
        $field = $field.attributes(attributes($kwargs.get::<Option<Value>>("attrs")?)?);
    };
}

/// Registers the template functions: `cg_badge`, `cg_button`, `cg_link`, `cg_icon`, `cg_label`,
/// `cg_card`, `cg_stack`, `cg_alert`, `cg_progress_bar`, `cg_modal`, `cg_field_set` and the
/// fields `cg_text_input`, `cg_text_area`, `cg_select`, `cg_checkbox`, `cg_toggle`,
/// `cg_segmented_control`. Containers take their body from a call block:
///
/// ```jinja
/// {% call cg_card("Billing", description="Invoices") %}…{% endcall %}
/// ```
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
    environment.add_function("cg_card", card);
    environment.add_function("cg_stack", stack);
    environment.add_function("cg_alert", alert);
    environment.add_function("cg_progress_bar", progress_bar);
    environment.add_function("cg_link", link);
    environment.add_function("cg_label", label);
    environment.add_function("cg_text_input", text_input);
    environment.add_function("cg_text_area", text_area);
    environment.add_function("cg_select", select);
    environment.add_function("cg_checkbox", checkbox);
    environment.add_function("cg_toggle", toggle);
    environment.add_function("cg_segmented_control", segmented_control);
    environment.add_function("cg_field_set", field_set);
    environment.add_function("cg_modal", modal);
    environment.add_function("cg_render_object", render_object);
    environment.add_function("cg_linker_bind", linker_bind);
    environment.add_function("cg_head", head);
    environment.add_function("cg_html_attrs", html_attrs);
}

/// `<div{{ cg_render_object("calc", ["render", "state:read", "state:write"]) }}>`, PHP's
/// `@renderObject('calc', [...])`.
fn render_object(name: &str, allow: Option<Vec<String>>) -> Result<Value, Error> {
    let allow = allow
        .unwrap_or_default()
        .iter()
        .map(|value| value.parse().map_err(|message: String| invalid(message)))
        .collect::<Result<Vec<crate::runtime::Allow>, Error>>()?;
    Ok(Value::from_safe_string(
        crate::runtime::render_object(name, &allow).render(&[]),
    ))
}

/// `<button{{ cg_linker_bind([{"on": "click", "call": "save"}]) }}>`, PHP's `@linkerBind([...])`.
fn linker_bind(bindings: Value) -> Result<Value, Error> {
    let bindings = serde_json::to_value(&bindings).map_err(|error| invalid(error.to_string()))?;
    let (name, value) = crate::runtime::linker::bind(&bindings).map_err(invalid)?;
    let mut attributes = Attributes::default();
    attributes.set(&name, value);
    Ok(Value::from_safe_string(attributes.render(&[])))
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
    apply_action_options!(button, kwargs);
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

/// `{% call cg_card(title, description=, url=, image=, color=, heading_level=, collapsible=,
/// collapsed=, key=, attrs={}) %}body{% endcall %}`
fn card(state: &State, title: Option<Value>, kwargs: Kwargs) -> Result<Value, Error> {
    let mut card = match title.filter(|title| !title.is_none() && !title.is_undefined()) {
        Some(title) => Card::new(content(&title)),
        None => Card::untitled(),
    };

    if let Some(description) = kwargs.get::<Option<Value>>("description")? {
        card = card.description(content(&description));
    }
    if let Some(url) = kwargs.get::<Option<&str>>("url")? {
        check(
            crate::safe_url::link(url),
            "Card url 只接受相對網址或 http、https、mailto、tel。",
        )?;
        card = card.url(url);
    }
    if let Some(image) = kwargs.get::<Option<&str>>("image")? {
        check(
            crate::safe_url::http(image),
            "Card image 只接受安全的相對、http 或 https 網址。",
        )?;
        card = card.image(image);
    }
    if let Some(color) = kwargs.get::<Option<&str>>("color")? {
        card = card.color(parse(color)?);
    }
    if let Some(level) = kwargs.get::<Option<u8>>("heading_level")? {
        check((2..=6).contains(&level), "Card headingLevel 必須介於 2 到 6。")?;
        card = card.heading_level(level);
    }
    let collapsed = kwargs.get::<Option<bool>>("collapsed")?.unwrap_or(false);
    if kwargs.get::<Option<bool>>("collapsible")?.unwrap_or(false) {
        card = card.collapsible(true, collapsed);
    }
    if let Some(key) = kwargs.get::<Option<&str>>("key")? {
        card = card.key(key);
    }
    let body = caller(state, &kwargs)?;
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&card.push(body).attributes(attributes)))
}

/// `{% call cg_stack(direction=, gap=, align=, justify=, wrap=, attrs={}) %}…{% endcall %}`
fn stack(state: &State, kwargs: Kwargs) -> Result<Value, Error> {
    let mut stack = Stack::new();

    if let Some(direction) = kwargs.get::<Option<&str>>("direction")? {
        stack = stack.direction(parse(direction)?);
    }
    if let Some(gap) = kwargs.get::<Option<&str>>("gap")? {
        stack = stack.gap(parse(gap)?);
    }
    if let Some(align) = kwargs.get::<Option<&str>>("align")? {
        stack = stack.align(parse(align)?);
    }
    if let Some(justify) = kwargs.get::<Option<&str>>("justify")? {
        stack = stack.justify(parse(justify)?);
    }
    if let Some(wrap) = kwargs.get::<Option<bool>>("wrap")? {
        stack = stack.wrap(wrap);
    }
    let body = caller(state, &kwargs)?;
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&stack.push(body).attributes(attributes)))
}

/// `cg_alert(message, title=, type=, icon=, dismissible=, visibility_state=, key=, attrs={})`.
/// `icon=false` hides the icon; `dismissible` is `true` or the close button's label.
fn alert(message: Value, kwargs: Kwargs) -> Result<Value, Error> {
    let mut alert = Alert::new(content(&message));

    if let Some(title) = kwargs.get::<Option<Value>>("title")? {
        alert = alert.title(content(&title));
    }
    if let Some(kind) = kwargs.get::<Option<&str>>("type")? {
        alert = alert.kind(parse(kind)?);
    }
    if let Some(icon) = kwargs.get::<Option<Value>>("icon")? {
        match icon.as_str() {
            Some(name) => {
                IconDefinition::find(name).map_err(invalid)?;
                alert = alert.icon(Icon::new(name));
            }
            None if !icon.is_true() => alert = alert.without_icon(),
            None => {}
        }
    }
    if let Some(key) = kwargs.get::<Option<&str>>("visibility_state")? {
        check(
            crate::button::validate_state_key(key).is_ok() && !key.starts_with('@'),
            &format!("Alert visibility state key 不合法 [{key}]。"),
        )?;
        alert = alert.visibility_state(key);
    }
    if let Some(key) = kwargs.get::<Option<&str>>("key")? {
        alert = alert.key(key);
    }
    if let Some(dismissible) = kwargs.get::<Option<Value>>("dismissible")? {
        match dismissible.as_str() {
            Some(label) => {
                check(!label.trim().is_empty(), "Alert close label 不可為空。")?;
                alert = alert.dismissible(label);
            }
            None if dismissible.is_true() => alert = alert.dismissible("關閉通知"),
            None => {}
        }
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&alert.attributes(attributes)))
}

/// `cg_progress_bar(label, value=, min=, max=, show_value=, show_label=, unit=, prefix=, color=,
/// size=, attrs={})`
fn progress_bar(label: Option<&str>, kwargs: Kwargs) -> Result<Value, Error> {
    let mut bar = label.map_or_else(ProgressBar::default, ProgressBar::new);

    let min = kwargs.get::<Option<f64>>("min")?;
    let max = kwargs.get::<Option<f64>>("max")?;
    if min.is_some() || max.is_some() {
        let (min, max) = (min.unwrap_or(0.0), max.unwrap_or(100.0));
        check(
            min.is_finite() && max.is_finite() && min < max,
            "Progress min 必須小於 max。",
        )?;
        bar = bar.range(min, max);
    }
    if let Some(value) = kwargs.get::<Option<f64>>("value")? {
        bar = bar.value(value);
    }
    if let Some(show) = kwargs.get::<Option<bool>>("show_value")? {
        bar = bar.show_value(show);
    }
    if let Some(show) = kwargs.get::<Option<bool>>("show_label")? {
        bar = bar.show_label(show);
    }
    let suffix = kwargs.get::<Option<&str>>("unit")?;
    let prefix = kwargs.get::<Option<&str>>("prefix")?;
    if suffix.is_some() || prefix.is_some() {
        bar = bar.unit(suffix.unwrap_or_default(), prefix.unwrap_or_default());
    }
    if let Some(color) = kwargs.get::<Option<&str>>("color")? {
        bar = bar.color(parse(color)?);
    }
    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        bar = bar.size(parse(size)?);
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    let bar = bar.attributes(attributes);
    bar.validate().map_err(invalid)?;

    Ok(safe(&bar))
}

fn field_name(name: &str) -> Result<&str, Error> {
    check(valid_name(name), &format!("Field name 不合法 [{name}]。"))?;
    Ok(name)
}

/// `cg_link(label, url, color=, size=, variant=, icon=, icon_position=, icon_only=, disabled=,
/// target=, new_tab=, rel=, download=, attrs={})`. `download` is `true` or a filename.
fn link(label: Value, url: &str, kwargs: Kwargs) -> Result<Value, Error> {
    check(
        crate::safe_url::link(url),
        "Link url 只接受安全的相對、http、https、mailto 或 tel 網址。",
    )?;
    let mut link = Link::new(content(&label), url);
    apply_action_options!(link, kwargs);

    if let Some(target) = kwargs.get::<Option<&str>>("target")? {
        link = link.target(parse(target)?);
    }
    if let Some(new_tab) = kwargs.get::<Option<bool>>("new_tab")? {
        link = link.new_tab(new_tab);
    }
    if let Some(rel) = kwargs.get::<Option<&str>>("rel")? {
        for token in rel.split_whitespace() {
            let mut chars = token.chars();
            let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            check(valid, &format!("Link rel token 不合法 [{token}]。"))?;
        }
        link = link.rel(rel);
    }
    if let Some(download) = kwargs.get::<Option<Value>>("download")? {
        match download.as_str() {
            Some(filename) => link = link.download(Some(filename)),
            None if download.is_true() => link = link.download(None),
            None => {}
        }
    }
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    let link = link.attributes(attributes);
    link.validate().map_err(invalid)?;
    Ok(safe(&link))
}

/// `cg_label(text, for=, required=, hidden=)`
fn label(text: Value, kwargs: Kwargs) -> Result<Value, Error> {
    let mut label = Label::new(content(&text));
    if let Some(id) = kwargs.get::<Option<&str>>("for")? {
        label = label.for_id(id);
    }
    if let Some(required) = kwargs.get::<Option<bool>>("required")? {
        label = label.required(required);
    }
    if let Some(hidden) = kwargs.get::<Option<bool>>("hidden")? {
        label = label.visually_hidden(hidden);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&label))
}

/// `cg_text_input(name, type=, value=, placeholder=, autocomplete=, min=, max=, step=,
/// min_length=, max_length=, input_mode=, …field options)`
fn text_input(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut input = TextInput::new(field_name(name)?);
    apply_field_options!(input, kwargs);

    if let Some(input_type) = kwargs.get::<Option<&str>>("type")? {
        input = input.input_type(parse(input_type)?);
    }
    if let Some(value) = kwargs.get::<Option<Value>>("value")?.filter(|v| !v.is_none()) {
        input = input.value(button_value(&value));
    }
    if let Some(placeholder) = kwargs.get::<Option<&str>>("placeholder")? {
        input = input.placeholder(placeholder);
    }
    if let Some(autocomplete) = kwargs.get::<Option<&str>>("autocomplete")? {
        input = input.autocomplete(autocomplete);
    }
    if let Some(min) = kwargs.get::<Option<Value>>("min")? {
        input = input.min(min);
    }
    if let Some(max) = kwargs.get::<Option<Value>>("max")? {
        input = input.max(max);
    }
    if let Some(step) = kwargs.get::<Option<Value>>("step")? {
        input = input.step(step);
    }
    if let Some(length) = kwargs.get::<Option<u32>>("min_length")? {
        input = input.min_length(length);
    }
    if let Some(length) = kwargs.get::<Option<u32>>("max_length")? {
        input = input.max_length(length);
    }
    if let Some(mode) = kwargs.get::<Option<&str>>("input_mode")? {
        input = input.input_mode(mode);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&input))
}

/// `cg_text_area(name, value=, placeholder=, rows=, min_length=, max_length=, …field options)`
fn text_area(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut area = TextArea::new(field_name(name)?);
    apply_field_options!(area, kwargs);

    if let Some(value) = kwargs.get::<Option<&str>>("value")? {
        area = area.value(value);
    }
    if let Some(placeholder) = kwargs.get::<Option<&str>>("placeholder")? {
        area = area.placeholder(placeholder);
    }
    if let Some(rows) = kwargs.get::<Option<u32>>("rows")? {
        check(rows >= 1, "TextArea rows 必須是正整數。")?;
        area = area.rows(rows);
    }
    if let Some(length) = kwargs.get::<Option<u32>>("min_length")? {
        area = area.min_length(length);
    }
    if let Some(length) = kwargs.get::<Option<u32>>("max_length")? {
        area = area.max_length(length);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&area))
}

/// `(value, label)` pairs from a map or a list of `[value, label]`. A map value that is itself a
/// map or list is a group, returned with its own pairs.
fn option_entries(options: &Value) -> Result<Vec<(String, Value)>, Error> {
    match options.kind() {
        ValueKind::Map => options
            .try_iter()?
            .map(|key| Ok((key.to_string(), options.get_item(&key)?)))
            .collect(),
        ValueKind::Seq => options
            .try_iter()?
            .map(|pair| Ok((pair.get_item_by_index(0)?.to_string(), pair.get_item_by_index(1)?)))
            .collect(),
        ValueKind::None | ValueKind::Undefined => Ok(Vec::new()),
        _ => Err(invalid("options 必須是 map 或 [value, label] 清單。".to_owned())),
    }
}

/// `cg_select(name, options=, selected=, placeholder=, multiple=, …field options)`. `options`
/// is a map or a list of `[value, label]`; a map value that is a map is an `<optgroup>`.
fn select(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut select = Select::new(field_name(name)?);
    apply_field_options!(select, kwargs);

    if let Some(multiple) = kwargs.get::<Option<bool>>("multiple")? {
        select = select.multiple(multiple);
    }
    if let Some(options) = kwargs.get::<Option<Value>>("options")? {
        for (value, label) in option_entries(&options)? {
            if matches!(label.kind(), ValueKind::Map | ValueKind::Seq) {
                let group: Vec<(String, String)> = option_entries(&label)?
                    .into_iter()
                    .map(|(value, label)| (value, label.to_string()))
                    .collect();
                select = select.group(value, group);
            } else {
                select = select.option(value, label.to_string());
            }
        }
    }
    if let Some(selected) = kwargs.get::<Option<Value>>("selected")?.filter(|v| !v.is_none()) {
        if selected.kind() == ValueKind::Seq {
            for value in selected.try_iter()? {
                select = select.selected(value);
            }
        } else {
            select = select.selected(selected);
        }
    }
    if let Some(placeholder) = kwargs.get::<Option<&str>>("placeholder")? {
        select = select.placeholder(placeholder);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&select))
}

/// `value=`, `unchecked_value=` (`none` drops the hidden input) and `checked=`.
macro_rules! apply_checkbox_options {
    ($checkbox:ident, $kwargs:ident) => {
        if let Some(value) = $kwargs.get::<Option<Value>>("value")? {
            $checkbox = $checkbox.value(button_value(&value));
        }
        if $kwargs.has("unchecked_value") {
            let unchecked: Value = $kwargs.get("unchecked_value")?;
            $checkbox = $checkbox.unchecked_value((!unchecked.is_none()).then(|| button_value(&unchecked)));
        }
        if let Some(checked) = $kwargs.get::<Option<bool>>("checked")? {
            $checkbox = $checkbox.checked(checked);
        }
    };
}

/// `cg_checkbox(name, value=, unchecked_value=, checked=, …field options)`. `unchecked_value=none`
/// drops the hidden input.
fn checkbox(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut checkbox = Checkbox::new(field_name(name)?);
    apply_field_options!(checkbox, kwargs);
    apply_checkbox_options!(checkbox, kwargs);
    kwargs.assert_all_used()?;
    Ok(safe(&checkbox))
}

/// `cg_toggle(name, color=, size=, inline=, …checkbox options)`
fn toggle(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut toggle = Toggle::new(field_name(name)?);
    apply_field_options!(toggle, kwargs);
    apply_checkbox_options!(toggle, kwargs);
    if let Some(color) = kwargs.get::<Option<&str>>("color")? {
        toggle = toggle.color(parse(color)?);
    }
    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        toggle = toggle.size(parse(size)?);
    }
    if let Some(inline) = kwargs.get::<Option<bool>>("inline")? {
        toggle = toggle.inline(inline);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&toggle))
}

/// `cg_segmented_control(name, options=, selected=, disabled_options=[], size=, block=, …field
/// options)`
fn segmented_control(name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let mut control = SegmentedControl::new(field_name(name)?);
    apply_field_options!(control, kwargs);

    let options = option_entries(&kwargs.get::<Option<Value>>("options")?.unwrap_or_default())?;
    check(!options.is_empty(), "SegmentedControl 至少需要一個 option。")?;
    for (value, label) in options {
        check(!value.is_empty(), "SegmentedControl option value 必須是非空 scalar。")?;
        control = control.option(value, content(&label));
    }
    if let Some(selected) = kwargs.get::<Option<Value>>("selected")?.filter(|v| !v.is_none()) {
        control = control.selected(selected);
    }
    if let Some(disabled) = kwargs.get::<Option<Value>>("disabled_options")? {
        control = control.disable_options(disabled.try_iter()?.collect::<Vec<_>>());
    }
    if let Some(size) = kwargs.get::<Option<&str>>("size")? {
        control = control.size(parse(size)?);
    }
    if let Some(block) = kwargs.get::<Option<bool>>("block")? {
        control = control.block(block);
    }
    kwargs.assert_all_used()?;
    Ok(safe(&control))
}

/// `{% call cg_field_set(legend, description=, columns=, disabled=, hide_legend=, key=, attrs={})
/// %}fields{% endcall %}`
fn field_set(state: &State, legend: Value, kwargs: Kwargs) -> Result<Value, Error> {
    let legend = content(&legend);
    check(
        legend.as_text().is_none_or(|text| !text.trim().is_empty()),
        "FieldSet legend 不可為空。",
    )?;
    let mut set = FieldSet::new(legend);

    if let Some(description) = kwargs.get::<Option<Value>>("description")? {
        let description = content(&description);
        check(
            description.as_text().is_none_or(|text| !text.trim().is_empty()),
            "FieldSet description 不可為空。",
        )?;
        set = set.description(description);
    }
    if let Some(columns) = kwargs.get::<Option<u8>>("columns")? {
        check((1..=4).contains(&columns), "FieldSet columns 必須介於 1 到 4。")?;
        set = set.columns(columns);
    }
    if let Some(disabled) = kwargs.get::<Option<bool>>("disabled")? {
        set = set.disabled(disabled);
    }
    if let Some(hidden) = kwargs.get::<Option<bool>>("hide_legend")? {
        set = set.hide_legend(hidden);
    }
    if let Some(key) = kwargs.get::<Option<&str>>("key")? {
        set = set.key(key);
    }
    let body = caller(state, &kwargs)?;
    check(!body.as_str().trim().is_empty(), "FieldSet 至少需要一個 Component。")?;
    let attributes = attributes(kwargs.get::<Option<Value>>("attrs")?)?;
    kwargs.assert_all_used()?;

    Ok(safe(&set.push(body).attributes(attributes)))
}

/// `{% call cg_modal(name, title=, description=, label=, variant=, static=, autofocus=,
/// close_button=, attrs={}) %}body{% endcall %}`. Open it with
/// `cg_button("…", attrs={"data-state-set": name ~ "=true"})`.
fn modal(state: &State, name: &str, kwargs: Kwargs) -> Result<Value, Error> {
    let valid = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    check(valid, &format!("Modal name 不合法 [{name}]。"))?;
    let mut modal = Modal::new(name);

    if let Some(title) = kwargs.get::<Option<Value>>("title")? {
        modal = modal.title(content(&title));
    }
    if let Some(description) = kwargs.get::<Option<&str>>("description")? {
        modal = modal.description(description);
    }
    if let Some(label) = kwargs.get::<Option<&str>>("label")? {
        modal = modal.label(label);
    }
    if let Some(variant) = kwargs.get::<Option<&str>>("variant")? {
        modal = modal.variant(parse(variant)?);
    }
    if let Some(is_static) = kwargs.get::<Option<bool>>("static")? {
        modal = modal.is_static(is_static);
    }
    if let Some(selector) = kwargs.get::<Option<&str>>("autofocus")? {
        modal = modal.autofocus(selector);
    }
    if let Some(show) = kwargs.get::<Option<bool>>("close_button")? {
        modal = modal.close_button(show);
    }
    let body = caller(state, &kwargs)?;
    if let Some(map) = kwargs.get::<Option<Value>>("attrs")? {
        let extra = attributes(Some(map))?;
        modal = modal.attributes(extra);
    }
    kwargs.assert_all_used()?;

    let modal = modal.push(body);
    modal.validate().map_err(invalid)?;
    Ok(safe(&modal))
}

/// The body of a `{% call %}` block, as trusted markup (it was rendered with auto-escaping).
fn caller(state: &State, kwargs: &Kwargs) -> Result<laravel::view::Html, Error> {
    let Some(caller) = kwargs.get::<Option<Value>>("caller")? else {
        return Ok(laravel::view::Html::raw(String::new()));
    };
    let body = caller.call(state, &[])?;
    Ok(laravel::view::Html::raw(body.to_string()))
}

fn check(condition: bool, message: &str) -> Result<(), Error> {
    if condition {
        Ok(())
    } else {
        Err(invalid(message.to_owned()))
    }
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
