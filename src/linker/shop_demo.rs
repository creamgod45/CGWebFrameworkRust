//! PHP `App\Http\LinkerComponents\ShopDemoLinker`: the product page's server-side stock and
//! delivery estimate. The product and its stock live in the Linker instance; the browser only
//! sends the delivery zone and quantity, so editing the DOM can't swap the product or the stock.

use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const ZONES: [(&str, &str, &str); 5] = [
    ("north", "北部", "1–2 個工作天"),
    ("central", "中部", "2–3 個工作天"),
    ("south", "南部", "2–3 個工作天"),
    ("east", "東部", "3–4 個工作天"),
    ("islands", "離島", "4–6 個工作天"),
];

#[derive(Default, Serialize, Deserialize)]
pub struct ShopDemoLinker {
    slug: String,
    product_name: String,
    stock: i64,
    last_estimate: Option<Value>,
}

/// An integer or an integer string (PHP's `integer` rule).
fn integer(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

impl LinkerComponent for ShopDemoLinker {
    const ALIAS: &'static str = "shopDemo";
    const METHODS: &'static [&'static str] = &["estimate"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/shop-demo/products/*"];

    async fn mount(&mut self, _: &LinkerContext, params: &Args) -> laravel::Result<()> {
        self.slug = params
            .get("slug")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        self.product_name = params.get("name").and_then(Value::as_str).unwrap_or("商品").to_owned();
        self.stock = integer(params.get("stock")).unwrap_or(0).max(0);
        Ok(())
    }

    async fn call(&mut self, _: &LinkerContext, _method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        // #[Validate(['delivery_zone' => 'required|in:…', 'stock_quantity' => 'required|integer|min:1|max:10'])]
        let zone = args
            .get("delivery_zone")
            .and_then(Value::as_str)
            .and_then(|key| ZONES.iter().find(|(k, _, _)| *k == key));
        let quantity = integer(args.get("stock_quantity")).filter(|q| (1..=10).contains(q));
        let mut errors = Vec::new();
        if zone.is_none() {
            errors.push(("delivery_zone", "請選擇有效的配送區域。"));
        }
        if quantity.is_none() {
            errors.push(("stock_quantity", "試算數量必須介於 1 到 10。"));
        }
        let (Some((zone_key, zone_label, delivery)), Some(quantity)) = (zone, quantity) else {
            return Ok(LinkerResponse::validation(errors));
        };

        let stock = self.stock;
        let available = quantity <= stock;
        let inventory = if available {
            format!("庫存充足：可供應 {quantity} 件，倉庫尚有 {stock} 件。")
        } else {
            format!("目前僅剩 {stock} 件，無法一次供應 {quantity} 件。")
        };
        let delivery = if available {
            format!("配送至{zone_label}，預計 {delivery} 送達。")
        } else {
            "請降低數量或聯絡客服安排到貨通知。".to_owned()
        };
        self.last_estimate = Some(json!({ "quantity": quantity, "zone": zone_key, "available": available }));

        Ok(LinkerResponse::ok()
            .data("inventoryMessage", inventory)
            .data("deliveryMessage", delivery)
            .data("available", available)
            .then(if available {
                Action::toast("success", "庫存與配送時間已更新")
            } else {
                Action::toast("warning", "需求數量超過目前庫存")
            }))
    }
}
