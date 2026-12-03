use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerMode, LinkerResponse};
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::warehouse::{self, atomically};
use crate::models::{InventoryProduct, User, Warehouse};
use crate::modules::warehouse::FRAGMENT;

pub fn register() {
    linker::register::<WarehouseLinker>();
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<WarehouseLinker, User>(user, Args::new()).await?.html(),
    ))
}

/// A service's field errors as a Linker validation response; other errors stay errors.
fn as_validation(error: laravel::Error) -> laravel::Result<LinkerResponse> {
    match error.downcast_ref::<InvalidInput>() {
        Some(input) => {
            let pairs: Vec<(String, String)> = input
                .errors()
                .iter()
                .filter_map(|(field, messages)| messages.first().map(|m| (field.clone(), m.clone())))
                .collect();
            Ok(LinkerResponse::validation(
                pairs.iter().map(|(f, m)| (f.as_str(), m.as_str())),
            ))
        }
        None => Err(error),
    }
}

/// The inventory and ledger pages' Linker (PHP `WarehouseLinker`): stateless.
#[derive(Default, Serialize, Deserialize)]
pub struct WarehouseLinker;

impl WarehouseLinker {
    fn inventory_results(warehouse: Option<i64>, q: &str, page: Option<i64>, fresh: bool) -> Action {
        let mut params = json!({ "mode": "inventory-results" });
        if let Some(warehouse) = warehouse {
            params["warehouse"] = warehouse.to_string().into();
        }
        if !q.trim().is_empty() {
            params["q"] = q.trim().into();
        }
        if let Some(page) = page {
            params["page"] = page.to_string().into();
        }
        crate::linker::actions::fragment("#warehouse-inventory-results", FRAGMENT, params, fresh)
    }

    /// `warehouse`, `q` and `page` (PHP `INVENTORY_FILTERS`).
    async fn filters(
        rules: &mut crate::linker::validation::Rules<'_>,
    ) -> laravel::Result<(Option<i64>, String, Option<i64>)> {
        let warehouse = rules.integer("warehouse", false);
        let q = rules.string("q", false, 80).unwrap_or_default();
        let page = rules.integer_between("page", false, 1, i64::MAX);
        if let Some(id) = warehouse
            && !Warehouse::query().filter(Warehouse::id.eq(id)).exists().await?
        {
            rules.fail("warehouse", "exists", &[]);
        }
        Ok((warehouse, q, page))
    }
}

impl LinkerComponent for WarehouseLinker {
    const ALIAS: &'static str = "warehouse";
    const MODE: LinkerMode = LinkerMode::Stateless;
    const METHODS: &'static [&'static str] = &["filterInventory", "filterMovements", "receive", "adjust"];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/warehouse/inventory", "/warehouse/movements"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = crate::lang::linker_locale(context);
        let user: i64 = context.user.parse().unwrap_or_default();
        if user == 0 {
            return Ok(LinkerResponse::policy(&crate::lang::trans(
                &locale,
                "linker.unauthenticated",
                &[],
            )));
        }
        let mut rules = crate::linker::validation::Rules::new(&args, &locale);
        Ok(match method {
            "filterInventory" => {
                let (warehouse, q, _) = Self::filters(&mut rules).await?;
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                // 換條件一律回第一頁，不然停在第 3 頁可能整頁空白
                LinkerResponse::ok().then(Self::inventory_results(warehouse, &q, Some(1), false))
            }
            "filterMovements" => {
                let warehouse = rules.integer("warehouse", false);
                let product = rules.integer("product", false);
                let r#type = rules.string("type", false, 32);
                if let Some(id) = warehouse
                    && !Warehouse::query().filter(Warehouse::id.eq(id)).exists().await?
                {
                    rules.fail("warehouse", "exists", &[]);
                }
                if let Some(id) = product
                    && !InventoryProduct::query()
                        .filter(InventoryProduct::id.eq(id))
                        .exists()
                        .await?
                {
                    rules.fail("product", "exists", &[]);
                }
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let mut params = json!({ "mode": "movements-results", "page": "1" });
                if let Some(warehouse) = warehouse {
                    params["warehouse"] = warehouse.to_string().into();
                }
                if let Some(product) = product {
                    params["product"] = product.to_string().into();
                }
                if let Some(r#type) = r#type.filter(|t| !t.is_empty()) {
                    params["type"] = r#type.into();
                }
                LinkerResponse::ok().then(crate::linker::actions::fragment(
                    "#warehouse-movements-results",
                    FRAGMENT,
                    params,
                    false,
                ))
            }
            "receive" => {
                let warehouse_id = rules.integer("warehouse_id", true);
                let product_id = rules.integer("inventory_product_id", true);
                let batch = rules.string("batch_number", true, 48);
                let quantity = rules.integer_between("quantity", true, 1, 100_000_000);
                let expires = rules.string("expires_at", false, 32);
                let note = rules.string("note", false, 500).unwrap_or_default();
                let (warehouse, q, _) = Self::filters(&mut rules).await?;
                let (Some(warehouse_id), Some(product_id), Some(batch), Some(quantity)) =
                    (warehouse_id, product_id, batch, quantity)
                else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                // 留空的日期欄位送來的是 ""，直接寫進 date 欄位 PostgreSQL 會拒絕
                let result = match expires.as_deref().filter(|text| !text.trim().is_empty()) {
                    None => {
                        warehouse::receive_for_user(user, warehouse_id, product_id, &batch, quantity, None, &note).await
                    }
                    Some(text) => match text.parse::<Date>() {
                        Ok(date) => {
                            warehouse::receive_for_user(
                                user,
                                warehouse_id,
                                product_id,
                                &batch,
                                quantity,
                                Some(date),
                                &note,
                            )
                            .await
                        }
                        Err(_) => Err(crate::actions::warehouse::invalid(
                            "expires_at",
                            "The expires_at field must be a valid date.",
                        )),
                    },
                };
                if let Err(error) = result {
                    return as_validation(error);
                }
                LinkerResponse::ok()
                    .then(Action::toast("success", "入庫完成，庫存異動已記錄。"))
                    .then(Action::reset(Some("#warehouse-receive-form")))
                    .then(Self::inventory_results(warehouse, &q, Some(1), true))
            }
            _ => {
                let stock = rules.integer("stock", true);
                let quantity = rules.integer_between("new_quantity", true, 0, 100_000_000);
                let note = rules.string("note", true, 500);
                let (warehouse, q, page) = Self::filters(&mut rules).await?;
                let (Some(stock), Some(quantity), Some(note)) = (stock, quantity, note) else {
                    return Ok(rules.failed());
                };
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                let quantity = i32::try_from(quantity).unwrap_or(i32::MAX);
                if let Err(error) = atomically!(warehouse::adjust_to(stock, quantity, Some(user), &note).await) {
                    return as_validation(error);
                }
                // 停在原本那一頁：調整的那一列還在畫面上
                LinkerResponse::ok()
                    .then(Action::toast("success", "盤點調整完成。"))
                    .then(Self::inventory_results(warehouse, &q, page, true))
            }
        })
    }
}
