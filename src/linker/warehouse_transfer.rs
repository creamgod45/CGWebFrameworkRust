//! PHP `WarehouseTransferLinker` and `TestWarehouseTransferController`: the stateless cross-warehouse
//! transfer demo. Every call carries the whole form; the server reloads the models, validates
//! again, quotes, and writes inside a transaction with a row lock.

use cg_component::runtime::linker::{Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use cg_component::runtime::render::RenderInput;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{InventoryProduct, StockTransfer, StockTransferItem, Warehouse, WarehouseStock};
use crate::support::{currency, number_format};

/// The fragments' `data-render-name` (PHP: the controller's class name).
pub const FRAGMENTS: &str = "warehouse-transfer";

const SHIPPING_METHODS: [&str; 3] = ["standard", "express", "cold_chain"];

#[derive(Default, Serialize, Deserialize)]
pub struct WarehouseTransferLinker;

impl LinkerComponent for WarehouseTransferLinker {
    const ALIAS: &'static str = "warehouseTransfer";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["changeSource", "searchProducts", "chooseStock", "quote", "submit"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/test/stateless-transfer"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        match method {
            "changeSource" => change_source(&args).await,
            "searchProducts" => search_products(&args).await,
            "chooseStock" => choose_stock(&args).await,
            "quote" => quote(&args).await,
            _ => submit(context, &args).await,
        }
    }
}

// ---------------------------------------------------------------- methods

async fn change_source(args: &Args) -> laravel::Result<LinkerResponse> {
    let mut rules = Rules::new(args);
    let source = rules.warehouse("source_warehouse_id").await?;
    let Some(source) = source else {
        return Ok(rules.failed());
    };

    Ok(LinkerResponse::ok()
        .data("sourceWarehouseId", source)
        .data("destinationWarehouseId", Value::Null)
        .data("productQuery", "")
        .data("warehouseStockId", Value::Null)
        .data("selectedSku", "")
        .data("selectedProduct", "")
        .data("availableQuantity", 0)
        .data("quoteReady", false)
        .then(fragment(
            "#warehouse-transfer-destination",
            json!({ "mode": "destinations", "source_warehouse_id": source }),
            true,
        ))
        .then(fragment(
            "#warehouse-transfer-products",
            json!({ "mode": "products", "source_warehouse_id": source, "query": "" }),
            true,
        ))
        .then(fragment(
            "#warehouse-transfer-selected-stock",
            json!({ "mode": "selected-stock", "warehouse_stock_id": 0 }),
            true,
        )))
}

async fn search_products(args: &Args) -> laravel::Result<LinkerResponse> {
    let mut rules = Rules::new(args);
    let source = rules.warehouse("source_warehouse_id").await?;
    let query = rules.string("product_query", false, 64);
    let Some(source) = source.filter(|_| rules.passes()) else {
        return Ok(rules.failed());
    };

    let query = query.unwrap_or_default().trim().to_owned();
    let hint = if query.chars().count() < 2 {
        "請輸入至少 2 個字元"
    } else {
        ""
    };

    Ok(LinkerResponse::ok()
        .data("productQuery", &query)
        .data("searchHint", hint)
        .then(fragment(
            "#warehouse-transfer-products",
            json!({ "mode": "products", "source_warehouse_id": source, "query": query }),
            false,
        )))
}

async fn choose_stock(args: &Args) -> laravel::Result<LinkerResponse> {
    let mut rules = Rules::new(args);
    let source = rules.warehouse("source_warehouse_id").await?;
    let stock_id = rules.stock("warehouse_stock_id").await?;
    let (Some(source), Some(stock_id)) = (source, stock_id) else {
        return Ok(rules.failed());
    };

    let stock = WarehouseStock::query()
        .filter(WarehouseStock::id.eq(stock_id) & WarehouseStock::warehouse_id.eq(source))
        .first()
        .await?;
    let product = match &stock {
        Some(stock) => InventoryProduct::find(stock.inventory_product_id).await?,
        None => None,
    };
    let (Some(stock), Some(product)) = (stock, product) else {
        return Ok(LinkerResponse::validation([(
            "product_query",
            "此來源倉沒有可調撥的商品庫存。",
        )]));
    };
    if !product.active || stock.available_quantity() < 1 {
        return Ok(LinkerResponse::validation([(
            "product_query",
            "此來源倉沒有可調撥的商品庫存。",
        )]));
    }

    Ok(LinkerResponse::ok()
        .data("warehouseStockId", stock.id)
        .data("productQuery", format!("{} · {}", product.sku, product.name))
        .data("selectedSku", &product.sku)
        .data("selectedProduct", &product.name)
        .data("availableQuantity", stock.available_quantity())
        .data("selectedBatch", &stock.batch_number)
        .data("selectedUnit", &product.unit)
        .data("quoteReady", false)
        .then(fragment(
            "#warehouse-transfer-products",
            json!({ "mode": "products", "source_warehouse_id": source, "query": "" }),
            true,
        ))
        .then(fragment(
            "#warehouse-transfer-selected-stock",
            json!({ "mode": "selected-stock", "warehouse_stock_id": stock.id }),
            true,
        )))
}

async fn quote(args: &Args) -> laravel::Result<LinkerResponse> {
    let request = match TransferRequest::check(args, false).await? {
        Ok(request) => request,
        Err(response) => return Ok(response),
    };
    let stock = WarehouseStock::find(request.stock_id).await?;

    Ok(match build_quote(stock, &request).await? {
        Ok((quote, _)) => quote.into_response(LinkerResponse::ok()),
        Err(response) => response,
    })
}

async fn submit(context: &LinkerContext, args: &Args) -> laravel::Result<LinkerResponse> {
    let request = match TransferRequest::check(args, true).await? {
        Ok(request) => request,
        Err(response) => return Ok(response),
    };
    // StockTransferPolicy::create 一律放行；登入由 Linker 端點擋
    let user: i64 = context
        .user
        .parse()
        .map_err(|_| laravel::Error::msg("Linker 使用者 id 不是數字"))?;

    let result = db::transaction_with_attempts(
        3,
        async |_| -> laravel::Result<Result<(StockTransfer, bool), LinkerResponse>> {
            let stock = WarehouseStock::query()
                .filter(WarehouseStock::id.eq(request.stock_id))
                .lock_for_update()
                .first()
                .await?;

            let existing = StockTransfer::query()
                .filter(StockTransfer::request_id.eq(request.request_id) & StockTransfer::requested_by.eq(user))
                .first()
                .await?;
            if let Some(existing) = existing {
                return Ok(Ok((existing, true)));
            }

            let (quote, stock, product) = match build_quote(stock, &request).await? {
                Ok((quote, Some((stock, product)))) => (quote, stock, product),
                Ok((_, None)) => {
                    return Ok(Err(LinkerResponse::validation([(
                        "warehouse_stock_id",
                        "商品庫存不屬於指定來源倉。",
                    )])));
                }
                Err(response) => return Ok(Err(response)),
            };

            WarehouseStock::query()
                .filter(WarehouseStock::id.eq(stock.id))
                .increment(WarehouseStock::reserved_quantity, request.quantity)
                .await?;

            let notes = request
                .notes
                .as_deref()
                .map(str::trim)
                .filter(|notes| !notes.is_empty())
                .map(str::to_owned);
            let transfer = create!(StockTransfer {
                request_id: request.request_id,
                number: format!("TR-{}", laravel::str::ulid()),
                requested_by: user,
                source_warehouse_id: request.source,
                destination_warehouse_id: request.destination,
                status: "pending",
                shipping_method: request.shipping_method.clone(),
                reason: request.reason.trim().to_owned(),
                notes,
                total_quantity: request.quantity,
                total_weight_grams: quote.total_weight_grams,
                estimated_shipping_cost: quote.estimated_shipping_cost.clone(),
                expected_arrival_date: quote.expected_arrival_date,
            })
            .await?;

            create!(StockTransferItem {
                stock_transfer_id: transfer.id,
                warehouse_stock_id: stock.id,
                inventory_product_id: product.id,
                sku: product.sku.clone(),
                product_name: product.name.clone(),
                batch_number: stock.batch_number.clone(),
                unit: product.unit.clone(),
                quantity: request.quantity,
                unit_weight_grams: product.unit_weight_grams,
            })
            .await?;

            Ok(Ok((transfer, false)))
        },
    )
    .await?;

    let (transfer, duplicate) = match result {
        Ok(created) => created,
        Err(response) => return Ok(response),
    };
    let message = if duplicate {
        format!("申請 {} 已存在，未重複建立。", transfer.number)
    } else {
        format!("調貨申請 {} 已建立。", transfer.number)
    };

    Ok(LinkerResponse::ok()
        .data("submitted", true)
        .data("transferId", transfer.id)
        .data("transferNumber", &transfer.number)
        .then(Action::toast("success", &message))
        .then(fragment(
            "#warehouse-transfer-result",
            json!({ "mode": "receipt", "transfer_id": transfer.id }),
            true,
        )))
}

fn fragment(target: &str, params: Value, fresh: bool) -> Action {
    let mut args = json!({ "target": target, "name": FRAGMENTS, "params": params });
    if fresh {
        args["fresh"] = true.into();
    }
    Action::new("render.fragment", args).expect("render.fragment arguments match the table")
}

// ---------------------------------------------------------------- quote

struct Quote {
    quantity: String,
    weight: String,
    cost: String,
    total_weight_grams: i64,
    estimated_shipping_cost: laravel::numeric::Decimal,
    expected_arrival_date: laravel::time::civil::Date,
}

impl Quote {
    fn into_response(self, response: LinkerResponse) -> LinkerResponse {
        response
            .data("quoteReady", true)
            .data("quoteQuantity", self.quantity)
            .data("quoteWeight", self.weight)
            .data("quoteCost", self.cost)
            .data("quoteArrival", self.expected_arrival_date.to_string())
            .data("totalWeightGrams", self.total_weight_grams)
            .data("estimatedShippingCost", self.estimated_shipping_cost.to_string())
            .data("expectedArrivalDate", self.expected_arrival_date.to_string())
    }
}

type Quoted = Result<(Quote, Option<(WarehouseStock, InventoryProduct)>), LinkerResponse>;

/// PHP `buildQuote()`: the stock must belong to an active source warehouse, the destination must be
/// active, and the quantity must fit what isn't reserved.
async fn build_quote(stock: Option<WarehouseStock>, request: &TransferRequest) -> laravel::Result<Quoted> {
    let not_in_source = || LinkerResponse::validation([("warehouse_stock_id", "商品庫存不屬於指定來源倉。")]);

    let source_active = Warehouse::query()
        .filter(Warehouse::id.eq(request.source) & Warehouse::active.eq(true))
        .exists()
        .await?;
    let Some(stock) = stock.filter(|stock| stock.warehouse_id == request.source && source_active) else {
        return Ok(Err(not_in_source()));
    };
    let Some(product) = InventoryProduct::find(stock.inventory_product_id)
        .await?
        .filter(|p| p.active)
    else {
        return Ok(Err(not_in_source()));
    };

    let destination_active = Warehouse::query()
        .filter(Warehouse::id.eq(request.destination) & Warehouse::active.eq(true))
        .exists()
        .await?;
    if !destination_active {
        return Ok(Err(LinkerResponse::validation([(
            "destination_warehouse_id",
            "目的倉目前不可使用。",
        )])));
    }

    if request.quantity > stock.available_quantity() {
        let message = format!("可調撥庫存僅剩 {} {}。", stock.available_quantity(), product.unit);
        return Ok(Err(LinkerResponse::validation([("quantity", message.as_str())])));
    }

    let (factor, days) = match request.shipping_method.as_str() {
        "express" => (1.65, 1),
        "cold_chain" => (2.2, 2),
        _ => (1.0, 3),
    };
    let total_weight_grams = i64::from(product.unit_weight_grams) * i64::from(request.quantity);
    // PHP round(…, 2)
    let cost = ((80.0 + total_weight_grams as f64 / 1000.0 * 12.0) * factor * 100.0).round() / 100.0;
    let expected_arrival_date = crate::support::now()
        .date()
        .checked_add(laravel::time::SignedDuration::from_hours(24 * days))
        .map_err(|error| laravel::Error::msg(error.to_string()))?;

    let quote = Quote {
        quantity: format!("{} {}", request.quantity, product.unit),
        weight: format!("{} kg", number_format(total_weight_grams as f64 / 1000.0, 2, ",")),
        cost: currency(cost),
        total_weight_grams,
        estimated_shipping_cost: format!("{cost:.2}")
            .parse()
            .map_err(|_| laravel::Error::msg("運費格式錯誤"))?,
        expected_arrival_date,
    };
    Ok(Ok((quote, Some((stock, product)))))
}

// ---------------------------------------------------------------- validation (#[Validate])

/// `quote` and `submit`'s fields, once their rules pass.
struct TransferRequest {
    request_id: Uuid,
    source: i64,
    destination: i64,
    stock_id: i64,
    quantity: i32,
    shipping_method: String,
    reason: String,
    notes: Option<String>,
}

impl TransferRequest {
    async fn check(args: &Args, submit: bool) -> laravel::Result<Result<Self, LinkerResponse>> {
        let mut rules = Rules::new(args);
        let request_id = if submit {
            rules.uuid("request_id")
        } else {
            Some(Uuid::nil())
        };
        let source = rules.warehouse("source_warehouse_id").await?;
        let destination = rules.warehouse("destination_warehouse_id").await?;
        if let (Some(source), Some(destination)) = (source, destination)
            && source == destination
        {
            rules.fail(
                "destination_warehouse_id",
                "The destination warehouse id field and source warehouse id must be different.",
            );
        }
        let stock_id = rules.stock("warehouse_stock_id").await?;
        let quantity = rules.integer_between("quantity", 1, 100_000);
        let shipping_method = rules.one_of("shipping_method", &SHIPPING_METHODS);
        let (reason, notes) = if submit {
            (rules.string("reason", true, 160), rules.string("notes", false, 1000))
        } else {
            (Some(String::new()), None)
        };

        if !rules.passes() {
            return Ok(Err(rules.failed()));
        }
        match (
            request_id,
            source,
            destination,
            stock_id,
            quantity,
            shipping_method,
            reason,
        ) {
            (
                Some(request_id),
                Some(source),
                Some(destination),
                Some(stock_id),
                Some(quantity),
                Some(shipping_method),
                Some(reason),
            ) => Ok(Ok(Self {
                request_id,
                source,
                destination,
                stock_id,
                quantity,
                shipping_method,
                reason,
                notes,
            })),
            _ => Ok(Err(rules.failed())),
        }
    }
}

/// The Laravel rules these methods declare, with Laravel's English messages (the PHP app's
/// locale is `en`).
struct Rules<'a> {
    args: &'a Args,
    errors: Vec<(String, String)>,
}

impl<'a> Rules<'a> {
    const fn new(args: &'a Args) -> Self {
        Self {
            args,
            errors: Vec::new(),
        }
    }

    fn passes(&self) -> bool {
        self.errors.is_empty()
    }

    fn failed(&self) -> LinkerResponse {
        LinkerResponse::validation(
            self.errors
                .iter()
                .map(|(field, message)| (field.as_str(), message.as_str())),
        )
    }

    fn fail(&mut self, field: &str, message: &str) {
        if !self.errors.iter().any(|(f, _)| f == field) {
            self.errors.push((field.to_owned(), message.to_owned()));
        }
    }

    fn present(&self, field: &str) -> Option<&'a Value> {
        self.args.get(field).filter(|value| match value {
            Value::Null => false,
            Value::String(text) => !text.trim().is_empty(),
            _ => true,
        })
    }

    /// `required|integer`
    fn integer(&mut self, field: &str) -> Option<i64> {
        let label = field.replace('_', " ");
        let Some(value) = self.present(field) else {
            self.fail(field, &format!("The {label} field is required."));
            return None;
        };
        let parsed = match value {
            Value::Number(number) => number.as_i64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        };
        if parsed.is_none() {
            self.fail(field, &format!("The {label} field must be an integer."));
        }
        parsed
    }

    /// `required|integer|min:…|max:…`
    fn integer_between(&mut self, field: &str, min: i64, max: i64) -> Option<i32> {
        let label = field.replace('_', " ");
        let value = self.integer(field)?;
        if value < min {
            self.fail(field, &format!("The {label} field must be at least {min}."));
            return None;
        }
        if value > max {
            self.fail(field, &format!("The {label} field must not be greater than {max}."));
            return None;
        }
        i32::try_from(value).ok()
    }

    /// `required|integer|exists:warehouses,id`
    async fn warehouse(&mut self, field: &str) -> laravel::Result<Option<i64>> {
        let Some(id) = self.integer(field) else { return Ok(None) };
        if Warehouse::query().filter(Warehouse::id.eq(id)).exists().await? {
            return Ok(Some(id));
        }
        self.fail(field, &format!("The selected {} is invalid.", field.replace('_', " ")));
        Ok(None)
    }

    /// `required|integer|exists:warehouse_stocks,id`
    async fn stock(&mut self, field: &str) -> laravel::Result<Option<i64>> {
        let Some(id) = self.integer(field) else { return Ok(None) };
        if WarehouseStock::query()
            .filter(WarehouseStock::id.eq(id))
            .exists()
            .await?
        {
            return Ok(Some(id));
        }
        self.fail(field, &format!("The selected {} is invalid.", field.replace('_', " ")));
        Ok(None)
    }

    /// `required|string|in:…`
    fn one_of(&mut self, field: &str, allowed: &[&str]) -> Option<String> {
        let value = self.string(field, true, usize::MAX)?;
        if allowed.contains(&value.as_str()) {
            return Some(value);
        }
        self.fail(field, &format!("The selected {} is invalid.", field.replace('_', " ")));
        None
    }

    /// `required|uuid`
    fn uuid(&mut self, field: &str) -> Option<Uuid> {
        let value = self.string(field, true, usize::MAX)?;
        let parsed = value.parse::<Uuid>().ok();
        if parsed.is_none() {
            self.fail(
                field,
                &format!("The {} field must be a valid UUID.", field.replace('_', " ")),
            );
        }
        parsed
    }

    /// `required|string|max:…`, or `nullable|string|max:…`
    fn string(&mut self, field: &str, required: bool, max: usize) -> Option<String> {
        let label = field.replace('_', " ");
        let Some(value) = self.present(field) else {
            if required {
                self.fail(field, &format!("The {label} field is required."));
            }
            return None;
        };
        let Value::String(text) = value else {
            self.fail(field, &format!("The {label} field must be a string."));
            return None;
        };
        if text.chars().count() > max {
            self.fail(
                field,
                &format!("The {label} field must not be greater than {max} characters."),
            );
            return None;
        }
        Some(text.clone())
    }
}

// ---------------------------------------------------------------- fragments

/// PHP `TestWarehouseTransferController::renderCallSafely`, chosen by `params.mode`.
pub async fn fragments(input: RenderInput) -> laravel::Result<Html> {
    laravel::abort_unless(input.user.is_some(), 403)?;
    let int = |name: &str| {
        input
            .param(name)
            .and_then(|value| value.trim().parse::<i64>().ok())
            .unwrap_or(0)
    };

    match input.param("mode").unwrap_or_default() {
        "destinations" => view(
            "partials.test.warehouse-transfer.destinations",
            data! { destination_warehouses => warehouses(int("source_warehouse_id")).await? },
        )
        .render(),
        "products" => view(
            "partials.test.warehouse-transfer.products",
            data! { stocks => product_stocks(int("source_warehouse_id"), input.param("query").unwrap_or_default()).await? },
        )
        .render(),
        "selected-stock" => view(
            "partials.test.warehouse-transfer.selected-stock",
            data! { stock => selected_stock(int("warehouse_stock_id")).await? },
        )
        .render(),
        "receipt" => {
            let user: i64 = input.user.as_deref().and_then(|id| id.parse().ok()).unwrap_or_default();
            let transfer = receipt(int("transfer_id"), user).await?;
            view("partials.test.warehouse-transfer.receipt", data! { transfer => transfer }).render()
        }
        _ => Err(laravel::abort(404)),
    }
}

/// Active warehouses by name, without `except_id` when it's set.
pub async fn warehouses(except_id: i64) -> laravel::Result<Vec<Warehouse>> {
    let mut query = Warehouse::query().filter(Warehouse::active.eq(true));
    if except_id > 0 {
        query = query.filter(Warehouse::id.ne(except_id));
    }
    query.order_by(Warehouse::name).get().await
}

/// Up to 8 batches in the warehouse with stock left, whose active product's SKU or name contains
/// the query (case-sensitive `like`, as PHP's query is on PostgreSQL).
async fn product_stocks(warehouse_id: i64, query: &str) -> laravel::Result<Vec<Value>> {
    let query = query.trim();
    if warehouse_id < 1 || query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let escaped = query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let pattern = format!("%{escaped}%");

    let products: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(
            InventoryProduct::active.eq(true)
                & (db::col("sku").like_case_sensitive(&pattern) | db::col("name").like_case_sensitive(&pattern)),
        )
        .get()
        .await?;
    let ids: Vec<i64> = products.iter().map(|product| product.id).collect();

    let stocks: Vec<WarehouseStock> = WarehouseStock::query()
        .filter(
            WarehouseStock::warehouse_id.eq(warehouse_id)
                & db::col("quantity").gt(db::col("reserved_quantity"))
                & WarehouseStock::inventory_product_id.is_in(&ids),
        )
        .order_by(WarehouseStock::expires_at)
        .limit(8)
        .get()
        .await?;

    Ok(stocks
        .iter()
        .filter_map(|stock| {
            let product = products
                .iter()
                .find(|product| product.id == stock.inventory_product_id)?;
            Some(json!({
                "id": stock.id,
                "warehouse_id": stock.warehouse_id,
                "batch_number": stock.batch_number,
                "available_quantity": stock.available_quantity(),
                "sku": product.sku,
                "name": product.name,
                "category": product.category,
                "unit": product.unit,
            }))
        })
        .collect())
}

async fn selected_stock(stock_id: i64) -> laravel::Result<Option<Value>> {
    let Some(stock) = WarehouseStock::find(stock_id).await? else {
        return Ok(None);
    };
    let Some(product) = InventoryProduct::find(stock.inventory_product_id).await? else {
        return Ok(None);
    };
    Ok(Some(json!({
        "sku": product.sku,
        "batch_number": stock.batch_number,
        "available_quantity": stock.available_quantity(),
        "unit": product.unit,
        "unit_weight": number_format(f64::from(product.unit_weight_grams) / 1000.0, 2, ","),
    })))
}

/// The user's own transfer only (`where requested_by = auth()->id()`, then `findOrFail`).
async fn receipt(transfer_id: i64, user: i64) -> laravel::Result<Value> {
    let transfer = StockTransfer::query()
        .filter(StockTransfer::id.eq(transfer_id) & StockTransfer::requested_by.eq(user))
        .first()
        .await?
        .or_abort(404)?;
    let code = async |id: i64| -> laravel::Result<String> {
        Ok(Warehouse::find(id)
            .await?
            .map(|warehouse| warehouse.code)
            .unwrap_or_default())
    };
    let item = StockTransferItem::query()
        .filter(StockTransferItem::stock_transfer_id.eq(transfer.id))
        .order_by(StockTransferItem::id)
        .first()
        .await?;

    Ok(json!({
        "number": transfer.number,
        "status": transfer.status,
        "source_code": code(transfer.source_warehouse_id).await?,
        "destination_code": code(transfer.destination_warehouse_id).await?,
        "sku": item.as_ref().map(|item| item.sku.clone()),
        "unit": item.as_ref().map(|item| item.unit.clone()),
        "total_quantity": transfer.total_quantity,
        "expected_arrival_date": transfer.expected_arrival_date.to_string(),
    }))
}
