//! A data table, rendering like the PHP `Table/TableView.blade.php`.
//!
//! With only records it's a plain table. Add searchable or sortable columns, filters,
//! pagination, groups and summaries, and the table reads its state from the query string (so
//! every state has a real URL and works without JavaScript) and applies it to the records:
//!
//! ```
//! use cg_component::table::{Column, Filter, Table, TableRequest};
//! use cg_component::Component;
//! use serde_json::json;
//!
//! let html = Table::new([
//!     Column::new("number", "單號").searchable().sortable().into(),
//!     Column::new("status", "狀態").into(),
//! ])
//! .records(vec![json!({"number": "SO-1", "status": "paid"}), json!({"number": "SO-2", "status": "open"})])
//! .row_key("number")
//! .filters([Filter::select("status", "狀態").options([("paid", "已付款"), ("open", "未付款")])])
//! .paginate(10, &[])
//! .request(TableRequest::parse("https://shop.test/orders?filters[status]=paid"))
//! .render();
//!
//! assert!(html.as_str().contains(r#"data-row-key="SO-1""#));
//! assert!(!html.as_str().contains(r#"data-row-key="SO-2""#));
//! ```
//!
//! A table is a plain value: build, configure and render it any number of times. Each render
//! resolves afresh, so several tables on one page (separated by
//! [`query_string_identifier`](Table::query_string_identifier)) never affect each other.

mod column;
mod dates;
mod filter;
mod formula;
mod group;
mod layout;
mod state;
mod summary;

use std::cmp::Ordering;
use std::sync::Arc;

use serde_json::{Map, Value};

use self::column::ColumnSet;
pub use self::column::{Column, ColumnGroup, ColumnNode, RowKey, data_get, stringify};
pub use self::dates::{DateSegment, RelativePeriod};
pub use self::filter::{Filter, FilterValue};
pub use self::formula::{Expression, FormulaError, Val};
pub use self::group::Group;
pub use self::state::{MAX_SEARCH_LENGTH, NO_GROUP, SortDirection, TableState};
pub use self::summary::Summarizer;
use self::summary::SummaryScope;
use crate::html::{Content, xxh128};
use crate::node::{NodeParts, node_builders};
use crate::options::{Breakpoint, FiltersLayout, MaxHeight, PaginationMode};
use crate::pagination::{Pagination, Paginator, valid_method};
use crate::query::{QueryValue, build_query, parse_str};
use crate::{Component, safe_url};

/// The page a table renders on: its URL (without the query) and its query string, which holds
/// the table state. Linker and render fragments rebuild it from the page they were called for.
#[derive(Clone, Debug, Default)]
pub struct TableRequest {
    url: String,
    query: QueryValue,
}

impl TableRequest {
    #[must_use]
    pub fn new(url: &str, query: QueryValue) -> Self {
        let url = url.split('?').next().unwrap_or_default();
        Self {
            url: trim_url(url),
            query,
        }
    }

    /// From a full URL, such as the request's: `https://shop.test/orders?orders[search]=x`.
    #[must_use]
    pub fn parse(url: &str) -> Self {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let query = query.split('#').next().unwrap_or_default();
        Self::new(path, parse_str(query))
    }

    /// `url` plus a raw query string (PHP `Request::create($url, 'GET', parse_str($query))`).
    #[must_use]
    pub fn with_query_string(url: &str, query: &str) -> Self {
        Self::new(url, parse_str(query))
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    #[must_use]
    pub const fn query(&self) -> &QueryValue {
        &self.query
    }
}

/// Laravel `Request::url()`: without the query, and without a trailing slash.
fn trim_url(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    }
}

type ModifyFn = Arc<dyn Fn(Vec<Value>, &TableState) -> Vec<Value> + Send + Sync>;
type KeyFn = Arc<dyn Fn(&Value, usize) -> RowKey + Send + Sync>;
type DetailFn = Arc<dyn Fn(&Value) -> Option<Content> + Send + Sync>;
type TitleFn = Arc<dyn Fn(&Value) -> Content + Send + Sync>;
type PaginationFn = Arc<dyn Fn(Paginator) -> Pagination + Send + Sync>;

#[derive(Clone)]
enum Records {
    /// Searched, filtered, sorted and paginated by the table.
    List(Vec<Value>),
    /// Already paginated by the caller: shown as is (PHP `PaginatorSource`).
    Page(Vec<Value>, Paginator),
}

#[derive(Clone)]
enum RowKeyChoice {
    Attribute(String),
    Using(KeyFn),
}

#[derive(Clone)]
enum RecordTitle {
    Attribute(String),
    Using(TitleFn),
}

#[derive(Clone)]
enum PaginationChoice {
    Fixed(Box<Pagination>),
    Using(PaginationFn),
}

/// A data table. See the [module docs](self).
#[derive(Clone)]
pub struct Table {
    columns: Vec<ColumnNode>,
    records: Records,
    row_key: Option<RowKeyChoice>,
    caption: Option<Content>,
    accessible_label: String,
    empty_state: Content,
    striped: bool,
    hoverable: bool,
    compact: bool,
    pagination: Option<PaginationChoice>,
    filters: Vec<Filter>,
    filters_layout: FiltersLayout,
    default_sort: Option<(String, SortDirection)>,
    per_page: Option<u32>,
    per_page_options: Vec<u32>,
    pagination_mode: PaginationMode,
    identifier: Option<String>,
    state: Option<TableState>,
    detail: Option<DetailFn>,
    detail_label: String,
    search_placeholder: String,
    request: TableRequest,
    groups: Vec<Group>,
    default_group: Option<String>,
    sticky_header: bool,
    sticky_footer: bool,
    max_height: Option<MaxHeight>,
    stack_on: Option<Breakpoint>,
    transposed: bool,
    record_title: Option<RecordTitle>,
    reorderable_columns: bool,
    linker_navigation: Option<(String, Map<String, Value>)>,
    record_reorder: Option<(String, String, Map<String, Value>)>,
    modifiers: Vec<ModifyFn>,
    summary_labels: (String, String),
    seed: String,
    node: NodeParts,
}

node_builders!(Table, node);

/// One record of a render.
#[derive(Clone, Debug)]
pub struct Row {
    pub record: Value,
    pub key: RowKey,
    pub index: usize,
    pub group: Option<String>,
}

/// A summary's label, value and HTML (`None` shows `—`).
#[derive(Clone, Debug)]
pub struct SummaryEntry {
    pub label: String,
    pub value: Val,
    pub html: Option<String>,
}

type Summaries = Vec<(String, Vec<SummaryEntry>)>;

/// What [`Table::resolve`] computed: this page's rows with search, filters, sort, pagination and
/// summaries applied. Independent of the HTML, for exports and tests.
pub struct TableResult<'t> {
    pub state: TableState,
    tree: Vec<&'t ColumnNode>,
    all_columns: Vec<&'t Column>,
    table_columns: Vec<&'t Column>,
    detail_columns: Vec<&'t Column>,
    shown_toggleable: Vec<String>,
    columns: ColumnSet<'t>,
    filters: Vec<&'t Filter>,
    filter_values: Vec<Option<FilterValue>>,
    filter_inputs: Vec<Option<QueryValue>>,
    filter_errors: Vec<Vec<String>>,
    pub searchable: bool,
    pub rows: Vec<Row>,
    pub paginator: Option<Paginator>,
    pub per_page: Option<u32>,
    pub sort_column: Option<String>,
    pub sort_direction: SortDirection,
    group: Option<&'t Group>,
    groups: Vec<(String, String, usize)>,
    summaries: [Summaries; 2],
    group_summaries: Vec<(String, Summaries)>,
    /// Whether the table searched, filtered, sorted and paginated the records itself.
    pub managed: bool,
}

impl TableResult<'_> {
    /// This page's records.
    #[must_use]
    pub fn records(&self) -> Vec<&Value> {
        self.rows.iter().map(|row| &row.record).collect()
    }

    /// A row's unformatted state for a column (formulas included).
    ///
    /// # Errors
    ///
    /// The formula error, if any.
    pub fn state(&self, row: &Row, column: &str) -> Result<Value, FormulaError> {
        self.columns.resolve(column, &row.record)
    }
}

impl Table {
    #[must_use]
    pub fn new(columns: impl IntoIterator<Item = ColumnNode>) -> Self {
        Self {
            columns: columns.into_iter().collect(),
            records: Records::List(Vec::new()),
            row_key: None,
            caption: None,
            accessible_label: "資料表".to_owned(),
            empty_state: Content::from("沒有資料"),
            striped: false,
            hoverable: true,
            compact: false,
            pagination: None,
            filters: Vec::new(),
            filters_layout: FiltersLayout::Dropdown,
            default_sort: None,
            per_page: None,
            per_page_options: Vec::new(),
            pagination_mode: PaginationMode::Length,
            identifier: None,
            state: None,
            detail: None,
            detail_label: "詳細資料".to_owned(),
            search_placeholder: "搜尋".to_owned(),
            request: TableRequest::new("/", QueryValue::default()),
            groups: Vec::new(),
            default_group: None,
            sticky_header: false,
            sticky_footer: false,
            max_height: None,
            stack_on: None,
            transposed: false,
            record_title: None,
            reorderable_columns: false,
            linker_navigation: None,
            record_reorder: None,
            modifiers: Vec::new(),
            summary_labels: ("本頁小計".to_owned(), "總計".to_owned()),
            seed: format!("instance-{}", crate::html::next_instance()),
            node: NodeParts::default(),
        }
    }

    // ---- columns and records ----

    #[must_use]
    pub fn columns(mut self, columns: impl IntoIterator<Item = ColumnNode>) -> Self {
        self.columns = columns.into_iter().collect();
        self
    }

    #[must_use]
    pub fn push_column(mut self, column: impl Into<ColumnNode>) -> Self {
        self.columns.push(column.into());
        self
    }

    /// Records the table searches, filters, sorts and paginates in memory. Any `Serialize`
    /// value works through `serde_json::to_value`.
    #[must_use]
    pub fn records(mut self, records: impl IntoIterator<Item = Value>) -> Self {
        self.records = Records::List(records.into_iter().collect());
        self
    }

    /// Serializes models or other structs into records.
    ///
    /// # Panics
    ///
    /// Panics when a record doesn't serialize.
    #[must_use]
    pub fn records_from<T: serde::Serialize>(self, records: impl IntoIterator<Item = T>) -> Self {
        self.records(
            records
                .into_iter()
                .map(|record| serde_json::to_value(record).expect("Table record 無法序列化")),
        )
    }

    /// One page the caller already queried: shown as is, with page navigation. The table can't
    /// search, filter or sort a single page.
    #[must_use]
    pub fn paginated(mut self, records: impl IntoIterator<Item = Value>, paginator: Paginator) -> Self {
        self.records = Records::Page(records.into_iter().collect(), paginator);
        self
    }

    /// The row key: a record attribute (default: the position).
    #[must_use]
    pub fn row_key(mut self, attribute: &str) -> Self {
        self.row_key = Some(RowKeyChoice::Attribute(attribute.to_owned()));
        self
    }

    #[must_use]
    pub fn row_key_using(mut self, key: impl Fn(&Value, usize) -> RowKey + Send + Sync + 'static) -> Self {
        self.row_key = Some(RowKeyChoice::Using(Arc::new(key)));
        self
    }

    /// Changes the records before search, filters and sort (PHP `modifyQueryUsing`).
    #[must_use]
    pub fn modify_records_using(
        mut self,
        modifier: impl Fn(Vec<Value>, &TableState) -> Vec<Value> + Send + Sync + 'static,
    ) -> Self {
        self.modifiers.push(Arc::new(modifier));
        self
    }

    // ---- presentation ----

    #[must_use]
    pub fn caption(mut self, caption: impl Into<Content>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    /// # Panics
    ///
    /// Panics on an empty label.
    #[must_use]
    pub fn label(mut self, label: &str) -> Self {
        assert!(!label.trim().is_empty(), "Table accessible label 不可為空。");
        self.accessible_label = label.to_owned();
        self
    }

    #[must_use]
    pub fn empty_state(mut self, content: impl Into<Content>) -> Self {
        self.empty_state = content.into();
        self
    }

    #[must_use]
    pub const fn striped(mut self) -> Self {
        self.striped = true;
        self
    }

    #[must_use]
    pub const fn hoverable(mut self, hoverable: bool) -> Self {
        self.hoverable = hoverable;
        self
    }

    #[must_use]
    pub const fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    #[must_use]
    pub const fn sticky_header(mut self) -> Self {
        self.sticky_header = true;
        self
    }

    #[must_use]
    pub const fn sticky_footer(mut self) -> Self {
        self.sticky_footer = true;
        self
    }

    #[must_use]
    pub const fn max_height(mut self, height: Option<MaxHeight>) -> Self {
        self.max_height = height;
        self
    }

    /// Below this container width each row stacks as `label: value` cards (no JavaScript).
    #[must_use]
    pub const fn stack_on(mut self, breakpoint: Option<Breakpoint>) -> Self {
        self.stack_on = breakpoint;
        self
    }

    /// Columns become rows and records columns (comparison tables). Not with groups, detail or
    /// record reordering.
    #[must_use]
    pub const fn transpose(mut self) -> Self {
        self.transposed = true;
        self
    }

    /// Transposed tables: each record column's title, a record attribute or column key.
    #[must_use]
    pub fn record_title(mut self, attribute: &str) -> Self {
        self.record_title = Some(RecordTitle::Attribute(attribute.to_owned()));
        self
    }

    #[must_use]
    pub fn record_title_using(mut self, title: impl Fn(&Value) -> Content + Send + Sync + 'static) -> Self {
        self.record_title = Some(RecordTitle::Using(Arc::new(title)));
        self
    }

    /// Expandable content per row (after the collapsible columns).
    #[must_use]
    pub fn detail(mut self, content: impl Fn(&Value) -> Option<Content> + Send + Sync + 'static, label: &str) -> Self {
        self.detail = Some(Arc::new(content));
        self.detail_label = label.to_owned();
        self
    }

    /// The `page` and `all` summary row labels (default 本頁小計 and 總計).
    #[must_use]
    pub fn summary_labels(mut self, page: &str, all: &str) -> Self {
        self.summary_labels = (page.to_owned(), all.to_owned());
        self
    }

    // ---- query state ----

    #[must_use]
    pub fn filters(mut self, filters: impl IntoIterator<Item = Filter>) -> Self {
        self.filters = filters.into_iter().collect();
        self
    }

    #[must_use]
    pub const fn filters_layout(mut self, layout: FiltersLayout) -> Self {
        self.filters_layout = layout;
        self
    }

    #[must_use]
    pub fn search_placeholder(mut self, placeholder: &str) -> Self {
        self.search_placeholder = placeholder.to_owned();
        self
    }

    #[must_use]
    pub fn default_sort(mut self, column: &str, direction: SortDirection) -> Self {
        self.default_sort = Some((column.to_owned(), direction));
        self
    }

    /// Groups the user can choose from (not applied until chosen or [`default_group`]).
    ///
    /// [`default_group`]: Self::default_group
    #[must_use]
    pub fn groups(mut self, groups: impl IntoIterator<Item = Group>) -> Self {
        self.groups = groups.into_iter().collect();
        self
    }

    /// Groups by this group by default.
    #[must_use]
    pub fn group_by(mut self, group: Group) -> Self {
        let name = group.name().to_owned();
        self.groups.retain(|g| g.name() != name);
        self.groups.insert(0, group);
        self.default_group = Some(name);
        self
    }

    #[must_use]
    pub fn default_group(mut self, group: Option<&str>) -> Self {
        self.default_group = group.map(str::to_owned);
        self
    }

    /// Paginates `per_page` records per page; `options` are the page sizes the user may pick.
    ///
    /// # Panics
    ///
    /// Panics outside 1–500, or when `options` doesn't include `per_page`.
    #[must_use]
    pub fn paginate(mut self, per_page: u32, options: &[u32]) -> Self {
        assert!((1..=500).contains(&per_page), "Table 每頁筆數必須介於 1 到 500。");
        let mut unique: Vec<u32> = Vec::new();
        for option in options {
            assert!((1..=500).contains(option), "Table 每頁筆數必須介於 1 到 500。");
            if !unique.contains(option) {
                unique.push(*option);
            }
        }
        assert!(
            unique.is_empty() || unique.contains(&per_page),
            "Table paginate 預設筆數必須包含在 options 中。"
        );
        self.per_page = Some(per_page);
        self.per_page_options = unique;
        self
    }

    #[must_use]
    pub const fn pagination_mode(mut self, mode: PaginationMode) -> Self {
        self.pagination_mode = mode;
        self
    }

    /// Separates several tables' query strings: `orders[search]`, `orders_page`.
    ///
    /// # Panics
    ///
    /// Panics outside `^[A-Za-z][A-Za-z0-9_]*$`.
    #[must_use]
    pub fn query_string_identifier(mut self, identifier: &str) -> Self {
        let mut chars = identifier.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        assert!(valid, "Table queryStringIdentifier 不合法 [{identifier}]。");
        self.identifier = Some(identifier.to_owned());
        self
    }

    /// A fixed state instead of the request's query string.
    #[must_use]
    pub fn state(mut self, state: TableState) -> Self {
        self.state = Some(state);
        self
    }

    /// The page the table renders on (its URL and query string).
    #[must_use]
    pub fn request(mut self, request: TableRequest) -> Self {
        self.request = request;
        self
    }

    /// A page navigation of your own; [`pagination_using`](Self::pagination_using) customises the
    /// table's.
    #[must_use]
    pub fn pagination(mut self, pagination: Pagination) -> Self {
        self.pagination = Some(PaginationChoice::Fixed(Box::new(pagination)));
        self
    }

    #[must_use]
    pub fn pagination_using(mut self, pagination: impl Fn(Paginator) -> Pagination + Send + Sync + 'static) -> Self {
        self.pagination = Some(PaginationChoice::Using(Arc::new(pagination)));
        self
    }

    // ---- interaction ----

    /// Users drag headings (or use the column menu) to reorder columns; the order goes in the URL.
    #[must_use]
    pub const fn reorderable_columns(mut self) -> Self {
        self.reorderable_columns = true;
        self
    }

    /// Search, filters, sort, pagination and column changes call a Linker method with
    /// `{query: "…target state…"}` plus `extra` instead of navigating. Links keep real URLs, so
    /// new tabs and no-JavaScript still work.
    ///
    /// # Panics
    ///
    /// Panics on an invalid method name, or `extra` with a `query` key.
    #[must_use]
    pub fn linker_navigation(mut self, method: &str, extra: Map<String, Value>) -> Self {
        let mut chars = method.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        assert!(valid, "Table linkerNavigation() 的方法名稱不合法 [{method}]。");
        assert!(
            !extra.contains_key("query"),
            "Table linkerNavigation() 的 extra 不能包含 query：它由前端填入目標狀態。"
        );
        self.linker_navigation = Some((method.to_owned(), extra));
        self
    }

    /// Users drag rows to reorder them; dropping calls the Linker method with
    /// `{order: [keys…], offset, column}` plus `extra`. Sorts by `column` by default.
    ///
    /// # Panics
    ///
    /// Panics on an invalid column or method name.
    #[must_use]
    pub fn reorderable(mut self, column: &str, method: &str, extra: Map<String, Value>) -> Self {
        let mut chars = column.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        assert!(valid, "Table reorderable column 不合法 [{column}]。");
        assert!(valid_method(method), "@linkerBind 第 0 組的 call 不合法：{method}");
        self.record_reorder = Some((column.to_owned(), method.to_owned(), extra));
        if self.default_sort.is_none() {
            self.default_sort = Some((column.to_owned(), SortDirection::Asc));
        }
        self
    }

    // ---- state and URLs ----

    /// The state: the fixed one, or the request's query string.
    #[must_use]
    pub fn get_state(&self) -> TableState {
        if let Some(state) = &self.state {
            return state.clone();
        }
        let input = match &self.identifier {
            None => self.request.query.clone(),
            Some(identifier) => match self.request.query.get(identifier) {
                Some(map @ QueryValue::Map(_)) => map.clone(),
                _ => QueryValue::default(),
            },
        };
        TableState::from_query(&input)
    }

    #[must_use]
    pub fn page_name(&self) -> String {
        let base = if self.pagination_mode == PaginationMode::Cursor {
            "cursor"
        } else {
            "page"
        };
        match &self.identifier {
            None => base.to_owned(),
            Some(identifier) => format!("{identifier}_{base}"),
        }
    }

    /// An input name for a table parameter: `filters[status]`, or `orders[filters][status]`.
    #[must_use]
    pub fn param_name(&self, segments: &[&str]) -> String {
        let (mut name, rest) = match &self.identifier {
            Some(identifier) => (identifier.clone(), segments),
            None => (
                segments.first().copied().unwrap_or_default().to_owned(),
                segments.get(1..).unwrap_or_default(),
            ),
        };
        for segment in rest {
            name.push('[');
            name.push_str(segment);
            name.push(']');
        }
        name
    }

    /// The page URL for a state, keeping other query parameters (such as another table's).
    ///
    /// # Panics
    ///
    /// Panics when the URL isn't safe.
    #[must_use]
    pub fn url_for(&self, state: &TableState, keep_page: bool) -> String {
        let page_name = self.page_name();
        let without: &[&str] = if keep_page { &[] } else { &[page_name.as_str()] };
        let query = self
            .foreign_query(without)
            .merge(&self.wrap_table_query(state.to_query()));
        let url = if query.entries().is_empty() {
            self.request.url.clone()
        } else {
            format!("{}?{}", self.request.url, build_query(&query))
        };
        assert!(safe_url::http(&url), "Table 產生了不安全的 URL。");
        url
    }

    fn foreign_query(&self, without: &[&str]) -> QueryValue {
        let own: Vec<&str> = match &self.identifier {
            None => vec![
                "search",
                "sort",
                "direction",
                "filters",
                "per_page",
                "columns",
                "order",
                "group",
            ],
            Some(identifier) => vec![identifier.as_str()],
        };
        let except: Vec<&str> = own.into_iter().chain(without.iter().copied()).collect();
        self.request.query.except(&except)
    }

    fn wrap_table_query(&self, query: QueryValue) -> QueryValue {
        if query.entries().is_empty() {
            return QueryValue::default();
        }
        match &self.identifier {
            None => query,
            Some(identifier) => [(identifier.clone(), query)].into_iter().collect(),
        }
    }

    pub(crate) fn table_id(&self) -> String {
        let seed = self
            .identifier
            .clone()
            .or_else(|| self.node.key.clone())
            .unwrap_or_else(|| self.seed.clone());
        format!("cg-table-{}", &xxh128(&seed)[..10])
    }

    // ---- resolving ----

    /// Applies the state to the records and computes this page and its summaries.
    ///
    /// # Panics
    ///
    /// Panics without a visible column, on a duplicate row key, or on a transposed table with
    /// groups, detail or record reordering, as PHP throws.
    #[must_use]
    pub fn resolve(&self) -> TableResult<'_> {
        let state = self.get_state();
        let nodes: Vec<&ColumnNode> = self.columns.iter().filter(|node| node.is_visible()).collect();
        let all_columns: Vec<&Column> = nodes.iter().flat_map(|node| node.leaves()).collect();
        let columns = ColumnSet::new(all_columns.clone());
        let shown = shown_toggleable(&all_columns, &state);
        let tree = self.order_tree(&nodes, &state, &shown);
        let active: Vec<&Column> = tree
            .iter()
            .flat_map(|node| active_leaves(node, &shown, &state))
            .collect();
        let table_columns: Vec<&Column> = if self.transposed {
            active.clone()
        } else {
            active.iter().copied().filter(|c| !c.is_collapsible()).collect()
        };
        let detail_columns: Vec<&Column> = if self.transposed {
            Vec::new()
        } else {
            active.iter().copied().filter(|c| c.is_collapsible()).collect()
        };
        assert!(!table_columns.is_empty(), "Table 至少需要一個可見的 Column。");

        let group = self.resolve_group(&state);
        assert!(
            !(self.transposed && (group.is_some() || self.detail.is_some() || self.record_reorder.is_some())),
            "轉置表格不支援 groups()、detail() 與 reorderable()。"
        );

        // 記憶體資料源保留原本的位置當作預設 row key（PHP Collection 篩選、排序、分頁都保留 key）。
        let (records, page, managed) = match &self.records {
            Records::List(records) => (records.clone(), None, true),
            Records::Page(records, paginator) => (records.clone(), Some(paginator.clone()), false),
        };
        let mut records = records;
        if managed {
            for modifier in &self.modifiers {
                records = modifier(records, &state);
            }
        }
        let mut records: Vec<(usize, Value)> = records.into_iter().enumerate().collect();

        let filters: Vec<&Filter> = self.filters.iter().filter(|filter| filter.visible).collect();
        let submitted = !state.filters.entries().is_empty();
        let mut filter_values = Vec::new();
        let mut filter_inputs = Vec::new();
        let mut filter_errors = Vec::new();
        for filter in &filters {
            let raw = if submitted {
                state.filter(filter.name()).cloned()
            } else {
                filter.get_default().cloned()
            };
            let errors = filter.validate(raw.as_ref());
            let value = if errors.is_empty() {
                filter.parse(raw.as_ref())
            } else {
                None
            };
            if managed && let Some(value) = &value {
                records.retain(|(_, record)| filter.matches(record, value));
            }
            filter_inputs.push(raw);
            filter_values.push(value);
            filter_errors.push(errors);
        }

        let search_columns: Vec<&Column> = all_columns.iter().copied().filter(|c| c.is_searchable()).collect();
        if managed
            && let Some(search) = &state.search
            && !search_columns.is_empty()
        {
            let needle = search.to_lowercase();
            records.retain(|(_, record)| {
                search_columns.iter().any(|column| {
                    column
                        .search_values(record, &columns)
                        .iter()
                        .any(|value| search_text(value).to_lowercase().contains(&needle))
                })
            });
        }

        let (sort_column, sort_direction) = self.resolve_sort(&all_columns, &state);
        if managed {
            if let Some(key) = &sort_column {
                let column = columns.get(key).filter(|c| c.is_managed_sortable());
                let mut keyed: Vec<(Value, (usize, Value))> = records
                    .into_iter()
                    .map(|entry| {
                        let value = match column {
                            Some(column) => column.sort_value(&entry.1, &columns),
                            None => data_get(&entry.1, key),
                        };
                        (sortable(&value), entry)
                    })
                    .collect();
                keyed.sort_by(|a, b| directed(php_compare(&a.0, &b.0), sort_direction));
                records = keyed.into_iter().map(|(_, record)| record).collect();
            }
            // 分組排序最後套用：穩定排序讓使用者的排序成為組內排序。
            if let Some(group) = group
                && let Some(direction) = group.get_order_direction()
            {
                let mut keyed: Vec<(Value, (usize, Value))> = records
                    .into_iter()
                    .map(|entry| (sortable(&data_get(&entry.1, group.name())), entry))
                    .collect();
                keyed.sort_by(|a, b| directed(php_compare(&a.0, &b.0), direction));
                records = keyed.into_iter().map(|(_, record)| record).collect();
            }
        }

        let per_page = self.per_page.map(|default| {
            state
                .per_page
                .filter(|chosen| self.per_page_options.contains(chosen))
                .unwrap_or(default)
        });

        let wants_all = table_columns
            .iter()
            .any(|c| c.summarizers.iter().any(|s| s.scope() == SummaryScope::All));
        let all_rows = (managed && wants_all).then(|| self.rows_from(&records, None));

        let paginator = match (page, per_page) {
            (Some(paginator), _) => Some(paginator),
            (None, Some(per_page)) => {
                let raw = self.request.query.get(&self.page_name()).and_then(QueryValue::as_text);
                let number = raw.and_then(|r| r.parse::<u64>().ok()).filter(|n| *n >= 1).unwrap_or(1);
                let per = u64::from(per_page);
                let offset = usize::try_from((number - 1) * per).unwrap_or(usize::MAX);
                let paginator = if self.pagination_mode == PaginationMode::Length {
                    let total = records.len();
                    let page: Vec<(usize, Value)> =
                        records.iter().skip(offset).take(per_page as usize).cloned().collect();
                    let count = page.len();
                    records = page;
                    Paginator::length_aware(total as u64, per, number, count)
                } else {
                    let page: Vec<(usize, Value)> = records
                        .iter()
                        .skip(offset)
                        .take(per_page as usize + 1)
                        .cloned()
                        .collect();
                    let fetched = page.len();
                    records = page.into_iter().take(per_page as usize).collect();
                    Paginator::simple(per, number, fetched)
                };
                Some(
                    paginator
                        .path(self.request.url.clone())
                        .page_name(self.page_name())
                        .appends(&self.pagination_query(&state)),
                )
            }
            (None, None) => None,
        };

        let rows = self.rows_from(&records, group);
        let mut groups: Vec<(String, String, usize)> = Vec::new();
        for row in &rows {
            let Some(key) = &row.group else { continue };
            match groups.iter_mut().find(|(k, _, _)| k == key) {
                Some(entry) => entry.2 += 1,
                None => {
                    let title = group.map(|g| g.title(key, &row.record)).unwrap_or_default();
                    groups.push((key.clone(), title, 1));
                }
            }
        }

        let page_summaries = compute_summaries(&table_columns, &columns, Some(SummaryScope::Page), &rows);
        let all_summaries = if managed {
            let scope_rows = all_rows.as_ref().unwrap_or(&rows);
            compute_summaries(&table_columns, &columns, Some(SummaryScope::All), scope_rows)
        } else {
            Vec::new()
        };

        let mut group_summaries = Vec::new();
        if let Some(group) = group
            && group.has_summaries()
        {
            for (key, _, _) in &groups {
                let group_rows: Vec<Row> = rows
                    .iter()
                    .filter(|row| row.group.as_deref() == Some(key))
                    .cloned()
                    .collect();
                group_summaries.push((
                    key.clone(),
                    compute_summaries(&table_columns, &columns, None, &group_rows),
                ));
            }
        }

        TableResult {
            state,
            tree,
            all_columns,
            table_columns,
            detail_columns,
            shown_toggleable: shown,
            columns,
            filters,
            filter_values,
            filter_inputs,
            filter_errors,
            searchable: !search_columns.is_empty(),
            rows,
            paginator,
            per_page,
            sort_column,
            sort_direction,
            group,
            groups,
            summaries: [page_summaries, all_summaries],
            group_summaries,
            managed,
        }
    }

    fn order_tree<'a>(&self, nodes: &[&'a ColumnNode], state: &TableState, shown: &[String]) -> Vec<&'a ColumnNode> {
        let nodes: Vec<&ColumnNode> = nodes
            .iter()
            .copied()
            .filter(|node| !active_leaves(node, shown, state).is_empty())
            .collect();
        let Some(order) = &state.order else { return nodes };
        let position = |key: &str| order.iter().position(|k| k == key);
        let mut indexed: Vec<(usize, usize, &ColumnNode)> = nodes
            .into_iter()
            .enumerate()
            .map(|(index, node)| {
                let fallback = usize::MAX - 1000 + index;
                let weight = position(node.key()).unwrap_or_else(|| {
                    node.leaves()
                        .iter()
                        .map(|leaf| position(&leaf.key).unwrap_or(fallback))
                        .min()
                        .unwrap_or(fallback)
                });
                (weight, index, node)
            })
            .collect();
        indexed.sort_by_key(|(weight, index, _)| (*weight, *index));
        indexed.into_iter().map(|(_, _, node)| node).collect()
    }

    /// Only managed-sortable columns, so a query string can't sort by arbitrary fields.
    fn resolve_sort(&self, columns: &[&Column], state: &TableState) -> (Option<String>, SortDirection) {
        if let Some(sort) = &state.sort_column
            && columns.iter().any(|c| c.key == *sort && c.is_managed_sortable())
        {
            return (Some(sort.clone()), state.sort_direction.unwrap_or(SortDirection::Asc));
        }
        match &self.default_sort {
            Some((column, direction)) => (Some(column.clone()), *direction),
            None => (None, SortDirection::Asc),
        }
    }

    fn resolve_group(&self, state: &TableState) -> Option<&Group> {
        let name = state.group.as_ref().or(self.default_group.as_ref())?;
        if name == NO_GROUP {
            return None;
        }
        if let Some(group) = self.groups.iter().find(|g| g.name() == name) {
            return Some(group);
        }
        // query string 帶了未宣告的分組：退回預設，而不是信任使用者輸入。
        let default = self.default_group.as_ref()?;
        (state.group.is_some() && state.group.as_ref() != Some(default))
            .then(|| self.groups.iter().find(|g| g.name() == default))?
    }

    fn rows_from(&self, records: &[(usize, Value)], group: Option<&Group>) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::with_capacity(records.len());
        let mut seen = std::collections::HashSet::new();
        for (index, record) in records {
            let index = *index;
            let key = match &self.row_key {
                Some(RowKeyChoice::Using(resolver)) => resolver(record, index),
                Some(RowKeyChoice::Attribute(attribute)) => match data_get(record, attribute) {
                    Value::String(s) if !s.is_empty() => RowKey::Str(s),
                    Value::Number(n) if n.is_i64() => RowKey::Int(n.as_i64().unwrap_or_default()),
                    _ => panic!("Table row key 必須是非空字串或整數。"),
                },
                None => RowKey::Int(i64::try_from(index).unwrap_or(i64::MAX)),
            };
            assert!(seen.insert(key.clone()), "Table 有重複 row key [{key}]。");
            rows.push(Row {
                record: record.clone(),
                key,
                index: rows.len(),
                group: group.map(|g| g.key(record)),
            });
        }
        rows
    }

    fn pagination_query(&self, state: &TableState) -> QueryValue {
        self.foreign_query(&[&self.page_name()])
            .merge(&self.wrap_table_query(state.to_query()))
    }
}

/// The toggleable columns shown: the user's choice, else those not hidden by default.
fn shown_toggleable(columns: &[&Column], state: &TableState) -> Vec<String> {
    let toggleable: Vec<&Column> = columns.iter().copied().filter(|c| c.is_toggleable()).collect();
    match &state.columns {
        Some(chosen) => toggleable
            .iter()
            .filter(|c| chosen.contains(&c.key))
            .map(|c| c.key.clone())
            .collect(),
        None => toggleable
            .iter()
            .filter(|c| !c.is_toggled_hidden_by_default())
            .map(|c| c.key.clone())
            .collect(),
    }
}

/// A node's shown leaves; inside a group in the user's order.
pub(crate) fn active_leaves<'a>(node: &'a ColumnNode, shown: &[String], state: &TableState) -> Vec<&'a Column> {
    let leaves: Vec<&Column> = node
        .leaves()
        .into_iter()
        .filter(|c| !c.is_toggleable() || shown.contains(&c.key))
        .collect();
    if let (ColumnNode::Group(_), Some(order)) = (node, &state.order) {
        let mut indexed: Vec<(usize, usize, &Column)> = leaves
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                (
                    order.iter().position(|k| *k == c.key).unwrap_or(usize::MAX - 1000 + i),
                    i,
                    c,
                )
            })
            .collect();
        indexed.sort_by_key(|(weight, index, _)| (*weight, *index));
        return indexed.into_iter().map(|(_, _, c)| c).collect();
    }
    leaves
}

fn compute_summaries(columns: &[&Column], set: &ColumnSet<'_>, scope: Option<SummaryScope>, rows: &[Row]) -> Summaries {
    let records: Vec<&Value> = rows.iter().map(|row| &row.record).collect();
    let mut result: Summaries = Vec::new();
    for column in columns {
        for summarizer in &column.summarizers {
            // 群組小計（scope = None）一律以該組在本頁的紀錄計算。
            if scope.is_some_and(|scope| summarizer.scope() != scope) {
                continue;
            }
            let values = set.values(&column.key, &records).unwrap_or_default();
            let computed = summarizer.compute(&values, &mut |reference| {
                set.values(reference, &records)
                    .map(|values| Val::List(values.iter().map(Val::from_json).collect()))
            });
            let (value, html) = match computed {
                Ok(value) => {
                    let html = summarizer.format(&value, column);
                    (value, html)
                }
                Err(error) => (Val::Null, Some(crate::html::escape(error.code).into_owned())),
            };
            let entry = SummaryEntry {
                label: summarizer.get_label().to_owned(),
                value,
                html,
            };
            match result.iter_mut().find(|(key, _)| *key == column.key) {
                Some((_, entries)) => entries.push(entry),
                None => result.push((column.key.clone(), vec![entry])),
            }
        }
    }
    result
}

/// What in-memory search compares (PHP `CollectionSource::stringify`).
fn search_text(value: &Value) -> String {
    match value {
        Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
        other => stringify(other),
    }
}

/// PHP `CollectionSource::sortable`: strings compare lowercased.
fn sortable(value: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(s.to_lowercase()),
        other => other.clone(),
    }
}

fn directed(ordering: Ordering, direction: SortDirection) -> Ordering {
    match direction {
        SortDirection::Asc => ordering,
        SortDirection::Desc => ordering.reverse(),
    }
}

/// PHP 8 `<=>` for the scalar values records hold.
fn php_compare(a: &Value, b: &Value) -> Ordering {
    let number = |v: &Value| -> Option<f64> {
        match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) if formula::is_numeric_text(s) => s.trim().parse().ok(),
            _ => None,
        }
    };
    match (a, b) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, Value::String(s)) => "".cmp(s.as_str()),
        (Value::String(s), Value::Null) => s.as_str().cmp(""),
        (Value::Null | Value::Bool(_), _) | (_, Value::Null | Value::Bool(_)) => {
            column::truthy(a).cmp(&column::truthy(b))
        }
        (Value::String(x), Value::String(y)) => match (number(a), number(b)) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => x.as_bytes().cmp(y.as_bytes()),
        },
        _ => match (number(a), number(b)) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => stringify(a).as_bytes().cmp(stringify(b).as_bytes()),
        },
    }
}

impl Component for Table {
    fn is_visible(&self) -> bool {
        self.node.visible
    }

    fn write_markup(&self, html: &mut String) {
        layout::write(self, &self.resolve(), html);
    }
}
