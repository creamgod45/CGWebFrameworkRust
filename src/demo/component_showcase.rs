//! PHP `App\Component\Catalog\ComponentShowcase` (with `BuiltinComponents` and
//! `ComponentCategory`): the Component → Schema → Page → Cluster integration example behind
//! `/component-catalog`.

use cg_component::{
    Alert, Badge, Button, ButtonType, Card, Cluster, Color, Direction, FeedbackType, FieldSet, Gap, Modal, Page,
    ProgressBar, ProgressColor, Schema, SegmentedControl, Select, Stack, TextArea, TextInput, Toggle,
};

/// One registered component: `(id, label, category)` (PHP `BuiltinComponents::COMPONENTS`).
const COMPONENTS: &[(&str, &str, &str)] = &[
    ("icon", "Icon", "primitive"),
    ("heading", "Heading", "primitive"),
    ("image", "Image", "primitive"),
    ("badge", "Badge", "primitive"),
    ("label", "Label", "primitive"),
    ("separator", "Separator", "primitive"),
    ("stack", "Stack", "primitive"),
    ("button", "Button", "action"),
    ("button-group", "ButtonGroup", "action"),
    ("dropdown-menu", "DropdownMenu", "action"),
    ("link", "Link", "action"),
    ("checkbox", "Checkbox", "field"),
    ("color-picker", "ColorPicker", "field"),
    ("combobox", "Combobox", "field"),
    ("date-input", "DateInput", "field"),
    ("date-picker", "DatePicker", "field"),
    ("file-upload", "FileUpload", "field"),
    ("radio-button", "RadioButton", "field"),
    ("rating", "Rating", "field"),
    ("rich-text-editor", "RichTextEditor", "field"),
    ("search-input", "SearchInput", "field"),
    ("segmented-control", "SegmentedControl", "field"),
    ("select", "Select", "field"),
    ("slider", "Slider", "field"),
    ("text-area", "TextArea", "field"),
    ("text-input", "TextInput", "field"),
    ("toggle", "Toggle", "field"),
    ("chart", "Chart", "data"),
    ("accordion", "Accordion", "data"),
    ("item-list", "ItemList", "data"),
    ("table", "Table", "data"),
    ("tabs", "Tabs", "data"),
    ("tree-view", "TreeView", "data"),
    ("alert", "Alert", "feedback"),
    ("callout", "Callout", "feedback"),
    ("toast", "Toast", "feedback"),
    ("breadcrumbs", "Breadcrumbs", "navigation"),
    ("navigation", "Navigation", "navigation"),
    ("pagination", "Pagination", "navigation"),
    ("progress-bar", "ProgressBar", "status"),
    ("progress-indicator", "ProgressIndicator", "status"),
    ("skeleton", "Skeleton", "status"),
    ("spinner", "Spinner", "status"),
    ("stepper", "Stepper", "status"),
    ("avatar", "Avatar", "content"),
    ("card", "Card", "content"),
    ("carousel", "Carousel", "content"),
    ("file", "File", "content"),
    ("quote", "Quote", "content"),
    ("sound", "Sound", "content"),
    ("video", "Video", "content"),
    ("drawer", "Drawer", "overlay"),
    ("modal", "Modal", "overlay"),
    ("popover", "Popover", "overlay"),
    ("tooltip", "Tooltip", "overlay"),
    ("field-set", "FieldSet", "structure"),
    ("footer", "Footer", "structure"),
    ("header", "Header", "structure"),
    ("hero", "Hero", "structure"),
    ("skip-link", "SkipLink", "accessibility"),
    ("visually-hidden", "VisuallyHidden", "accessibility"),
];

fn components() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    COMPONENTS.iter()
}

/// PHP `ComponentCategory::label()`.
fn category_label(category: &str) -> &'static str {
    match category {
        "primitive" => "基礎呈現",
        "action" => "動作",
        "field" => "輸入欄位",
        "data" => "資料組合",
        "feedback" => "回饋",
        "navigation" => "導覽",
        "status" => "狀態與流程",
        "content" => "內容與媒體",
        "overlay" => "浮動介面",
        "structure" => "頁面結構",
        _ => "可及性",
    }
}

fn page_url(base: &str, page: &str) -> String {
    format!("{base}?page={page}")
}

/// PHP `ComponentShowcase::make()`.
#[must_use]
pub fn make(active: &str, base: &str) -> Cluster {
    Cluster::new("CG Component Framework")
        .key("component-framework")
        .pages([overview(base), fields(base), interactions(base), catalog(base)])
        .active_page(active)
}

fn overview(base: &str) -> Page {
    let count = components().count();
    Page::new("架構總覽")
        .key("overview")
        .url(page_url(base, "overview"))
        .schema(
            Schema::entries()
                .push(
                    Alert::new(format!("Catalog 已顯式註冊 {count} 個公開元件。"))
                        .title("Component → Schema → Page → Cluster")
                        .kind(FeedbackType::Success),
                )
                .push(
                    Card::new("成熟框架的組合邊界")
                        .description("最小元件保持單一職責，上層集合只負責型別、排序與生命週期。")
                        .body(
                            Stack::new()
                                .push(Badge::new("Component").color(Color::Primary))
                                .push(Badge::new("Form / Actions / Entries").color(Color::Info))
                                .push(Badge::new("Page").color(Color::Warning))
                                .push(Badge::new("Cluster").color(Color::Success))
                                .direction(Direction::Row)
                                .wrap(true)
                                .gap(Gap::Sm),
                        ),
                )
                .push(
                    ProgressBar::new("公開元件註冊完整度")
                        .value(100.0)
                        .show_label(true)
                        .color(ProgressColor::Success),
                )
                .key("overview-entries"),
        )
}

fn fields(base: &str) -> Page {
    Page::new("表單組合")
        .key("fields")
        .url(page_url(base, "fields"))
        .schema(
            Schema::form()
                .push(
                    FieldSet::new("專案設定")
                        .push(
                            TextInput::new("project_name")
                                .label("專案名稱")
                                .placeholder("例如：Customer Portal")
                                .required(true),
                        )
                        .push(
                            Select::new("locale")
                                .label("預設語系")
                                .options([("zh-TW", "繁體中文"), ("en", "English")])
                                .selected("zh-TW"),
                        )
                        .push(
                            SegmentedControl::new("density")
                                .label("介面密度")
                                .options([("comfortable", "舒適"), ("compact", "緊湊")])
                                .selected("comfortable")
                                .block(true),
                        )
                        .push(Toggle::new("notifications").label("啟用狀態通知").checked(true))
                        .push(TextArea::new("notes").label("備註").rows(3))
                        .key("project-settings")
                        .description("同一個 Form 可自由堆疊任意數量的 Field Component。")
                        .columns(2),
                )
                .push(Button::new("儲存設定").button_type(ButtonType::Button).icon("check"))
                .key("showcase-form")
                .method("GET")
                .csrf(None),
        )
}

fn interactions(base: &str) -> Page {
    let modal = Modal::new("catalog-architecture")
        .title("互動仍是 opt-in")
        .description("只有明確宣告的元件才會掛載客戶端 state、Linker 或 renderBlade。")
        .body(cg_component::Content::from(
            "靜態 Component 預設不建立伺服器 instance，也不產生額外請求。",
        ));
    Page::new("動作與互動")
        .key("interactions")
        .url(page_url(base, "interactions"))
        .schema(
            Schema::entries()
                .push(
                    Card::new("漸進增強互動")
                        .description("Modal 開關使用原生按鈕與本地狀態。")
                        .action(modal.open_button("查看互動邊界").icon("info")),
                )
                .push(modal)
                .key("interaction-entries"),
        )
}

fn catalog(base: &str) -> Page {
    // PHP all()：依 ComponentCategory 宣告順序，同類別再依 id 排序；grouped() 保留這個順序
    const ORDER: [&str; 11] = [
        "primitive",
        "action",
        "field",
        "data",
        "feedback",
        "navigation",
        "status",
        "content",
        "overlay",
        "structure",
        "accessibility",
    ];
    let mut sorted: Vec<_> = components().collect();
    sorted.sort_by_key(|(id, _, category)| (ORDER.iter().position(|c| c == category), *id));
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for (_, label, category) in sorted {
        match groups.iter_mut().find(|(name, _)| name == category) {
            Some((_, labels)) => labels.push(label),
            None => groups.push((category, vec![label])),
        }
    }
    let mut entries = Schema::entries();
    for (category, labels) in groups {
        let mut stack = Stack::new().direction(Direction::Row).wrap(true).gap(Gap::Sm);
        for label in &labels {
            stack = stack.push(Badge::new(*label));
        }
        entries = entries.push(
            Card::new(category_label(category))
                .description(format!("{} components · {category}", labels.len()))
                .body(stack),
        );
    }
    Page::new("Component Catalog")
        .key("catalog")
        .url(page_url(base, "catalog"))
        .schema(entries.key("catalog-entries"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn registers_every_php_component() {
        assert_eq!(super::components().count(), 61);
    }
}
