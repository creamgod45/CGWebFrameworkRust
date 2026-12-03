//! PHP `Table\TableState`: search, sort, filters, page size, toggled columns, column order and
//! grouping, read only from the query string so every state has a real URL.

use crate::query::{QueryValue, php_int_key};

pub const MAX_SEARCH_LENGTH: usize = 200;

/// The group value meaning "the user chose no grouping".
pub const NO_GROUP: &str = "-";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "asc" => Some(Self::Asc),
            "desc" => Some(Self::Desc),
            _ => None,
        }
    }
}

/// Only the shape is cleaned here (types, lengths, asc/desc). Whether a column is sortable or a
/// filter value is an option, the Table checks against its declarations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableState {
    pub search: Option<String>,
    pub sort_column: Option<String>,
    pub sort_direction: Option<SortDirection>,
    pub filters: QueryValue,
    pub per_page: Option<u32>,
    /// `None`: no column choice was submitted, use the defaults.
    pub columns: Option<Vec<String>>,
    /// The user's column order; `None` keeps the declared order.
    pub order: Option<Vec<String>>,
    /// [`NO_GROUP`] when the user chose no grouping; `None` uses the default.
    pub group: Option<String>,
}

fn text(value: Option<&QueryValue>) -> Option<String> {
    let text = value?.as_text()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

impl TableState {
    /// From the table's query array (PHP `fromArray`).
    #[must_use]
    pub fn from_query(input: &QueryValue) -> Self {
        let search = text(input.get("search")).map(|search| search.chars().take(MAX_SEARCH_LENGTH).collect());
        let sort = text(input.get("sort"));
        let direction = text(input.get("direction")).and_then(|d| SortDirection::parse(&d));
        let per_page = input
            .get("per_page")
            .and_then(QueryValue::as_text)
            .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|text| text.parse().ok());

        let filters = match input.get("filters") {
            Some(QueryValue::Map(entries)) => QueryValue::Map(
                entries
                    .iter()
                    .filter(|(key, _)| php_int_key(key).is_none())
                    .cloned()
                    .collect(),
            ),
            _ => QueryValue::default(),
        };

        // 表單永遠帶一個空字串哨兵，讓「全部取消勾選」與「沒送出」可以區分。
        let columns = match input.get("columns") {
            Some(QueryValue::Map(entries)) => Some(
                entries
                    .iter()
                    .filter_map(|(_, value)| value.as_text().filter(|t| !t.is_empty()).map(str::to_owned))
                    .collect(),
            ),
            _ => None,
        };

        let order = match input.get("order") {
            Some(QueryValue::Map(entries)) => {
                let mut order: Vec<String> = Vec::new();
                for key in entries.iter().filter_map(|(_, value)| value.as_text()) {
                    if valid_key(key) && !order.iter().any(|existing| existing == key) {
                        order.push(key.to_owned());
                    }
                }
                (!order.is_empty()).then_some(order)
            }
            _ => None,
        };

        Self {
            sort_direction: sort.as_ref().map(|_| direction.unwrap_or(SortDirection::Asc)),
            search,
            sort_column: sort,
            filters,
            per_page,
            columns,
            order,
            group: text(input.get("group")),
        }
    }

    #[must_use]
    pub fn filter(&self, name: &str) -> Option<&QueryValue> {
        self.filters.get(name)
    }

    /// Back to a query array (without the identifier wrapper). Empty values are left out.
    #[must_use]
    pub fn to_query(&self) -> QueryValue {
        let mut query = QueryValue::default();
        if let Some(search) = &self.search {
            query.insert("search".into(), search.clone().into());
        }
        if let Some(sort) = &self.sort_column {
            query.insert("sort".into(), sort.clone().into());
            if let Some(direction) = self.sort_direction {
                query.insert("direction".into(), direction.as_str().into());
            }
        }
        if !self.filters.entries().is_empty() {
            query.insert("filters".into(), self.filters.clone());
        }
        if let Some(per_page) = self.per_page {
            query.insert("per_page".into(), per_page.to_string().into());
        }
        if let Some(columns) = &self.columns {
            query.insert(
                "columns".into(),
                QueryValue::list(std::iter::once(String::new()).chain(columns.iter().cloned())),
            );
        }
        if let Some(order) = &self.order {
            query.insert("order".into(), QueryValue::list(order.iter().cloned()));
        }
        if let Some(group) = &self.group {
            query.insert("group".into(), group.clone().into());
        }
        query
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::parse_str;

    #[test]
    fn reads_and_writes_like_php() {
        let state = TableState::from_query(&parse_str(
            "search=%20hi%20&sort=price&direction=sideways&per_page=16&filters[status][]=a&filters[0]=x&columns[]=&columns[]=region&order[]=amount&order[]=bad%20key&order[]=amount&group=region",
        ));
        assert_eq!(state.search.as_deref(), Some("hi"));
        assert_eq!(state.sort_direction, Some(SortDirection::Asc));
        assert_eq!(state.per_page, Some(16));
        assert_eq!(state.filters.entries().len(), 1);
        assert_eq!(state.columns, Some(vec!["region".to_owned()]));
        assert_eq!(state.order, Some(vec!["amount".to_owned()]));
        assert_eq!(
            crate::query::build_query(&state.to_query()),
            "search=hi&sort=price&direction=asc&filters%5Bstatus%5D%5B0%5D=a&per_page=16&columns%5B0%5D=&columns%5B1%5D=region&order%5B0%5D=amount&group=region"
        );
    }
}
