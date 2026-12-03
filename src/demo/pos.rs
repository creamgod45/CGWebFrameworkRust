//! PHP `App\Support\DomTransport\Pos\PosCatalogSource`: the POS demo's stores and products.
//! Live inventory comes first (active warehouses, stock above its reservation); a deterministic
//! corpus fills the rest without writing to the database.

use laravel::db::{self, col};
use serde::Serialize;

use crate::dom_transport::{Settings, crc32};
use crate::models::{InventoryProduct, Warehouse, WarehouseStock};

/// One store / warehouse option.
#[derive(Clone, Debug, Serialize)]
pub struct Store {
    pub id: String,
    pub code: String,
    pub name: String,
    pub city: String,
    pub source: &'static str,
}

/// One catalog product, as `partials/test/dom-transport-pos/catalog.html` reads it.
#[derive(Clone, Debug, Serialize)]
pub struct Product {
    pub key: String,
    pub sku: String,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub available: i64,
    pub price_cents: i64,
    pub origin: &'static str,
    pub tone: &'static str,
}

const DEMO_STORES: [(&str, &str, &str, &str); 3] = [
    ("demo-tpe", "POP-TPE", "台北快閃店", "台北"),
    ("demo-txg", "POP-TXG", "台中概念店", "台中"),
    ("demo-khh", "POP-KHH", "高雄港邊店", "高雄"),
];

const TONES: [&str; 4] = ["citrus", "berry", "ocean", "clay"];

/// Active warehouses by name, then the demo stores.
///
/// # Errors
///
/// When the query fails.
pub async fn stores() -> laravel::Result<Vec<Store>> {
    let warehouses: Vec<Warehouse> = Warehouse::query()
        .filter(Warehouse::active.eq(true))
        .order_by(col("name").asc())
        .get()
        .await?;
    let mut stores: Vec<Store> = warehouses
        .into_iter()
        .map(|w| Store {
            id: format!("warehouse-{}", w.id),
            code: w.code,
            name: w.name,
            city: w.city,
            source: "database",
        })
        .collect();
    stores.extend(DEMO_STORES.iter().map(|(id, code, name, city)| Store {
        id: (*id).to_owned(),
        code: (*code).to_owned(),
        name: (*name).to_owned(),
        city: (*city).to_owned(),
        source: "demo",
    }));
    Ok(stores)
}

/// PHP `sprintf('%u', crc32($value))`.
fn stable_number(value: &str) -> u64 {
    u64::from(crc32(value.as_bytes()))
}

/// The store's products matching `query`: live inventory, then the corpus up to the limit.
///
/// # Errors
///
/// `Ok(None)` for an unknown store (PHP's validation error); `Err` when a query fails.
pub async fn products(store: &str, query: &str, settings: &Settings) -> laravel::Result<Option<Vec<Product>>> {
    if !stores().await?.iter().any(|s| s.id == store) {
        return Ok(None);
    }
    let limit = settings.demo_catalog_items.clamp(1, 500) as usize;
    let query = query.trim();
    let mut products = match store.strip_prefix("warehouse-").and_then(|id| id.parse::<i64>().ok()) {
        Some(id) => database_products(id, query, limit).await?,
        None => Vec::new(),
    };
    for product in demo_products(store, query) {
        if products.len() >= limit {
            break;
        }
        if !products.iter().any(|p| p.sku == product.sku) {
            products.push(product);
        }
    }
    Ok(Some(products))
}

async fn database_products(warehouse: i64, query: &str, limit: usize) -> laravel::Result<Vec<Product>> {
    let mut matching = db::table("inventory_products").filter(col("active").eq(true));
    if !query.is_empty() {
        let pattern = crate::support::search::like_pattern(query);
        matching = matching.filter(
            col("sku").like_case_sensitive(&pattern)
                | col("name").like_case_sensitive(&pattern)
                | col("category").like_case_sensitive(&pattern),
        );
    }
    let stocks: Vec<WarehouseStock> = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse)
                & col("quantity").gt(col("reserved_quantity"))
                & col("inventory_product_id").is_in(matching.select(["id"])),
        )
        .order_by(col("inventory_product_id").asc())
        .limit((limit * 2) as u64)
        .get()
        .await?;

    // groupBy('inventory_product_id')：保留第一次出現的順序
    let mut groups: Vec<(i64, i64)> = Vec::new();
    for stock in &stocks {
        let available = i64::from(stock.available_quantity());
        match groups.iter_mut().find(|(id, _)| *id == stock.inventory_product_id) {
            Some((_, sum)) => *sum += available,
            None => groups.push((stock.inventory_product_id, available)),
        }
    }
    let ids: Vec<i64> = groups.iter().map(|(id, _)| *id).collect();
    let rows: Vec<InventoryProduct> = InventoryProduct::query().filter(col("id").is_in(&ids)).get().await?;
    Ok(groups
        .into_iter()
        .filter_map(|(id, available)| {
            let product = rows.iter().find(|p| p.id == id)?;
            Some(Product {
                key: format!("database-{id}"),
                sku: product.sku.clone(),
                name: product.name.clone(),
                category: product.category.clone(),
                unit: product.unit.clone(),
                available,
                price_cents: 9_900 + (stable_number(&product.sku) % 900) as i64 * 100,
                origin: "database",
                tone: TONES[(stable_number(&product.sku) % 4) as usize],
            })
        })
        .collect())
}

/// The deterministic corpus: 720 products from 12 templates.
fn demo_products<'a>(store: &'a str, query: &'a str) -> impl Iterator<Item = Product> + 'a {
    const TEMPLATES: [(&str, &str, &str, i64); 12] = [
        ("晨霧手沖咖啡豆", "咖啡吧", "包", 42_000),
        ("海鹽焦糖燕麥餅", "烘焙", "盒", 18_000),
        ("山形奶油吐司", "烘焙", "袋", 12_000),
        ("柚香氣泡飲", "飲品", "瓶", 8_500),
        ("黑糖燕麥拿鐵", "飲品", "杯", 15_000),
        ("旅行折疊水壺", "生活選物", "個", 36_000),
        ("霧灰機械鍵盤", "桌面科技", "台", 289_000),
        ("透明藍牙喇叭", "桌面科技", "台", 169_000),
        ("黃銅書籤組", "文具", "組", 22_000),
        ("再生紙點陣筆記本", "文具", "本", 9_000),
        ("森林香氣蠟燭", "居家", "罐", 48_000),
        ("午夜琺瑯馬克杯", "居家", "個", 32_000),
    ];
    let needle = query.to_lowercase();
    (0..720usize).filter_map(move |index| {
        let (base, category, unit, price) = TEMPLATES[index % TEMPLATES.len()];
        let series = index / TEMPLATES.len() + 1;
        let sku = format!("POP-{:02}-{series:03}", index % TEMPLATES.len() + 1);
        let name = format!("{base} · {series:02}");
        // mb_stripos：不分大小寫的子字串比對
        let matches = needle.is_empty()
            || [&sku, &name, category]
                .iter()
                .any(|value| value.to_lowercase().contains(&needle));
        if !matches {
            return None;
        }
        Some(Product {
            key: format!("demo-{sku}"),
            available: 4 + (stable_number(&format!("{store}{sku}")) % 93) as i64,
            price_cents: price + (series as i64 - 1) * 300,
            sku,
            name,
            category: category.to_owned(),
            unit: unit.to_owned(),
            origin: "demo",
            tone: TONES[index % TONES.len()],
        })
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn corpus_is_deterministic() {
        let first: Vec<_> = super::demo_products("demo-tpe", "").take(2).collect();
        assert_eq!(first[0].sku, "POP-01-001");
        assert_eq!(first[1].name, "海鹽焦糖燕麥餅 · 01");
        assert_eq!(first[0].price_cents, 42_000);
        assert_eq!(super::demo_products("demo-tpe", "鍵盤").count(), 60);
    }
}
