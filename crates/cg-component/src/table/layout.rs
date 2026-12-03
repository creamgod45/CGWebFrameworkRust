//! The table's HTML, as PHP's `TableLayout` + `TableView.blade.php` and its partials
//! (`toolbar`, `summary-row`, `transposed`).

use std::fmt::Write;

use serde_json::{Value, json};

use super::column::{Column, ColumnNode};
use super::state::{MAX_SEARCH_LENGTH, NO_GROUP, SortDirection, TableState};
use super::{PaginationChoice, RecordTitle, Summaries, SummaryEntry, Table, TableResult, active_leaves, data_get};
use crate::html::{escape, xxh128};
use crate::options::IconSize;
use crate::pagination::{Pagination, linker_bind};
use crate::query::{QueryValue, php_int_key};
use crate::{Component, icon::Icon, php};

fn icon(name: &str) -> String {
    Icon::new(name).size(IconSize::Sm).render().as_str().to_owned()
}

fn arrow(direction: Option<SortDirection>) -> &'static str {
    match direction {
        Some(SortDirection::Asc) => "↑",
        Some(SortDirection::Desc) => "↓",
        None => "↕",
    }
}

/// A heading's managed sort state (PHP `headingData` with `sortContext`).
struct Heading {
    sortable: bool,
    direction: Option<SortDirection>,
    url: Option<String>,
    binding: Option<String>,
}

fn heading(table: &Table, result: &TableResult<'_>, column: &Column) -> Heading {
    if column.is_managed_sortable() {
        let current = (result.sort_column.as_deref() == Some(column.key.as_str())).then_some(result.sort_direction);
        // 排序循環：未排序 → 升冪 → 降冪 → 回到預設。
        let next = match current {
            None => Some(SortDirection::Asc),
            Some(SortDirection::Asc) => Some(SortDirection::Desc),
            Some(SortDirection::Desc) => None,
        };
        let state = TableState {
            sort_column: next.map(|_| column.key.clone()),
            sort_direction: next,
            ..result.state.clone()
        };
        return Heading {
            sortable: true,
            direction: current,
            url: Some(table.url_for(&state, false)),
            binding: None,
        };
    }

    let direction = column.declared_sort_direction();
    let next = if direction == Some(SortDirection::Asc) {
        "desc"
    } else {
        "asc"
    };
    Heading {
        sortable: column.is_sortable(),
        direction,
        url: column.external_sort_url(next),
        binding: column.sort_binding(next),
    }
}

fn write_sort_content(html: &mut String, label: &str, heading: &Heading) {
    if heading.sortable
        && let Some(url) = &heading.url
    {
        let _ = write!(
            html,
            "<a class=\"cg-table__sort\" href=\"{}\"><span>{label}</span><span aria-hidden=\"true\">{}</span></a>",
            escape(url),
            arrow(heading.direction)
        );
    } else if heading.sortable
        && let Some(binding) = &heading.binding
    {
        let _ = write!(
            html,
            "<button type=\"button\" class=\"cg-table__sort\"{binding}><span>{label}</span><span aria-hidden=\"true\">{}</span></button>",
            arrow(heading.direction)
        );
    } else {
        html.push_str(label);
    }
}

fn aria_sort(direction: Option<SortDirection>) -> String {
    match direction {
        Some(SortDirection::Asc) => " aria-sort=\"ascending\"".to_owned(),
        Some(SortDirection::Desc) => " aria-sort=\"descending\"".to_owned(),
        None => String::new(),
    }
}

/// The table columns of a node, in display order.
fn table_leaves<'a>(result: &TableResult<'a>, node: &'a ColumnNode) -> Vec<&'a Column> {
    let leaves = match node {
        ColumnNode::Group(_) => active_leaves(node, &result.shown_toggleable, &result.state),
        ColumnNode::Column(_) => node.leaves(),
    };
    leaves
        .into_iter()
        .filter(|leaf| result.table_columns.iter().any(|c| c.key == leaf.key))
        .collect()
}

fn has_column_groups(result: &TableResult<'_>) -> bool {
    result
        .tree
        .iter()
        .any(|node| matches!(node, ColumnNode::Group(_)) && !table_leaves(result, node).is_empty())
}

struct Reorder {
    active: bool,
    form_id: String,
    keys: Vec<String>,
    offset: u64,
    binding: String,
}

fn reorder(table: &Table, result: &TableResult<'_>) -> Option<Reorder> {
    let (column, method, extra) = table.record_reorder.as_ref()?;
    if table.transposed {
        return None;
    }
    let paginator = result.paginator.as_ref();
    let active = result.group.is_none()
        && (result.sort_column.is_none()
            || (result.sort_column.as_deref() == Some(column.as_str()) && result.sort_direction == SortDirection::Asc))
        && !paginator.is_some_and(crate::Paginator::is_cursor);
    let offset = paginator.map_or(0, |p| p.first_item().unwrap_or(1).saturating_sub(1));
    let mut extra = extra.clone();
    extra.insert("column".into(), Value::from(column.as_str()));
    Some(Reorder {
        active,
        form_id: format!("{}-reorder", table.table_id()),
        keys: result.rows.iter().map(|row| row.key.to_string()).collect(),
        offset,
        binding: linker_bind(
            &json!([{"call": method, "on": "click", "args": "form", "extra": extra, "prevent": true}]),
        ),
    })
}

pub(super) fn write(table: &Table, result: &TableResult<'_>, html: &mut String) {
    let table_id = table.table_id();
    let has_detail = !result.detail_columns.is_empty() || table.detail.is_some();
    let reorder = reorder(table, result);
    let leading = usize::from(has_detail) + usize::from(reorder.is_some());
    let transposed = table.transposed;
    let complex = transposed || has_column_groups(result) || result.table_columns.iter().any(|c| c.has_colspan());
    let reorderable_columns = table.reorderable_columns && !transposed;
    let colspan = result.table_columns.len() + leading;
    let state_url = table.url_for(&result.state, true);

    // ---- shell ----
    let mut attributes = table.node.attributes.clone();
    attributes.remove("data-component");
    let _ = write!(
        html,
        "<div{} data-component=\"table\" data-table-id=\"{table_id}\" data-table-layout=\"{}\" data-table-order-name=\"{}\" data-table-columns-name=\"{}\"",
        attributes.render(&["cg-table-shell"]),
        if complex { "complex" } else { "simple" },
        escape(&format!("{}[]", table.param_name(&["order"]))),
        escape(&format!("{}[]", table.param_name(&["columns"])))
    );
    if reorderable_columns {
        html.push_str(" data-table-reorderable-columns");
    }
    if let Some((method, extra)) = &table.linker_navigation {
        let _ = write!(
            html,
            " data-table-linker=\"{}\" data-table-linker-extra=\"{}\" data-table-url=\"{}\"",
            escape(method),
            escape(&php::json_encode(&Value::Object(extra.clone()))),
            escape(&state_url)
        );
    }
    html.push_str(&table.node.interaction_html());
    html.push('>');

    toolbar(table, result, &table_id, html);

    html.push_str("<span class=\"cg-visually-hidden\" aria-live=\"polite\" data-table-live></span>");
    let _ = write!(
        html,
        "<div class=\"cg-table-scroll{}\">",
        table
            .max_height
            .map(|h| format!(" cg-table-scroll--{h}"))
            .unwrap_or_default()
    );

    let mut classes = vec!["cg-table".to_owned()];
    for (on, class) in [
        (table.striped, "cg-table--striped"),
        (table.hoverable, "cg-table--hoverable"),
        (table.compact, "cg-table--compact"),
        (table.sticky_header, "cg-table--sticky-header"),
        (table.sticky_footer, "cg-table--sticky-footer"),
    ] {
        if on {
            classes.push(class.to_owned());
        }
    }
    if !transposed && let Some(stack) = table.stack_on {
        classes.push(format!("cg-table--stack-{stack}"));
    }
    if transposed {
        classes.push("cg-table--transposed".to_owned());
    }
    let table_classes = classes.join(" ");

    let caption = match &table.caption {
        Some(caption) => format!("<caption class=\"\">{}</caption>", caption.to_markup()),
        None => format!(
            "<caption class=\"cg-visually-hidden\">{}</caption>",
            escape(&table.accessible_label)
        ),
    };

    if transposed {
        write_transposed(table, result, &table_classes, &caption, html);
    } else {
        let _ = write!(html, "<table class=\"{table_classes}\">{caption}<thead>");
        header_rows(table, result, has_detail, reorder.is_some(), reorderable_columns, html);
        html.push_str("</thead>");
        sections(
            table,
            result,
            &table_id,
            has_detail,
            reorder.as_ref(),
            leading,
            colspan,
            html,
        );

        let labels = [&table.summary_labels.0, &table.summary_labels.1];
        let scopes = ["page", "all"];
        let footer: Vec<usize> = (0..2).filter(|i| !result.summaries[*i].is_empty()).collect();
        if !footer.is_empty() {
            html.push_str("<tfoot>");
            for i in footer {
                summary_row(
                    result,
                    labels[i],
                    scopes[i],
                    leading,
                    &result.summaries[i],
                    "cg-table__summary-row",
                    html,
                );
            }
            html.push_str("</tfoot>");
        }
        html.push_str("</table>");
    }
    html.push_str("</div>");

    if let Some(reorder) = &reorder {
        let _ = write!(
            html,
            "<form id=\"{}\" class=\"cg-table-reorder\" hidden data-table-reorder-form>",
            escape(&reorder.form_id)
        );
        for key in &reorder.keys {
            let _ = write!(
                html,
                "<input type=\"hidden\" name=\"order[]\" value=\"{}\">",
                escape(key)
            );
        }
        let _ = write!(
            html,
            "<input type=\"hidden\" name=\"offset\" value=\"{}\"><button type=\"button\" data-table-reorder-submit{}>儲存順序</button></form><p id=\"{table_id}-reorder-help\" class=\"cg-visually-hidden\">拖曳或聚焦後按上下方向鍵移動列{}。</p>",
            reorder.offset,
            reorder.binding,
            if reorder.active {
                ""
            } else {
                "（目前以其他欄位排序或分組，暫停拖曳）"
            }
        );
    }

    if let Some(pagination) = resolve_pagination(table, result) {
        pagination.write_html(html);
    }
    html.push_str("</div>");
}

fn resolve_pagination(table: &Table, result: &TableResult<'_>) -> Option<Pagination> {
    match (&table.pagination, &result.paginator) {
        (Some(PaginationChoice::Fixed(pagination)), _) => Some((**pagination).clone()),
        (_, None) => None,
        (Some(PaginationChoice::Using(resolver)), Some(paginator)) => Some(resolver(paginator.clone())),
        (None, Some(paginator)) => Some(Pagination::new(paginator.clone())),
    }
}

// ---------------------------------------------------------------- header

fn header_rows(
    table: &Table,
    result: &TableResult<'_>,
    has_detail: bool,
    has_handle: bool,
    reorderable: bool,
    html: &mut String,
) {
    let grouped = has_column_groups(result);
    let rowspan = if grouped { 2 } else { 1 };
    let rowspan_attr = |span: usize| {
        if span > 1 {
            format!(" rowspan=\"{span}\"")
        } else {
            String::new()
        }
    };
    let mut first = String::new();
    let mut second = String::new();

    if has_handle {
        let _ = write!(
            first,
            "<th scope=\"col\" class=\"cg-table__heading cg-table__handle-cell\"{}><span class=\"cg-visually-hidden\">拖曳排序</span></th>",
            rowspan_attr(rowspan)
        );
    }
    if has_detail {
        let _ = write!(
            first,
            "<th scope=\"col\" class=\"cg-table__heading cg-table__toggle-cell\"{}><span class=\"cg-visually-hidden\">{}</span></th>",
            rowspan_attr(rowspan),
            escape(&table.detail_label)
        );
    }

    for node in &result.tree {
        let leaves = table_leaves(result, node);
        if leaves.is_empty() {
            continue;
        }
        match node {
            ColumnNode::Group(group) => {
                let _ = write!(
                    first,
                    "<th scope=\"colgroup\" colspan=\"{}\" class=\"cg-table__heading cg-table__heading--group cg-table-cell--{}\" data-column-group=\"{key}\"{}>{}</th>",
                    leaves.len(),
                    group.align,
                    if reorderable {
                        format!(" data-table-column=\"{}\" draggable=\"true\"", escape(node.key()))
                    } else {
                        String::new()
                    },
                    group.label_markup(),
                    key = escape(node.key())
                );
                for leaf in leaves {
                    column_heading(table, result, leaf, 1, Some(node.key()), reorderable, &mut second);
                }
            }
            ColumnNode::Column(_) => column_heading(table, result, leaves[0], rowspan, None, reorderable, &mut first),
        }
    }

    let _ = write!(html, "<tr>{first}</tr>");
    if grouped {
        let _ = write!(html, "<tr>{second}</tr>");
    }
}

fn column_heading(
    table: &Table,
    result: &TableResult<'_>,
    column: &Column,
    rowspan: usize,
    parent: Option<&str>,
    reorderable: bool,
    html: &mut String,
) {
    let heading = heading(table, result, column);
    let key = escape(&column.key);
    let _ = write!(
        html,
        "<th scope=\"col\" class=\"cg-table__heading cg-table-cell--{}{}{}\" data-column=\"{key}\"",
        column.align,
        if column.wrap { "" } else { " cg-table-cell--nowrap" },
        column
            .visible_from
            .map(|b| format!(" cg-table-col--from-{b}"))
            .unwrap_or_default()
    );
    if rowspan > 1 {
        let _ = write!(html, " rowspan=\"{rowspan}\"");
    }
    if reorderable {
        let _ = write!(html, " data-table-column=\"{key}\" draggable=\"true\"");
        if let Some(parent) = parent {
            let _ = write!(html, " data-table-parent=\"{}\"", escape(parent));
        }
    }
    html.push_str(&aria_sort(heading.direction));
    html.push('>');
    write_sort_content(html, &column.label_markup(), &heading);
    html.push_str("</th>");
}

// ---------------------------------------------------------------- body

#[allow(clippy::too_many_arguments)]
fn sections(
    table: &Table,
    result: &TableResult<'_>,
    table_id: &str,
    has_detail: bool,
    reorder: Option<&Reorder>,
    leading: usize,
    colspan: usize,
    html: &mut String,
) {
    if result.rows.is_empty() {
        let _ = write!(
            html,
            "<tbody><tr><td class=\"cg-table__empty\" colspan=\"{colspan}\">{}</td></tr></tbody>",
            table.empty_state.to_markup()
        );
        return;
    }

    let mut start = 0;
    while start < result.rows.len() {
        let group_key = result.rows[start].group.clone();
        let end = result.rows[start..]
            .iter()
            .position(|row| row.group != group_key)
            .map_or(result.rows.len(), |offset| start + offset);
        let rows = &result.rows[start..end];

        let group = group_key
            .as_ref()
            .and(result.group)
            .zip(group_key.as_ref())
            .map(|(group, key)| {
                let (_, title, count) = result
                    .groups
                    .iter()
                    .find(|(k, _, _)| k == key)
                    .cloned()
                    .unwrap_or_default();
                (
                    group,
                    key.clone(),
                    title,
                    count,
                    format!("{table_id}-group-{}", &xxh128(key)[..8]),
                )
            });

        let mut classes = Vec::new();
        if group.is_some() {
            classes.push("cg-table__group");
        }
        if group.as_ref().is_some_and(|(g, ..)| g.is_collapsed()) {
            classes.push("is-collapsed");
        }
        let _ = write!(html, "<tbody class=\"{}\"", classes.join(" "));
        if let Some((_, key, _, _, id)) = &group {
            let _ = write!(html, " id=\"{}\" data-table-group=\"{}\"", escape(id), escape(key));
        }
        if reorder.is_some_and(|r| r.active) {
            html.push_str(" data-table-reorder-body");
        }
        html.push('>');

        if let Some((group, _, title, count, id)) = &group {
            let _ = write!(
                html,
                "<tr class=\"cg-table__group-header\"><th scope=\"rowgroup\" colspan=\"{colspan}\" class=\"cg-table__group-title\">"
            );
            if group.is_collapsible() {
                let _ = write!(
                    html,
                    "<button type=\"button\" class=\"cg-table__icon-button cg-table__group-toggle\" hidden aria-expanded=\"{}\" aria-controls=\"{}\" data-table-group-toggle>{}<span class=\"cg-visually-hidden\">切換 {}</span></button>",
                    if group.is_collapsed() { "false" } else { "true" },
                    escape(id),
                    icon("chevron-right"),
                    escape(title)
                );
            }
            let _ = write!(
                html,
                "<span class=\"cg-table__group-label\">{}：</span><span>{}</span><span class=\"cg-table__group-count\">{count} 筆</span></th></tr>",
                escape(group.get_label()),
                escape(title)
            );
        }

        for (position, row) in rows.iter().enumerate() {
            write_row(
                table,
                result,
                table_id,
                row,
                position % 2 == 1,
                has_detail,
                reorder,
                colspan,
                html,
            );
        }

        if let Some((_, key, ..)) = &group
            && let Some((_, summaries)) = result.group_summaries.iter().find(|(k, _)| k == key)
            && !summaries.is_empty()
        {
            summary_row(
                result,
                "小計",
                "group",
                leading,
                summaries,
                "cg-table__group-summary",
                html,
            );
        }

        html.push_str("</tbody>");
        start = end;
    }
}

#[allow(clippy::too_many_arguments)]
fn write_row(
    table: &Table,
    result: &TableResult<'_>,
    table_id: &str,
    row: &super::Row,
    even: bool,
    has_detail: bool,
    reorder: Option<&Reorder>,
    colspan: usize,
    html: &mut String,
) {
    let _ = write!(
        html,
        "<tr class=\"cg-table__row{}\" data-row-key=\"{}\">",
        if even { " cg-table__row--even" } else { "" },
        escape(&row.key.to_string())
    );
    if let Some(reorder) = reorder {
        html.push_str("<td class=\"cg-table__cell cg-table__handle-cell\">");
        if reorder.active {
            let _ = write!(
                html,
                "<button type=\"button\" class=\"cg-table__icon-button cg-table__handle\" draggable=\"true\" hidden data-table-row-handle aria-describedby=\"{table_id}-reorder-help\">{}<span class=\"cg-visually-hidden\">移動 {}</span></button>",
                icon("grip"),
                escape(&row.key.to_string())
            );
        }
        html.push_str("</td>");
    }
    let detail_id = has_detail.then(|| format!("{table_id}-detail-{}", row.index));
    if let Some(detail_id) = &detail_id {
        let _ = write!(
            html,
            "<td class=\"cg-table__cell cg-table__toggle-cell\"><a class=\"cg-table__toggle\" href=\"#{id}\" role=\"button\" aria-expanded=\"false\" aria-controls=\"{id}\" data-table-detail-toggle>{}<span class=\"cg-visually-hidden\">展開{}</span></a></td>",
            icon("chevron-right"),
            escape(&table.detail_label),
            id = escape(detail_id)
        );
    }

    let columns = &result.table_columns;
    let mut skip = 0;
    for (position, column) in columns.iter().enumerate() {
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let span = (column.get_colspan(&row.record) as usize).min(columns.len() - position);
        skip = span - 1;
        let _ = write!(
            html,
            "<td class=\"cg-table__cell cg-table-cell--{}{}{}\" data-column=\"{}\" data-label=\"{}\"{}>{}</td>",
            column.align,
            if column.wrap { "" } else { " cg-table-cell--nowrap" },
            column
                .visible_from
                .map(|b| format!(" cg-table-col--from-{b}"))
                .unwrap_or_default(),
            escape(&column.key),
            escape(&column.label_plain()),
            if span > 1 {
                format!(" colspan=\"{span}\"")
            } else {
                String::new()
            },
            column.cell(&row.record, &row.key, &result.columns)
        );
    }
    html.push_str("</tr>");

    if let Some(detail_id) = &detail_id {
        let _ = write!(
            html,
            "<tr class=\"cg-table__detail-row\" id=\"{}\" data-table-detail><td class=\"cg-table__detail\" colspan=\"{colspan}\">",
            escape(detail_id)
        );
        if !result.detail_columns.is_empty() {
            html.push_str("<dl class=\"cg-table__detail-list\">");
            for column in &result.detail_columns {
                let _ = write!(
                    html,
                    "<div class=\"cg-table__detail-entry\" data-column=\"{}\"><dt>{}</dt><dd>{}</dd></div>",
                    escape(&column.key),
                    column.label_markup(),
                    column.cell(&row.record, &row.key, &result.columns)
                );
            }
            html.push_str("</dl>");
        }
        if let Some(detail) = &table.detail
            && let Some(content) = detail(&row.record)
        {
            let _ = write!(
                html,
                "<div class=\"cg-table__detail-content\">{}</div>",
                content.to_markup()
            );
        }
        html.push_str("</td></tr>");
    }
}

// ---------------------------------------------------------------- summaries

fn summary_entries(entries: &[SummaryEntry], html: &mut String) {
    html.push_str("<span class=\"cg-table__summary-list\">");
    for entry in entries {
        let _ = write!(
            html,
            "<span class=\"cg-table__summary\"><span class=\"cg-table__summary-label\">{}</span><span class=\"cg-table__summary-value\">{}</span></span>",
            escape(&entry.label),
            entry.html.as_deref().unwrap_or("—")
        );
    }
    html.push_str("</span>");
}

fn entries_for<'s>(summaries: &'s Summaries, key: &str) -> &'s [SummaryEntry] {
    summaries
        .iter()
        .find(|(k, _)| k == key)
        .map_or(&[], |(_, entries)| entries.as_slice())
}

fn summary_row(
    result: &TableResult<'_>,
    label: &str,
    scope: &str,
    leading: usize,
    summaries: &Summaries,
    row_class: &str,
    html: &mut String,
) {
    let columns = &result.table_columns;
    let merged = columns
        .iter()
        .take_while(|c| entries_for(summaries, &c.key).is_empty())
        .count();
    let label_span = leading + merged;
    let _ = write!(html, "<tr class=\"{row_class}\" data-summary-scope=\"{scope}\">");
    if label_span > 0 {
        let _ = write!(
            html,
            "<th scope=\"row\" class=\"cg-table__cell cg-table__summary-label\"{}>{}</th>",
            if label_span > 1 {
                format!(" colspan=\"{label_span}\"")
            } else {
                String::new()
            },
            escape(label)
        );
    }
    for (index, column) in columns.iter().skip(merged).enumerate() {
        let entries = entries_for(summaries, &column.key);
        let _ = write!(
            html,
            "<td class=\"cg-table__cell cg-table-cell--{}{}{}\" data-column=\"{}\" data-label=\"{}\">",
            column.align,
            column
                .visible_from
                .map(|b| format!(" cg-table-col--from-{b}"))
                .unwrap_or_default(),
            if entries.is_empty() {
                " cg-table__summary-empty"
            } else {
                ""
            },
            escape(&column.key),
            escape(&column.label_plain())
        );
        if index == 0 && label_span == 0 {
            let _ = write!(html, "<span class=\"cg-visually-hidden\">{}</span>", escape(label));
        }
        summary_entries(entries, html);
        html.push_str("</td>");
    }
    html.push_str("</tr>");
}

// ---------------------------------------------------------------- transposed

fn write_transposed(table: &Table, result: &TableResult<'_>, classes: &str, caption: &str, html: &mut String) {
    let grouped = has_column_groups(result);
    let _ = write!(
        html,
        "<table class=\"{classes}\">{caption}<thead><tr><td class=\"cg-table__heading cg-table__corner\"{}></td>",
        if grouped { " colspan=\"2\"" } else { "" }
    );
    for row in &result.rows {
        let title = match &table.record_title {
            Some(RecordTitle::Using(resolver)) => resolver(&row.record).to_markup().into_owned(),
            Some(RecordTitle::Attribute(attribute)) if result.columns.has(attribute) => result
                .columns
                .get(attribute)
                .map(|column| column.cell(&row.record, &row.key, &result.columns))
                .unwrap_or_default(),
            Some(RecordTitle::Attribute(attribute)) => {
                escape(&super::stringify(&data_get(&row.record, attribute))).into_owned()
            }
            None => escape(&row.key.to_string()).into_owned(),
        };
        let _ = write!(
            html,
            "<th scope=\"col\" class=\"cg-table__heading\" data-row-key=\"{}\">{title}</th>",
            escape(&row.key.to_string())
        );
    }
    let scopes: Vec<usize> = (0..2).filter(|i| !result.summaries[*i].is_empty()).collect();
    for &i in &scopes {
        let label = if i == 0 {
            &table.summary_labels.0
        } else {
            &table.summary_labels.1
        };
        let _ = write!(
            html,
            "<th scope=\"col\" class=\"cg-table__heading cg-table__summary-heading\">{}</th>",
            escape(label)
        );
    }
    html.push_str("</tr></thead><tbody>");

    let mut index = 0;
    for node in &result.tree {
        let leaves = table_leaves(result, node);
        let in_group = matches!(node, ColumnNode::Group(_));
        for (position, column) in leaves.iter().enumerate() {
            let heading = heading(table, result, column);
            let _ = write!(
                html,
                "<tr class=\"cg-table__row{}\" data-column=\"{}\">",
                if index % 2 == 1 { " cg-table__row--even" } else { "" },
                escape(&column.key)
            );
            if let ColumnNode::Group(group) = node
                && position == 0
            {
                let _ = write!(
                    html,
                    "<th scope=\"rowgroup\" class=\"cg-table__heading cg-table__heading--group\" rowspan=\"{}\">{}</th>",
                    leaves.len(),
                    group.label_markup()
                );
            } else if grouped && !in_group {
                html.push_str("<td class=\"cg-table__heading\"></td>");
            }
            let _ = write!(
                html,
                "<th scope=\"row\" class=\"cg-table__heading cg-table-cell--start\"{}>",
                aria_sort(heading.direction)
            );
            if heading.sortable && heading.url.is_some() {
                write_sort_content(
                    html,
                    &column.label_markup(),
                    &Heading {
                        binding: None,
                        ..heading
                    },
                );
            } else {
                html.push_str(&column.label_markup());
            }
            html.push_str("</th>");
            for row in &result.rows {
                let _ = write!(
                    html,
                    "<td class=\"cg-table__cell cg-table-cell--{}\">{}</td>",
                    column.align,
                    column.cell(&row.record, &row.key, &result.columns)
                );
            }
            for &i in &scopes {
                let _ = write!(
                    html,
                    "<td class=\"cg-table__cell cg-table__summary-cell cg-table-cell--{}\">",
                    column.align
                );
                summary_entries(entries_for(&result.summaries[i], &column.key), html);
                html.push_str("</td>");
            }
            html.push_str("</tr>");
            index += 1;
        }
    }
    if index == 0 {
        let _ = write!(
            html,
            "<tr><td class=\"cg-table__empty\">{}</td></tr>",
            table.empty_state.to_markup()
        );
    }
    if result.rows.is_empty() {
        let _ = write!(
            html,
            "<tr><td class=\"cg-table__empty\" colspan=\"{}\">{}</td></tr>",
            if index > 0 { 2 } else { 1 },
            table.empty_state.to_markup()
        );
    }
    html.push_str("</tbody></table>");
}

// ---------------------------------------------------------------- toolbar

/// Flattens a query array into hidden inputs (`a[b][]`).
fn hidden_inputs(query: &QueryValue, prefix: Option<&str>, out: &mut Vec<(String, String)>) {
    for (key, value) in query.entries() {
        let name = match prefix {
            None => key.clone(),
            Some(prefix) if php_int_key(key).is_some() => format!("{prefix}[]"),
            Some(prefix) => format!("{prefix}[{key}]"),
        };
        match value {
            QueryValue::Map(_) => hidden_inputs(value, Some(&name), out),
            QueryValue::Text(text) => out.push((name, text.clone())),
        }
    }
}

fn write_hidden(inputs: &[(String, String)], html: &mut String) {
    for (name, value) in inputs {
        let _ = write!(
            html,
            "<input type=\"hidden\" name=\"{}\" value=\"{}\">",
            escape(name),
            escape(value)
        );
    }
}

#[allow(clippy::too_many_lines)]
fn toolbar(table: &Table, result: &TableResult<'_>, table_id: &str, html: &mut String) {
    let state = &result.state;
    let toggleable: Vec<&Column> = result
        .all_columns
        .iter()
        .copied()
        .filter(|c| c.is_toggleable())
        .collect();
    let has_per_page = result.per_page.is_some() && table.per_page_options.len() > 1;
    let has_group_select = table.groups.len() > 1 || (table.groups.len() == 1 && table.default_group.is_none());
    let reorder_columns = table.reorderable_columns && !table.transposed;

    if !result.searchable
        && result.filters.is_empty()
        && toggleable.is_empty()
        && !has_per_page
        && !has_group_select
        && !reorder_columns
    {
        return;
    }

    let mut indicators: Vec<(String, String)> = Vec::new();
    for (filter, value) in result.filters.iter().zip(&result.filter_values) {
        let Some(value) = value else { continue };
        let mut filters: QueryValue = [("_", QueryValue::from("1"))].into_iter().collect();
        for (key, raw) in state.filters.entries() {
            if key != filter.name() && filters.get(key).is_none() {
                filters.insert(key.clone(), raw.clone());
            }
        }
        // 「_」哨兵代表使用者已經操作過篩選，移除這一項後不該再套用預設值。
        let remove_url = table.url_for(
            &TableState {
                filters,
                ..state.clone()
            },
            false,
        );
        for label in filter.indicators(value) {
            indicators.push((label, remove_url.clone()));
        }
    }
    let has_active = !indicators.is_empty() || state.search.is_some();
    let page_name = table.page_name();
    let controls: Vec<String> = result
        .filters
        .iter()
        .enumerate()
        .map(|(i, filter)| {
            filter.control(
                &table.param_name(&["filters", filter.name()]),
                &format!("{table_id}-filter-{}", filter.name()),
                result.filter_values[i].as_ref(),
                result.filter_inputs[i].as_ref(),
                &result.filter_errors[i],
            )
        })
        .collect();

    let mut menu_columns: Vec<&Column> = Vec::new();
    for node in &result.tree {
        let leaves = match node {
            ColumnNode::Group(_) => active_leaves(node, &result.shown_toggleable, state),
            ColumnNode::Column(_) => node.leaves(),
        };
        for column in leaves {
            if !menu_columns.iter().any(|c| c.key == column.key) {
                menu_columns.push(column);
            }
        }
    }
    for column in &toggleable {
        if !menu_columns.iter().any(|c| c.key == column.key) {
            menu_columns.push(column);
        }
    }
    if toggleable.is_empty() && !reorder_columns {
        menu_columns.clear();
    }

    let action = escape(table.request.url()).into_owned();
    html.push_str("<div class=\"cg-table-toolbar\">");

    if result.searchable || !controls.is_empty() || has_per_page || has_group_select {
        let _ = write!(
            html,
            "<form class=\"cg-table-toolbar__form\" method=\"GET\" action=\"{action}\" role=\"search\" aria-label=\"{}篩選\" data-table-state-form>",
            escape(&table.accessible_label)
        );
        let mut except = vec!["search", "filters", "per_page"];
        if has_group_select {
            except.push("group");
        }
        let mut inputs = Vec::new();
        hidden_inputs(
            &table
                .wrap_table_query(state.to_query().except(&except))
                .merge(&table.foreign_query(&[&page_name])),
            None,
            &mut inputs,
        );
        write_hidden(&inputs, html);
        if !controls.is_empty() {
            let _ = write!(
                html,
                "<input type=\"hidden\" name=\"{}\" value=\"1\">",
                escape(&table.param_name(&["filters", "_"]))
            );
        }

        if result.searchable {
            let _ = write!(
                html,
                "<label class=\"cg-visually-hidden\" for=\"{table_id}-search\">{placeholder}</label><input type=\"search\" class=\"cg-field__control cg-table-toolbar__search\" id=\"{table_id}-search\" name=\"{}\" value=\"{}\" placeholder=\"{placeholder}\" maxlength=\"{MAX_SEARCH_LENGTH}\" autocomplete=\"off\">",
                escape(&table.param_name(&["search"])),
                escape(state.search.as_deref().unwrap_or_default()),
                placeholder = escape(&table.search_placeholder)
            );
        }

        if !controls.is_empty() {
            if table.filters_layout == crate::FiltersLayout::Inline {
                let _ = write!(
                    html,
                    "<div class=\"cg-table-filters cg-table-filters--inline\">{}</div>",
                    controls.concat()
                );
            } else {
                let active = result.filter_values.iter().filter(|v| v.is_some()).count();
                let _ = write!(
                    html,
                    "<details class=\"cg-dropdown cg-dropdown--end cg-dropdown--lg cg-table-filters\"{}><summary class=\"cg-action cg-dropdown-trigger cg-action--outline cg-action--neutral cg-action--md\"><span class=\"cg-action__label\">篩選</span>",
                    if result.filter_errors.iter().any(|e| !e.is_empty()) {
                        " open"
                    } else {
                        ""
                    }
                );
                if active > 0 {
                    let _ = write!(
                        html,
                        "<span class=\"cg-table-toolbar__count\">{active}</span><span class=\"cg-visually-hidden\">個篩選已啟用</span>"
                    );
                }
                let _ = write!(
                    html,
                    "</summary><div class=\"cg-dropdown__panel cg-table-filters__panel\">{}</div></details>",
                    controls.concat()
                );
            }
        }

        if has_group_select {
            let current = result.group.map_or(NO_GROUP, |g| g.name());
            let _ = write!(
                html,
                "<label class=\"cg-visually-hidden\" for=\"{table_id}-group\">分組</label><select class=\"cg-field__control cg-select cg-table-toolbar__select\" id=\"{table_id}-group\" name=\"{}\"><option value=\"{NO_GROUP}\"{}>不分組</option>",
                escape(&table.param_name(&["group"])),
                if current == NO_GROUP { " selected" } else { "" }
            );
            for group in &table.groups {
                let _ = write!(
                    html,
                    "<option value=\"{}\"{}>依{}分組</option>",
                    escape(group.name()),
                    if group.name() == current { " selected" } else { "" },
                    escape(group.get_label())
                );
            }
            html.push_str("</select>");
        }

        if has_per_page {
            let _ = write!(
                html,
                "<label class=\"cg-visually-hidden\" for=\"{table_id}-per-page\">每頁筆數</label><select class=\"cg-field__control cg-select cg-table-toolbar__select\" id=\"{table_id}-per-page\" name=\"{}\">",
                escape(&table.param_name(&["per_page"]))
            );
            for option in &table.per_page_options {
                let _ = write!(
                    html,
                    "<option value=\"{option}\"{}>每頁 {option} 筆</option>",
                    if Some(*option) == result.per_page {
                        " selected"
                    } else {
                        ""
                    }
                );
            }
            html.push_str("</select>");
        }

        html.push_str("<button type=\"submit\" class=\"cg-action cg-button cg-action--solid cg-action--primary cg-action--md\"><span class=\"cg-action__label\">套用</span></button>");
        if has_active {
            let reset = table.url_for(
                &TableState {
                    search: None,
                    filters: QueryValue::default(),
                    ..state.clone()
                },
                false,
            );
            let _ = write!(
                html,
                "<a class=\"cg-action cg-action--ghost cg-action--neutral cg-action--md\" href=\"{}\"><span class=\"cg-action__label\">重設</span></a>",
                escape(&reset)
            );
        }
        html.push_str("</form>");
    }

    if !menu_columns.is_empty() {
        let columns_name = format!("{}[]", table.param_name(&["columns"]));
        let _ = write!(
            html,
            "<details class=\"cg-dropdown cg-dropdown--end cg-dropdown--md cg-table-columns\"><summary class=\"cg-action cg-dropdown-trigger cg-action--outline cg-action--neutral cg-action--md\"><span class=\"cg-action__label\">欄位</span></summary><form class=\"cg-dropdown__panel cg-table-columns__panel\" method=\"GET\" action=\"{action}\" data-table-state-form data-table-columns-form>"
        );
        let mut inputs = Vec::new();
        hidden_inputs(
            &table
                .wrap_table_query(state.to_query().except(&["columns"]))
                .merge(&table.foreign_query(&[&page_name])),
            None,
            &mut inputs,
        );
        write_hidden(&inputs, html);
        let _ = write!(
            html,
            "<input type=\"hidden\" name=\"{}\" value=\"\"><fieldset class=\"cg-table-columns__list\"><legend class=\"cg-visually-hidden\">顯示欄位</legend>",
            escape(&columns_name)
        );
        for column in &menu_columns {
            let checked = !column.is_toggleable() || result.shown_toggleable.contains(&column.key);
            let _ = write!(
                html,
                "<div class=\"cg-table-columns__item\" data-table-menu-column=\"{}\"><label class=\"cg-choice-field__row\">",
                escape(&column.key)
            );
            if column.is_toggleable() {
                let _ = write!(
                    html,
                    "<input type=\"checkbox\" class=\"cg-choice-field__control cg-checkbox\" data-table-column-toggle name=\"{}\" value=\"{}\"{}>",
                    escape(&columns_name),
                    escape(&column.key),
                    if checked { " checked" } else { "" }
                );
            }
            let label = column.label_markup();
            let _ = write!(html, "<span class=\"cg-field__label\">{label}</span></label>");
            if reorder_columns {
                let _ = write!(
                    html,
                    "<span class=\"cg-table-columns__move\" hidden data-table-column-move><button type=\"button\" class=\"cg-table__icon-button\" data-direction=\"-1\"><span aria-hidden=\"true\">↑</span><span class=\"cg-visually-hidden\">上移 {label}</span></button><button type=\"button\" class=\"cg-table__icon-button\" data-direction=\"1\"><span aria-hidden=\"true\">↓</span><span class=\"cg-visually-hidden\">下移 {label}</span></button></span>"
                );
            }
            html.push_str("</div>");
        }
        html.push_str("</fieldset><button type=\"submit\" class=\"cg-action cg-button cg-action--solid cg-action--primary cg-action--sm\"><span class=\"cg-action__label\">套用</span></button></form></details>");
    }
    html.push_str("</div>");

    if !indicators.is_empty() {
        html.push_str("<ul class=\"cg-table-indicators\" aria-label=\"目前篩選\">");
        for (label, url) in &indicators {
            let _ = write!(
                html,
                "<li class=\"cg-table-indicators__item\"><span>{label}</span><a class=\"cg-table-indicators__remove\" href=\"{}\"><span aria-hidden=\"true\">×</span><span class=\"cg-visually-hidden\">移除篩選 {label}</span></a></li>",
                escape(url),
                label = escape(label)
            );
        }
        html.push_str("</ul>");
    }
}
