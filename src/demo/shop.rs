//! PHP `App\Demo\Shop\ShopDemoCatalog`, `ShopDemoCart` and `ShopDemoPageFactory`: a complete
//! shopping flow (catalog → product → cart → checkout → complete) built from the component graph.
//! The cart lives in the session; nothing is charged, mailed or shipped.

use cg_component::runtime::Allow;
use cg_component::runtime::linker::LinkerMount;
use cg_component::runtime::render::RenderMethod;
use cg_component::table::{Column, Table};
use cg_component::{
    Alert, Badge, BreadcrumbItem, Breadcrumbs, Button, ButtonGroup, ButtonType, Card, CardColor, CellAlign, Checkbox,
    Cluster, Color, Component, Direction, FeedbackType, FieldSet, Footer, Gap, Header, Heading, Hero, IconPosition,
    Image, InputType, Link, LinkerCall, Navigation, NavigationItem, Page, ProgressIndicator, Schema, SegmentedControl,
    Select, Size, Stack, TextArea, TextInput, Variant,
};
use laravel::session::Session;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The renderBlade fragment name (PHP `ShopDemoFragmentController::class`).
pub const FRAGMENT: &str = "App\\Http\\Controllers\\ShopDemoFragmentController";

const CART_KEY: &str = "shop_demo.cart";
pub const NOTICE_KEY: &str = "shop_demo.notice";
pub const ORDER_KEY: &str = "shop_demo.last_order";

pub const CATEGORIES: [(&str, &str); 4] = [
    ("all", "全部商品"),
    ("lighting", "光與空間"),
    ("work", "工作日常"),
    ("living", "生活選物"),
];

/// One catalog product.
pub struct Product {
    pub slug: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub category: &'static str,
    pub price: i64,
    pub stock: i64,
    pub image: &'static str,
    pub description: &'static str,
    pub story: &'static str,
    pub badge: &'static str,
    pub tone: &'static str,
    pub specs: [(&'static str, &'static str); 4],
}

pub const PRODUCTS: [Product; 6] = [
    Product {
        slug: "aurora-lamp",
        name: "Aurora 智慧光域燈",
        short_name: "Aurora Light 01",
        category: "lighting",
        price: 6980,
        stock: 8,
        image: "/images/demo/aurora-lamp.svg",
        description: "全光譜環境感測桌燈，自動找到剛好的亮度與色溫。",
        story: "從專注工作到深夜閱讀，Aurora 以零眩光結構和全光譜 LED，讓每一段生活都留在舒服的光裡。",
        badge: "2026 新品",
        tone: "primary",
        specs: [
            ("CRI", "98"),
            ("亮度", "120–1,100 lm"),
            ("色溫", "2,200K–6,500K"),
            ("連線", "Matter over Wi-Fi"),
        ],
    },
    Product {
        slug: "orbit-speaker",
        name: "Orbit 360 空間音響",
        short_name: "Orbit Speaker",
        category: "living",
        price: 4280,
        stock: 5,
        image: "/images/demo/orbit-speaker.svg",
        description: "小巧的 360° 聲場，讓音樂自然融入房間。",
        story: "Orbit 以向上反射結構創造均勻聲場，不必尋找皇帝位；旋鈕保留直覺操作，也支援多房間同步。",
        badge: "免運",
        tone: "info",
        specs: [
            ("輸出", "40W"),
            ("連線", "Wi-Fi 6 / Bluetooth 5.3"),
            ("續航", "18 小時"),
            ("防護", "IPX4"),
        ],
    },
    Product {
        slug: "arc-keyboard",
        name: "Arc 75 模組鍵盤",
        short_name: "Arc Keyboard",
        category: "work",
        price: 3680,
        stock: 12,
        image: "/images/demo/arc-keyboard.svg",
        description: "低調 75% 配列、熱插拔軸體與三裝置切換。",
        story: "Arc 把每日輸入需要的手感、聲音與可靠性收進俐落鋁框。所有易耗零件皆可替換，不讓鍵盤成為一次性產品。",
        badge: "熱銷",
        tone: "success",
        specs: [
            ("配列", "75% / 84 鍵"),
            ("軸體", "五腳熱插拔"),
            ("連線", "USB-C / 2.4G / Bluetooth"),
            ("續航", "最長 120 小時"),
        ],
    },
    Product {
        slug: "tide-bottle",
        name: "Tide 真空隨行瓶",
        short_name: "Tide Bottle",
        category: "living",
        price: 1280,
        stock: 24,
        image: "/images/demo/tide-bottle.svg",
        description: "陶瓷塗層內膽，不讓咖啡留下金屬味。",
        story: "一只適合通勤，也適合放在桌上的隨行瓶。寬口容易清潔，模組化上蓋可單獨替換。",
        badge: "四色可選",
        tone: "warning",
        specs: [
            ("容量", "520 ml"),
            ("保溫", "6 小時"),
            ("保冷", "12 小時"),
            ("重量", "286 g"),
        ],
    },
    Product {
        slug: "nook-chair",
        name: "Nook 閱讀休閒椅",
        short_name: "Nook Chair",
        category: "living",
        price: 12800,
        stock: 2,
        image: "/images/demo/nook-chair.svg",
        description: "包覆但不笨重，為小空間留一個舒服角落。",
        story: "Nook 用高回彈泡棉和微後仰椅背支撐長時間閱讀，椅套能拆洗，實木椅腳也可獨立維修。",
        badge: "預購",
        tone: "primary",
        specs: [
            ("尺寸", "W72 × D78 × H76 cm"),
            ("材質", "FSC 白蠟木 / 再生織物"),
            ("承重", "120 kg"),
            ("保固", "3 年"),
        ],
    },
    Product {
        slug: "pulse-clock",
        name: "Pulse 日光節律鐘",
        short_name: "Pulse Clock",
        category: "work",
        price: 2480,
        stock: 7,
        image: "/images/demo/pulse-clock.svg",
        description: "用柔和光線與震動開始一天，不再被鈴聲驚醒。",
        story: "Pulse 依設定時間提前模擬日出，搭配觸覺震動底座；夜間螢幕會完全熄滅，保留安靜睡眠環境。",
        badge: "新品",
        tone: "info",
        specs: [
            ("日出模擬", "10–45 分鐘"),
            ("鬧鐘", "光線 / 震動 / 自然音"),
            ("備援", "8 小時"),
            ("連線", "Bluetooth 5.3"),
        ],
    },
];

/* Catalog ------------------------------------------------------------------------------------ */

#[must_use]
pub fn find(slug: &str) -> Option<&'static Product> {
    PRODUCTS.iter().find(|product| product.slug == slug)
}

/// Products in a category (`all` = every product).
pub fn all(category: &str) -> impl Iterator<Item = &'static Product> + '_ {
    PRODUCTS
        .iter()
        .filter(move |product| category == "all" || product.category == category)
}

#[must_use]
pub fn has_category(category: &str) -> bool {
    CATEGORIES.iter().any(|(key, _)| *key == category)
}

fn category_label(category: &str) -> &'static str {
    CATEGORIES
        .iter()
        .find(|(key, _)| *key == category)
        .map_or(CATEGORIES[0].1, |(_, label)| label)
}

/// `NT$ 6,980` (PHP `'NT$ '.number_format($amount)`).
#[must_use]
pub fn money(amount: i64) -> String {
    format!("NT$ {}", cg_component::php::number_format(amount as f64, 0, ".", ","))
}

fn color(tone: &str) -> Color {
    tone.parse().unwrap_or(Color::Primary)
}

fn card_color(tone: &str) -> CardColor {
    tone.parse().unwrap_or(CardColor::Default)
}

/* Cart --------------------------------------------------------------------------------------- */

/// One cart line.
#[derive(Clone, Serialize, Deserialize)]
pub struct Line {
    pub slug: String,
    pub name: String,
    pub image: String,
    pub description: String,
    pub price: i64,
    pub quantity: i64,
    pub line_total: i64,
}

/// The session cart: `slug → quantity`, in insertion order (PHP `ShopDemoCart`).
pub struct Cart<'a> {
    session: &'a Session,
}

impl<'a> Cart<'a> {
    #[must_use]
    pub const fn new(session: &'a Session) -> Self {
        Self { session }
    }

    /// Known products with 1–10 pieces only.
    fn raw(&self) -> Vec<(String, i64)> {
        self.session
            .get::<Vec<(String, i64)>>(CART_KEY)
            .unwrap_or_default()
            .into_iter()
            .filter(|(slug, quantity)| find(slug).is_some() && *quantity > 0)
            .map(|(slug, quantity)| (slug, quantity.min(10)))
            .collect()
    }

    fn save(&self, cart: &[(String, i64)]) {
        self.session.put(CART_KEY, cart);
    }

    pub fn add(&self, slug: &str, quantity: i64) {
        let mut cart = self.raw();
        match cart.iter_mut().find(|(existing, _)| existing == slug) {
            Some((_, current)) => *current = (*current + quantity).min(10),
            None => cart.push((slug.to_owned(), quantity.min(10))),
        }
        self.save(&cart);
    }

    pub fn update(&self, slug: &str, quantity: i64) {
        let mut cart = self.raw();
        if quantity < 1 {
            cart.retain(|(existing, _)| existing != slug);
        } else if let Some((_, current)) = cart.iter_mut().find(|(existing, _)| existing == slug) {
            *current = quantity.min(10);
        }
        self.save(&cart);
    }

    pub fn remove(&self, slug: &str) {
        let mut cart = self.raw();
        cart.retain(|(existing, _)| existing != slug);
        self.save(&cart);
    }

    pub fn clear(&self) {
        self.session.forget(CART_KEY);
    }

    #[must_use]
    pub fn items(&self) -> Vec<Line> {
        self.raw()
            .into_iter()
            .filter_map(|(slug, quantity)| {
                let product = find(&slug)?;
                Some(Line {
                    slug,
                    name: product.name.to_owned(),
                    image: product.image.to_owned(),
                    description: product.description.to_owned(),
                    price: product.price,
                    quantity,
                    line_total: product.price * quantity,
                })
            })
            .collect()
    }

    #[must_use]
    pub fn count(&self) -> i64 {
        self.raw().iter().map(|(_, quantity)| quantity).sum()
    }

    #[must_use]
    pub fn subtotal(&self) -> i64 {
        self.items().iter().map(|line| line.line_total).sum()
    }

    /// Free from NT$ 3,000, else NT$ 120.
    #[must_use]
    pub fn shipping(&self) -> i64 {
        let subtotal = self.subtotal();
        if subtotal == 0 || subtotal >= 3000 { 0 } else { 120 }
    }

    #[must_use]
    pub fn total(&self) -> i64 {
        self.subtotal() + self.shipping()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items().is_empty()
    }
}

/// The completed order kept in the session (PHP `shop_demo.last_order`).
#[derive(Serialize, Deserialize)]
pub struct Order {
    pub number: String,
    pub name: String,
    pub email: String,
    pub delivery: String,
    pub payment: String,
    pub items: Vec<Line>,
    pub subtotal: i64,
    pub shipping: i64,
    pub total: i64,
}

/* Pages -------------------------------------------------------------------------------------- */

fn index_url(category: Option<&str>) -> String {
    category.map_or_else(|| "/shop-demo".to_owned(), |c| format!("/shop-demo?category={c}"))
}

fn product_url(slug: &str) -> String {
    format!("/shop-demo/products/{slug}")
}

fn quantities() -> Vec<(String, String)> {
    (1..=10).map(|n| (n.to_string(), n.to_string())).collect()
}

fn cluster(page: Page) -> Cluster {
    let key = page.get_key().unwrap_or_default().to_owned();
    Cluster::new("Luma Select 商店")
        .key("luma-shop")
        .class("cg-shop-cluster")
        .page(page)
        .active_page(key)
}

/// PHP `home()`.
#[must_use]
pub fn home(category: &str, cart_count: i64) -> Cluster {
    let products: Vec<&Product> = all(category).collect();
    let mut categories = ButtonGroup::new().label("商品分類").class("cg-shop-categories");
    for (key, label) in CATEGORIES {
        let url = if key == "all" {
            index_url(None)
        } else {
            index_url(Some(key))
        };
        let active = category == key;
        categories = categories.push(
            Link::new(label, url)
                .variant(if active { Variant::Solid } else { Variant::Ghost })
                .color(if active { Color::Primary } else { Color::Neutral }),
        );
    }
    let mut grid = Stack::new().class("cg-shop-product-grid").gap(Gap::Lg);
    for product in &products {
        grid = grid.push(product_card(product));
    }

    let page = Page::new("Luma Select 商品首頁")
        .key("store")
        .class("cg-shop-page")
        .schema(
            Schema::entries()
                .push(header("store", cart_count))
                .push(
                    Hero::new("為日常留下一點餘裕")
                        .eyebrow("Luma Select · thoughtful objects")
                        .description(
                            "我們挑選能長久使用、容易維修，也願意安靜待在生活裡的物件。全站滿 NT$ 3,000 免運。",
                        )
                        .heading_level(2)
                        .size("lg")
                        .tone("dark")
                        .class("cg-shop-hero")
                        .media(
                            Image::new("/images/demo/aurora-lamp.svg", "Luma Select 精選商品")
                                .dimensions(Some(960), Some(720))
                                .eager(true),
                        )
                        .action(
                            Link::new("瀏覽全部商品", "#products")
                                .size(Size::Lg)
                                .icon("chevron-down")
                                .icon_position(IconPosition::After),
                        )
                        .action(
                            Link::new("查看購物車", "/shop-demo/cart")
                                .size(Size::Lg)
                                .variant(Variant::Outline)
                                .color(Color::Neutral),
                        ),
                )
                .push(
                    Alert::new("Demo 商店使用 Session 保存購物車；結帳不會收取款項。")
                        .title("安全的完整購物流程")
                        .kind(FeedbackType::Info),
                )
                .push(
                    Heading::new(category_label(category))
                        .level(2)
                        .size("2xl")
                        .description(format!("{} 件精選商品", products.len()))
                        .attribute("id", "products")
                        .class("cg-shop-section-heading"),
                )
                .push(categories)
                .push(grid)
                .push(footer())
                .key("store-content"),
        );
    cluster(page)
}

/// PHP `product()`; `linker` is the mounted estimator for signed-in users.
#[must_use]
pub fn product(product: &Product, cart_count: i64, csrf: &str, linker: Option<&LinkerMount>) -> Cluster {
    let spec_rows = product
        .specs
        .iter()
        .map(|(name, value)| json!({ "name": name, "value": value }));
    let target = format!("#shop-recommendations-{}", product.slug);
    let recommend = |label: &str, intent: &str| {
        Button::new(label).render_blade(
            FRAGMENT,
            RenderMethod::Components,
            &[("current", product.slug), ("intent", intent)],
            Some(&target),
        )
    };
    let mut recommendations = Stack::new()
        .attribute("id", format!("shop-recommendations-{}", product.slug))
        .class("cg-shop-recommendation-target")
        .gap(Gap::Lg);
    for component in recommendation_components(product.slug, "focus") {
        recommendations = recommendations.push(component);
    }

    let mut page = Page::new(product.name)
        .key("product")
        .class("cg-shop-page")
        .render_object(&format!("shop-product-{}", product.slug), &[Allow::Render])
        .schema(
            Schema::entries()
                .push(header("store", cart_count))
                .push(breadcrumbs(&[(product.name, None)]))
                .push(
                    Hero::new(product.name)
                        .eyebrow(format!("{} · {}", product.short_name, category_label(product.category)))
                        .description(product.story)
                        .heading_level(2)
                        .size("lg")
                        .tone("muted")
                        .class("cg-shop-product-hero")
                        .body(
                            Stack::new()
                                .push(Badge::new(product.badge).color(color(product.tone)))
                                .push(Badge::new("兩年保固").color(Color::Success).icon("check"))
                                .push(Badge::new("30 天鑑賞").color(Color::Info))
                                .direction(Direction::Row)
                                .wrap(true)
                                .gap(Gap::Sm),
                        )
                        .media(
                            Image::new(product.image, product.name)
                                .dimensions(Some(960), Some(720))
                                .eager(true),
                        ),
                )
                .key("product-intro"),
        )
        .schema(
            Schema::form()
                .push(
                    Heading::new(money(product.price))
                        .level(2)
                        .size("2xl")
                        .description("含稅價格；滿 NT$ 3,000 免運"),
                )
                .push(
                    Select::new("quantity")
                        .label("數量")
                        .options(quantities())
                        .selected(1)
                        .required(true),
                )
                .push(
                    Button::new("加入購物車")
                        .button_type(ButtonType::Submit)
                        .size(Size::Lg)
                        .icon("check"),
                )
                .key(format!("add-{}", product.slug))
                .action(&format!("/shop-demo/cart/{}/add", product.slug))
                .method("POST")
                .csrf(Some(csrf))
                .class("cg-shop-add-form"),
        )
        .schema(
            Schema::entries()
                .push(
                    Stack::new()
                        .push(
                            Card::new("產品規格").body(
                                Table::new([Column::new("name", "項目").into(), Column::new("value", "規格").into()])
                                    .records(spec_rows)
                                    .row_key("name")
                                    .label(&format!("{}產品規格", product.name))
                                    .compact()
                                    .striped(),
                            ),
                        )
                        .push(
                            Card::new("購買保障").description("安心試用，長久維修").body(
                                Stack::new()
                                    .push(
                                        Heading::new("30 天鑑賞期")
                                            .level(3)
                                            .size("md")
                                            .description("保持商品完整即可申請退貨。"),
                                    )
                                    .push(
                                        Heading::new("兩年有限保固")
                                            .level(3)
                                            .size("md")
                                            .description("涵蓋功能性零件與製造瑕疵。"),
                                    )
                                    .push(
                                        Heading::new("可維修設計")
                                            .level(3)
                                            .size("md")
                                            .description("保固後仍提供替換零件與維修服務。"),
                                    )
                                    .gap(Gap::Lg),
                            ),
                        )
                        .class("cg-shop-detail-grid")
                        .gap(Gap::Lg),
                )
                .key("product-details"),
        )
        .schema(
            Schema::entries()
                .push(
                    Heading::new("伺服器互動實驗室")
                        .level(2)
                        .size("2xl")
                        .description("同一套元件 API，分別示範 Linker 的業務往返與 renderBlade 的 HTML 局部更新。"),
                )
                .key("interaction-intro")
                .class("cg-shop-interaction-section"),
        );

    page = match linker {
        Some(mount) => page.schema(linker_estimator(product, mount)),
        None => page.schema(
            Schema::entries()
                .push(
                    Card::new("Linker 即時庫存與配送")
                        .description("Stateful RPC · server state · typed pipeline")
                        .body(
                            Alert::callout(
                                "Linker instance 依登入使用者隔離。登入後回到這個商品頁，即可實際操作庫存與配送試算。",
                            )
                            .title("Linker 需要登入身分")
                            .kind(FeedbackType::Info)
                            .action(
                                Link::new("登入啟用 Linker", "/login")
                                    .icon("chevron-right")
                                    .icon_position(IconPosition::After),
                            ),
                        ),
                )
                .key("linker-guest")
                .class("cg-shop-interaction-section"),
        ),
    };

    let page = page.schema(
        Schema::entries()
            .push(
                Card::new("renderBlade 情境推薦")
                    .description("Server-rendered HTML · allowlisted controller · fragment replacement")
                    .body(
                        Stack::new()
                            .push(
                                Heading::new("你現在想改善哪一段日常？")
                                    .level(3)
                                    .size("lg")
                                    .description("切換情境時只替換下方推薦區，頁面、購物車與選項狀態都不會重載。"),
                            )
                            .push(
                                ButtonGroup::new()
                                    .push(recommend("專注工作", "focus").variant(Variant::Outline))
                                    .push(
                                        recommend("放鬆生活", "unwind")
                                            .variant(Variant::Outline)
                                            .color(Color::Info),
                                    )
                                    .push(
                                        recommend("給我驚喜", "discover")
                                            .variant(Variant::Ghost)
                                            .color(Color::Neutral),
                                    )
                                    .label("推薦情境"),
                            )
                            .push(recommendations)
                            .gap(Gap::Lg),
                    )
                    .class("cg-shop-render-card"),
            )
            .push(footer())
            .key("render-blade-demo")
            .class("cg-shop-interaction-section"),
    );
    cluster(page)
}

/// The renderBlade fragment's components, shared with the first render (PHP
/// `recommendationComponents`).
#[must_use]
pub fn recommendation_components(current: &str, intent: &str) -> Vec<Box<dyn Component>> {
    let category = match intent {
        "focus" => "work",
        "unwind" => "living",
        _ => "all",
    };
    let (title, description) = match intent {
        "focus" => ("專注工作", "俐落、安靜，適合進入專注節奏的搭配。"),
        "unwind" => ("放鬆生活", "讓休息、閱讀與移動更舒服的日常物件。"),
        _ => ("靈感探索", "跨分類挑選，也許會遇見原本沒想到的組合。"),
    };
    // PHP $preferred + $fallback：先放同情境的，再用其他商品補滿三件（鍵不重複）
    let mut picked: Vec<&Product> = all(category).filter(|p| p.slug != current).collect();
    for product in all("all").filter(|p| p.slug != current) {
        if !picked.iter().any(|existing| existing.slug == product.slug) {
            picked.push(product);
        }
    }
    let mut grid = Stack::new().class("cg-shop-recommendation-grid").gap(Gap::Lg);
    for product in picked.into_iter().take(3) {
        grid = grid.push(product_card(product));
    }
    vec![
        Box::new(Heading::new(title).level(3).size("lg").description(description)),
        Box::new(grid),
    ]
}

fn linker_estimator(product: &Product, mount: &LinkerMount) -> Schema {
    let init = json!({
        "delivery_zone": "north",
        "stock_quantity": "1",
        "inventoryMessage": "選擇配送區域與數量後開始試算",
        "deliveryMessage": "結果由伺服器驗證後寫回此物件的 state scope",
    });
    Schema::form()
        .push(
            Card::new("Linker 即時庫存與配送")
                .description("Stateful RPC · server state · validation · typed pipeline")
                .body(
                    Stack::new()
                        .push(
                            Select::new("delivery_zone")
                                .label("配送區域")
                                .options([
                                    ("north", "北部"),
                                    ("central", "中部"),
                                    ("south", "南部"),
                                    ("east", "東部"),
                                    ("islands", "離島"),
                                ])
                                .selected("north")
                                .state("delivery_zone")
                                .required(true),
                        )
                        .push(
                            Select::new("stock_quantity")
                                .label("試算數量")
                                .options(quantities())
                                .selected(1)
                                .state("stock_quantity")
                                .required(true),
                        )
                        .push(
                            Button::new("向 Linker 查詢")
                                .linker_call(LinkerCall::new("estimate").args("form"))
                                .icon("check"),
                        )
                        .push(
                            Stack::new()
                                .push(
                                    Heading::new("選擇配送區域與數量後開始試算")
                                        .level(3)
                                        .size("md")
                                        .attribute("data-state-text", "inventoryMessage"),
                                )
                                .push(
                                    Heading::new("結果由伺服器驗證後寫回此物件的 state scope")
                                        .level(4)
                                        .size("sm")
                                        .attribute("data-state-text", "deliveryMessage"),
                                )
                                .class("cg-shop-linker-result")
                                .gap(Gap::Sm),
                        )
                        .gap(Gap::Lg),
                ),
        )
        .key(format!("shop-linker-{}", product.slug))
        .linker(mount)
        .render_object(
            &format!("shop-linker-{}", product.slug),
            &[Allow::StateRead, Allow::StateWrite],
        )
        .attribute(
            "data-state-init",
            cg_component::php::json_encode(&init).replace("\\/", "/"),
        )
        .class("cg-shop-linker-form cg-shop-interaction-section")
        .csrf(None)
}

/// PHP `cart()`.
#[must_use]
pub fn cart(cart: &Cart<'_>, notice: Option<String>, csrf: &str) -> Cluster {
    let mut intro = Schema::entries()
        .push(header("cart", cart.count()))
        .push(breadcrumbs(&[("購物車", None)]))
        .push(
            Hero::new("你的購物車")
                .eyebrow("Shopping bag")
                .description("調整數量，確認後前往安全的 Demo 結帳流程。")
                .heading_level(2)
                .size("sm")
                .tone("muted"),
        );
    if let Some(message) = notice {
        intro = intro.push(Alert::new(message).title("購物車已更新").kind(FeedbackType::Success));
    }
    let mut page = Page::new("購物車")
        .key("cart")
        .class("cg-shop-page")
        .schema(intro.key("cart-intro"));

    if cart.is_empty() {
        page = page.schema(
            Schema::entries()
                .push(
                    Alert::callout("購物車裡還沒有商品。從精選系列挑一件喜歡的物件吧。")
                        .title("購物車是空的")
                        .kind(FeedbackType::Info)
                        .action(
                            Link::new("開始逛逛", "/shop-demo")
                                .icon("chevron-right")
                                .icon_position(IconPosition::After),
                        ),
                )
                .push(footer())
                .key("empty-cart"),
        );
    } else {
        for item in cart.items() {
            page = page.schema(
                Schema::form()
                    .push(
                        Card::new(item.name.clone())
                            .image(item.image.clone())
                            .description(item.description.clone())
                            .body(
                                Heading::new(money(item.line_total))
                                    .level(3)
                                    .size("lg")
                                    .description(format!("{} × {}", money(item.price), item.quantity)),
                            ),
                    )
                    .push(
                        Select::new("quantity")
                            .label("數量")
                            .options(quantities())
                            .selected(item.quantity),
                    )
                    .push(
                        ButtonGroup::new()
                            .push(
                                Button::new("更新數量")
                                    .name("action")
                                    .value("update")
                                    .button_type(ButtonType::Submit)
                                    .variant(Variant::Outline),
                            )
                            .push(
                                Button::new("移除")
                                    .name("action")
                                    .value("remove")
                                    .button_type(ButtonType::Submit)
                                    .color(Color::Danger)
                                    .variant(Variant::Ghost),
                            )
                            .label(format!("{}購物車操作", item.name)),
                    )
                    .key(format!("cart-{}", item.slug))
                    .action(&format!("/shop-demo/cart/{}", item.slug))
                    .method("POST")
                    .csrf(Some(csrf))
                    .class("cg-shop-cart-line"),
            );
        }
        page = page.schema(
            Schema::entries()
                .push(summary(cart, true))
                .push(footer())
                .key("cart-summary"),
        );
    }
    cluster(page)
}

/// PHP `checkout()`.
#[must_use]
pub fn checkout(cart: &Cart<'_>, csrf: &str) -> Cluster {
    let page = Page::new("結帳")
        .key("checkout")
        .class("cg-shop-page")
        .schema(
            Schema::entries()
                .push(header("checkout", cart.count()))
                .push(breadcrumbs(&[("購物車", Some("/shop-demo/cart")), ("結帳", None)]))
                .push(
                    Hero::new("完成訂購資料")
                        .eyebrow("Secure demo checkout")
                        .description("這是完整驗證流程，但不會要求或保存真實信用卡資料。")
                        .heading_level(2)
                        .size("sm")
                        .tone("primary"),
                )
                .push(
                    ProgressIndicator::new("結帳進度")
                        .value(66.0)
                        .show_value(true)
                        .size("lg")
                        .class("cg-shop-checkout-progress"),
                )
                .key("checkout-intro"),
        )
        .schema(
            Schema::form()
                .push(
                    FieldSet::new("收件資訊")
                        .push(
                            TextInput::new("name")
                                .label("姓名")
                                .autocomplete("name")
                                .required(true)
                                .max_length(80),
                        )
                        .push(
                            TextInput::new("email")
                                .label("Email")
                                .input_type(InputType::Email)
                                .autocomplete("email")
                                .required(true)
                                .max_length(120),
                        )
                        .push(
                            TextInput::new("phone")
                                .label("手機號碼")
                                .input_type(InputType::Tel)
                                .autocomplete("tel")
                                .required(true)
                                .max_length(30),
                        )
                        .push(
                            TextArea::new("address")
                                .label("配送地址")
                                .rows(3)
                                .required(true)
                                .max_length(200),
                        )
                        .key("shipping-address")
                        .columns(2)
                        .description("僅用於這次 Demo request 的欄位驗證。"),
                )
                .push(
                    FieldSet::new("配送與付款")
                        .push(
                            SegmentedControl::new("delivery")
                                .label("配送方式")
                                .options([("home", "宅配到府"), ("store", "超商取貨")])
                                .selected("home")
                                .block(true),
                        )
                        .push(
                            Select::new("payment")
                                .label("付款方式")
                                .options([("demo-card", "Demo 信用卡（不輸入卡號）"), ("cash", "到店付款")])
                                .selected("demo-card")
                                .required(true),
                        )
                        .push(
                            Checkbox::new("terms")
                                .label("我了解這是展示網站，不會產生真實交易")
                                .required(true)
                                .unchecked_value(None),
                        )
                        .key("payment-method")
                        .columns(2),
                )
                .push(
                    Button::new(format!("送出 Demo 訂單 · {}", money(cart.total())))
                        .button_type(ButtonType::Submit)
                        .size(Size::Lg)
                        .icon("check"),
                )
                .key("checkout-form")
                .action("/shop-demo/checkout")
                .method("POST")
                .csrf(Some(csrf))
                .class("cg-shop-checkout-form"),
        )
        .schema(
            Schema::entries()
                .push(summary(cart, false))
                .push(footer())
                .key("checkout-summary"),
        );
    cluster(page)
}

/// PHP `complete()`.
#[must_use]
pub fn complete(order: &Order) -> Cluster {
    let rows = order
        .items
        .iter()
        .map(|item| json!({ "name": item.name, "quantity": item.quantity, "total": money(item.line_total) }));
    let page = Page::new("訂單完成").key("complete").class("cg-shop-page").schema(
        Schema::entries()
            .push(header("complete", 0))
            .push(
                Hero::new("謝謝你的 Demo 訂購")
                    .eyebrow(order.number.clone())
                    .description("流程已完成，購物車也已清空；沒有款項、Email 或配送資料送往外部服務。")
                    .heading_level(2)
                    .size("md")
                    .tone("dark")
                    .align("center")
                    .action(
                        Link::new("繼續購物", "/shop-demo")
                            .size(Size::Lg)
                            .icon("chevron-right")
                            .icon_position(IconPosition::After),
                    ),
            )
            .push(
                Alert::new("訂單狀態：Demo 完成")
                    .title("流程驗證成功")
                    .kind(FeedbackType::Success),
            )
            .push(
                Card::new(format!("訂單摘要 · {}", money(order.total)))
                    .description(format!("訂單編號 {}", order.number))
                    .body(
                        Table::new([
                            Column::new("name", "商品").into(),
                            Column::new("quantity", "數量").align(CellAlign::Center).into(),
                            Column::new("total", "小計").align(CellAlign::End).into(),
                        ])
                        .records(rows)
                        .row_key("name")
                        .label("完成訂單商品")
                        .striped(),
                    ),
            )
            .push(footer())
            .key("complete-content"),
    );
    cluster(page)
}

fn product_card(product: &Product) -> Card {
    Card::new(product.name)
        .url(product_url(product.slug))
        .image(product.image)
        .description(product.description)
        .color(card_color(product.tone))
        .body(
            Stack::new()
                .push(Badge::new(product.badge).color(color(product.tone)))
                .push(
                    Heading::new(money(product.price))
                        .level(3)
                        .size("lg")
                        .description("含稅價格"),
                )
                .gap(Gap::Md),
        )
        .action(
            Link::new("查看商品", product_url(product.slug))
                .icon("chevron-right")
                .icon_position(IconPosition::After),
        )
}

fn summary(cart: &Cart<'_>, checkout: bool) -> Card {
    let shipping = if cart.shipping() == 0 {
        "免運".to_owned()
    } else {
        money(cart.shipping())
    };
    let mut card = Card::new("訂單摘要")
        .description(format!("{} 件商品", cart.count()))
        .body(
            Stack::new()
                .push(
                    Heading::new(format!("商品小計 · {}", money(cart.subtotal())))
                        .level(3)
                        .size("md"),
                )
                .push(Heading::new(format!("運費 · {shipping}")).level(3).size("md"))
                .push(
                    Heading::new(format!("總計 · {}", money(cart.total())))
                        .level(2)
                        .size("xl"),
                )
                .gap(Gap::Sm),
        )
        .class("cg-shop-summary");
    if checkout {
        card = card.action(
            Link::new("前往結帳", "/shop-demo/checkout")
                .size(Size::Lg)
                .icon("chevron-right")
                .icon_position(IconPosition::After),
        );
    }
    card
}

fn header(active: &str, cart_count: i64) -> Header {
    Header::new()
        .brand("LUMA / SELECT", Some("/shop-demo"))
        .push(
            Navigation::new([
                NavigationItem::new("store", "商品")
                    .url("/shop-demo")
                    .current(active == "store"),
                NavigationItem::new("work", "工作").url(&index_url(Some("work"))),
                NavigationItem::new("living", "生活").url(&index_url(Some("living"))),
                NavigationItem::new("cart", "購物車")
                    .url("/shop-demo/cart")
                    .badge(cart_count.to_string())
                    .current(active == "cart"),
            ])
            .key("shop-navigation")
            .orientation("horizontal")
            .label("商店導覽"),
        )
        .action(
            Link::new(format!("購物車 · {cart_count}"), "/shop-demo/cart")
                .variant(Variant::Outline)
                .color(Color::Neutral),
        )
        .sticky(true)
}

/// `[(label, url)]`; the last one is current.
fn breadcrumbs(items: &[(&str, Option<&str>)]) -> Breadcrumbs {
    let mut crumbs = vec![BreadcrumbItem::new("store", "商店").url("/shop-demo")];
    for (index, (label, url)) in items.iter().enumerate() {
        let crumb = BreadcrumbItem::new(&format!("crumb-{}", crumbs.len()), *label);
        crumbs.push(if index + 1 == items.len() {
            crumb.current(true)
        } else {
            crumb.url(url.unwrap_or("#"))
        });
    }
    Breadcrumbs::new(crumbs).label("購物流程階層")
}

fn footer() -> Footer {
    Footer::new()
        .copyright("© 2026 Luma Select · 完整購物流程 Demo")
        .push(
            Heading::new("安心選物")
                .level(3)
                .size("md")
                .description("所有商品皆提供 30 天鑑賞與清楚的維修政策。"),
        )
        .push(
            Heading::new("滿額免運")
                .level(3)
                .size("md")
                .description("單筆滿 NT$ 3,000 享全台免運。"),
        )
        .push(
            Heading::new("Demo 邊界")
                .level(3)
                .size("md")
                .description("購物車只在 Session；不付款、不寄信、不出貨。"),
        )
        .action(
            Link::new("全部商品", "/shop-demo")
                .variant(Variant::Ghost)
                .color(Color::Neutral),
        )
        .action(Link::new("購物車", "/shop-demo/cart").variant(Variant::Outline))
        .variant("dark")
}
