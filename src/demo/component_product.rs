//! PHP `App\Demo\ComponentProductDemo`: a product page built entirely from the component graph
//! (Component → Schema → Page → Cluster) behind `/component-product-demo`.

use cg_component::runtime::Allow;
use cg_component::table::{Column, Table};
use cg_component::{
    Accordion, AccordionItem, Actions, Alert, Badge, BreadcrumbItem, Breadcrumbs, Button, ButtonType, Card, CardColor,
    Cluster, Color, Direction, FeedbackType, FieldSet, Footer, Gap, Header, Heading, Hero, Icon, IconPosition, Image,
    Link, Modal, Navigation, NavigationItem, Page, Quote, Schema, SegmentedControl, Select, Size, Stack, TextArea,
    Toggle, ToggleColor, Variant,
};
use serde_json::json;

fn page_url(base: &str, page: &str) -> String {
    format!("{base}?page={page}")
}

/// PHP `ComponentProductDemo::make()`.
#[must_use]
pub fn make(active: &str, base: &str) -> Cluster {
    Cluster::new("Luma Studio 商品導覽")
        .key("luma-product")
        .class("cg-product-cluster")
        .pages([overview(base), details(base), buy(base)])
        .active_page(active)
}

fn overview(base: &str) -> Page {
    let purchase = Modal::new("aurora-quick-buy")
        .title("Aurora 已加入選購清單")
        .description("這是展示互動，不會建立訂單或寫入資料庫。")
        .push(
            Alert::new("曜石黑・單燈組，預估 2 個工作天內出貨。")
                .title("選購項目已保留")
                .kind(FeedbackType::Success),
        )
        .push(
            Card::new("NT$ 6,980")
                .description("含兩年保固與全台免運")
                .body(Badge::new("Demo only").color(Color::Info)),
        )
        .footer(
            Actions::new()
                .push(
                    Button::new("繼續瀏覽")
                        .variant(Variant::Ghost)
                        .color(Color::Neutral)
                        .closes_modal("aurora-quick-buy"),
                )
                .push(
                    Link::new("前往配置", page_url(base, "buy"))
                        .icon("chevron-right")
                        .icon_position(IconPosition::After),
                ),
        );

    Page::new("Aurora 智慧光域燈")
        .key("overview")
        .url(page_url(base, "overview"))
        .class("cg-product-page")
        .render_object("aurora-product-overview", &[Allow::StateRead, Allow::StateWrite])
        .schema(
            Schema::entries()
                .push(header("overview", base))
                .push(breadcrumbs("產品總覽"))
                .push(
                    Hero::new("讓光，跟著你的生活改變")
                        .eyebrow("Aurora Light 01 · 2026 新品")
                        .description(
                            "從專注工作到深夜閱讀，Aurora 以環境感測和柔和的全光譜照明，自動找到剛好的亮度與色溫。",
                        )
                        .heading_level(2)
                        .size("lg")
                        .tone("dark")
                        .class("cg-product-hero")
                        .body(
                            Stack::new()
                                .push(Badge::new("全光譜 CRI 98").color(Color::Success).icon("check"))
                                .push(Badge::new("Matter 智慧家庭").color(Color::Info))
                                .push(Badge::new("兩年保固").color(Color::Warning))
                                .direction(Direction::Row)
                                .wrap(true)
                                .gap(Gap::Sm),
                        )
                        .media(
                            Image::new("/images/demo/aurora-lamp.svg", "Aurora 曜石黑智慧光域燈")
                                .dimensions(Some(960), Some(720))
                                .fit("cover")
                                .eager(true),
                        )
                        .action(
                            purchase
                                .open_button("快速選購 · NT$ 6,980")
                                .size(Size::Lg)
                                .icon("check"),
                        )
                        .action(
                            Link::new("查看完整規格", page_url(base, "details"))
                                .size(Size::Lg)
                                .variant(Variant::Outline)
                                .color(Color::Neutral),
                        ),
                )
                .push(
                    Alert::new("本週下單享全台免運，並附贈磁吸式桌面理線器。")
                        .key("shipping-offer")
                        .title("限時預購禮遇")
                        .icon(Icon::new("info"))
                        .dismissible("關閉通知"),
                )
                .push(
                    Stack::new()
                        .push(feature_card(
                            "01",
                            "自然光演算法",
                            "每分鐘讀取環境光，平順調整亮度與色溫，不讓變化打斷專注。",
                            Color::Success,
                        ))
                        .push(feature_card(
                            "02",
                            "零眩光結構",
                            "深藏式光源與微稜鏡導光板，讓桌面明亮、眼睛看不到刺眼光點。",
                            Color::Info,
                        ))
                        .push(feature_card(
                            "03",
                            "一盞燈，多種節奏",
                            "旋鈕快速切換專注、閱讀、放鬆三種場景，也能在手機上自訂。",
                            Color::Warning,
                        ))
                        .class("cg-product-feature-grid")
                        .gap(Gap::Lg),
                )
                .push(
                    Quote::new("它不是房間裡最搶眼的東西，卻讓每件東西都變得更好看。")
                        .author("Mina Chen，空間設計師")
                        .source("Luma Field Notes", None)
                        .size("lg")
                        .align("center"),
                )
                .push(purchase)
                .push(footer(base))
                .key("product-overview"),
        )
}

fn details(base: &str) -> Page {
    let specifications = [
        ("光源", "全光譜 LED・CRI 98・RG0 無藍光危害"),
        ("亮度", "120–1,100 lm，無段調光"),
        ("色溫", "2,200K–6,500K"),
        ("連線", "Matter over Wi-Fi・Bluetooth 5.3"),
        ("尺寸", "底座 18 cm・燈臂最高 72 cm"),
        ("功耗", "最高 18W・待機低於 0.5W"),
    ];

    Page::new("規格與設計")
        .key("details")
        .url(page_url(base, "details"))
        .class("cg-product-page")
        .schema(
            Schema::entries()
                .push(header("details", base))
                .push(breadcrumbs("規格與設計"))
                .push(
                    Hero::new("精準工程，藏在安靜的輪廓裡")
                        .eyebrow("Design details")
                        .description("鋁合金一體成形燈臂、可替換光源模組，以及歷經 20,000 次測試的無段轉軸。")
                        .heading_level(2)
                        .size("sm")
                        .tone("muted"),
                )
                .push(
                    Stack::new()
                        .push(
                            Card::new("核心規格").description("Aurora Light 01 技術資料").body(
                                Table::new([Column::new("item", "項目").into(), Column::new("value", "規格").into()])
                                    .records(
                                        specifications
                                            .iter()
                                            .map(|(item, value)| json!({ "item": item, "value": value })),
                                    )
                                    .row_key("item")
                                    .label("Aurora 技術規格")
                                    .striped()
                                    .compact(),
                            ),
                        )
                        .push(
                            Card::new("常見問題").description("從安裝到日常使用").body(
                                Accordion::new([
                                    AccordionItem::new("setup", "需要專業安裝嗎？")
                                        .content(text(
                                            "不需要。插上電源後即可使用旋鈕控制；連接 App 僅用於進階場景與韌體更新。",
                                        ))
                                        .open(true),
                                    AccordionItem::new("matter", "可以接入現有智慧家庭嗎？")
                                        .content(text("支援 Matter，可加入 Apple Home、Google Home 及其他相容平台。")),
                                    AccordionItem::new("repair", "光源模組可以維修嗎？")
                                        .content(text("可以。燈頭採模組化設計，保固後仍可單獨更換，不必淘汰整盞燈。")),
                                ])
                                .single(true)
                                .label("Aurora 常見問題"),
                            ),
                        )
                        .class("cg-product-detail-grid")
                        .gap(Gap::Lg),
                )
                .push(
                    Alert::callout("包裝不使用保麗龍，紙材通過 FSC 認證；鋁件可拆解回收。")
                        .title("為更長的產品生命週期設計")
                        .kind(FeedbackType::Success),
                )
                .push(footer(base))
                .key("product-details"),
        )
}

fn buy(base: &str) -> Page {
    let confirmation = Modal::new("aurora-cart")
        .title("配置完成")
        .description("購物袋功能尚未連接，此視窗用來展示 Action 與 Modal 的組合。")
        .body(
            Card::new("Aurora Light 01 · NT$ 6,980")
                .description("實際產品中，這裡可接 Linker 執行庫存確認與購物袋更新。")
                .color(CardColor::Success),
        )
        .footer(
            Actions::new()
                .push(
                    Button::new("返回調整")
                        .variant(Variant::Ghost)
                        .color(Color::Neutral)
                        .closes_modal("aurora-cart"),
                )
                .push(Button::new("完成").closes_modal("aurora-cart")),
        );

    Page::new("選購 Aurora")
        .key("buy")
        .url(page_url(base, "buy"))
        .class("cg-product-page")
        .render_object("aurora-product-buy", &[Allow::StateRead, Allow::StateWrite])
        .schema(
            Schema::entries()
                .push(header("buy", base))
                .push(breadcrumbs("選購配置"))
                .push(
                    Hero::new("打造你的 Aurora")
                        .eyebrow("Configure yours")
                        .description("選擇顏色、套裝與服務。所有欄位都是可重用的 Field Component。")
                        .heading_level(2)
                        .size("sm")
                        .tone("primary"),
                )
                .key("buy-intro"),
        )
        .schema(
            Schema::form()
                .push(
                    FieldSet::new("外觀與套裝")
                        .push(
                            SegmentedControl::new("finish")
                                .label("燈具顏色")
                                .options([("obsidian", "曜石黑"), ("moon", "月岩白"), ("forest", "森林綠")])
                                .selected("obsidian")
                                .block(true),
                        )
                        .push(
                            Select::new("bundle")
                                .label("選擇套裝")
                                .options([
                                    ("solo", "單燈組 · NT$ 6,980"),
                                    ("focus", "專注組（含桌墊）· NT$ 7,680"),
                                    ("duo", "雙燈組 · NT$ 12,980"),
                                ])
                                .selected("solo"),
                        )
                        .push(
                            Toggle::new("warranty")
                                .label("加購三年延長保固 · NT$ 890")
                                .helper_text("涵蓋光源、轉軸與電源模組。")
                                .color(ToggleColor::Success),
                        )
                        .push(
                            Toggle::new("gift_wrap")
                                .label("使用送禮包裝")
                                .helper_text("使用無塑膠包材，附上一張空白卡片。"),
                        )
                        .push(
                            TextArea::new("note")
                                .label("給收件人的話")
                                .placeholder("最多 120 字，會印在隨附卡片上。")
                                .rows(3)
                                .max_length(120),
                        )
                        .key("aurora-options")
                        .description("價格會在真正接上 Linker 後依選項即時更新。")
                        .columns(2),
                )
                .push(
                    Button::new("加入購物袋 · NT$ 6,980")
                        .button_type(ButtonType::Button)
                        .size(Size::Lg)
                        .icon("check")
                        .opens_modal("aurora-cart"),
                )
                .key("aurora-purchase-form")
                .method("GET")
                .csrf(None)
                .class("cg-product-purchase-form"),
        )
        .schema(
            Schema::entries()
                .push(
                    Alert::new("這是前端展示流程，不會收集、送出或保存你填寫的內容。")
                        .title("Demo 安全邊界")
                        .kind(FeedbackType::Info),
                )
                .push(confirmation)
                .push(footer(base))
                .key("buy-outro"),
        )
}

fn text(text: &str) -> cg_component::Content {
    cg_component::Content::from(text)
}

fn header(active: &str, base: &str) -> Header {
    let item = |key: &str, label: &str| {
        NavigationItem::new(key, label)
            .url(&page_url(base, key))
            .current(active == key)
    };
    Header::new()
        .brand("LUMA / STUDIO", Some(&page_url(base, "overview")))
        .push(
            Navigation::new([item("overview", "產品"), item("details", "規格"), item("buy", "選購")])
                .key("product-navigation")
                .orientation("horizontal")
                .label("商品導覽"),
        )
        .action(
            Link::new("NT$ 6,980", page_url(base, "buy"))
                .variant(Variant::Ghost)
                .color(Color::Neutral),
        )
        .sticky(true)
}

fn breadcrumbs(current: &str) -> Breadcrumbs {
    Breadcrumbs::new([
        BreadcrumbItem::new("home", "首頁").url("/"),
        BreadcrumbItem::new("lighting", "燈具").url("#lighting"),
        BreadcrumbItem::new("current", current).current(true),
    ])
    .label("商品階層")
}

fn feature_card(number: &str, title: &str, description: &str, color: Color) -> Card {
    let card_color = match color {
        Color::Success => CardColor::Success,
        Color::Info => CardColor::Info,
        _ => CardColor::Warning,
    };
    Card::new(title)
        .description(description)
        .body(Badge::new(number).color(color).size(Size::Lg))
        .color(card_color)
}

fn footer(base: &str) -> Footer {
    Footer::new()
        .copyright("© 2026 Luma Studio · Component Framework Demo")
        .push(
            Heading::new("Luma Studio")
                .level(3)
                .size("md")
                .description("為長時間生活與工作設計的光。"),
        )
        .push(
            Heading::new("免運與試用")
                .level(3)
                .size("md")
                .description("全台免運，收到商品後 30 天內可申請退貨。"),
        )
        .push(
            Heading::new("產品支援")
                .level(3)
                .size("md")
                .description("兩年有限保固，模組化零件可維修與替換。"),
        )
        .action(
            Link::new("產品規格", page_url(base, "details"))
                .variant(Variant::Ghost)
                .color(Color::Neutral),
        )
        .action(Link::new("開始選購", page_url(base, "buy")).variant(Variant::Outline))
        .variant("dark")
}
