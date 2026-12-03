//! Row grouping (PHP `Table\Grouping\Group`): rows of one group sit together under a title row
//! with a count, followed by a subtotal row.

use std::sync::Arc;

use serde_json::Value;

use super::column::{data_get, stringify};
use super::state::SortDirection;

type KeyFn = Arc<dyn Fn(&Value) -> String + Send + Sync>;
type TitleFn = Arc<dyn Fn(&str, &Value) -> String + Send + Sync>;

/// ```
/// use cg_component::table::Group;
///
/// let by_status = Group::new("status", "狀態");
/// let by_region = Group::new("region", "地區").collapsible(true, false);
/// ```
#[derive(Clone)]
pub struct Group {
    attribute: String,
    label: String,
    key_resolver: Option<KeyFn>,
    title_resolver: Option<TitleFn>,
    order_direction: Option<SortDirection>,
    collapsible: bool,
    collapsed: bool,
    summaries: bool,
}

impl std::fmt::Debug for Group {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Group")
            .field("attribute", &self.attribute)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Group {
    /// # Panics
    ///
    /// Panics when the attribute isn't a valid (dotted) field name.
    #[must_use]
    pub fn new(attribute: &str, label: &str) -> Self {
        let mut chars = attribute.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        assert!(valid, "Group attribute 不合法 [{attribute}]。");
        Self {
            attribute: attribute.to_owned(),
            label: label.to_owned(),
            key_resolver: None,
            title_resolver: None,
            order_direction: Some(SortDirection::Asc),
            collapsible: false,
            collapsed: false,
            summaries: true,
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.attribute
    }

    #[must_use]
    pub fn get_label(&self) -> &str {
        &self.label
    }

    /// Groups by a computed key instead of the attribute (for example a date's day).
    #[must_use]
    pub fn key_using(mut self, resolver: impl Fn(&Value) -> String + Send + Sync + 'static) -> Self {
        self.key_resolver = Some(Arc::new(resolver));
        self
    }

    /// The group title from its key and first record.
    #[must_use]
    pub fn title_using(mut self, resolver: impl Fn(&str, &Value) -> String + Send + Sync + 'static) -> Self {
        self.title_resolver = Some(Arc::new(resolver));
        self
    }

    /// `None` keeps the source order (when the records already come grouped).
    #[must_use]
    pub const fn order_direction(mut self, direction: Option<SortDirection>) -> Self {
        self.order_direction = direction;
        self
    }

    #[must_use]
    pub const fn collapsible(mut self, collapsible: bool, collapsed: bool) -> Self {
        self.collapsible = collapsible;
        self.collapsed = collapsible && collapsed;
        self
    }

    /// Whether each group ends with a subtotal row (of its rows on this page).
    #[must_use]
    pub const fn summaries(mut self, enabled: bool) -> Self {
        self.summaries = enabled;
        self
    }

    pub(crate) const fn get_order_direction(&self) -> Option<SortDirection> {
        self.order_direction
    }

    pub(crate) const fn is_collapsible(&self) -> bool {
        self.collapsible
    }

    pub(crate) const fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    pub(crate) const fn has_summaries(&self) -> bool {
        self.summaries
    }

    pub(crate) fn key(&self, record: &Value) -> String {
        match &self.key_resolver {
            Some(resolver) => resolver(record),
            None => match data_get(record, &self.attribute) {
                Value::Null => String::new(),
                Value::Bool(b) => if b { "1" } else { "0" }.to_owned(),
                value @ (Value::Number(_) | Value::String(_)) => stringify(&value),
                _ => panic!("Group [{}] 的分組值必須是 scalar。", self.attribute),
            },
        }
    }

    pub(crate) fn title(&self, key: &str, record: &Value) -> String {
        match &self.title_resolver {
            Some(resolver) => resolver(key, record),
            None if key.is_empty() => "（未分組）".to_owned(),
            None => key.to_owned(),
        }
    }
}
