use std::collections::BTreeMap;

use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::view::View;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::warehouse::{atomically, invalid};
use crate::models::{BillOfMaterial, InventoryProduct, User, Warehouse};

use crate::modules::warehouse::{back, page, product_view, warehouse_view};

// ---------------------------------------------------------------- catalog

/// GET /warehouse/catalog
pub async fn catalog(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let warehouses: Vec<Warehouse> = Warehouse::query().order_by("code").get().await?;
    let products: Vec<InventoryProduct> = InventoryProduct::query().order_by("sku").get().await?;
    let materials: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(col("type").is_in(["material", "consumable"]) & InventoryProduct::active.eq(true))
        .order_by("sku")
        .get()
        .await?;
    let boms: Vec<BillOfMaterial> = BillOfMaterial::query().order_by("id").get().await?;
    let product_views: Vec<Value> = products
        .iter()
        .map(|product| {
            let rows: Vec<Value> = boms
                .iter()
                .filter(|b| b.product_id == product.id)
                .map(|b| json!({ "material_id": b.material_id, "quantity": b.quantity.to_string(), "scrap_rate": b.scrap_rate.to_string() }))
                .collect();
            let mut view = product_view(product);
            view["bom_empty"] = rows.is_empty().into();
            view["bom_rows"] = (0..rows.len().max(4)).map(|i| rows.get(i).cloned().unwrap_or(Value::Null)).collect::<Vec<_>>().into();
            view
        })
        .collect();
    Ok(view(
        "pages.warehouse.catalog",
        data! {
            page => page(&session, "catalog"),
            warehouses => warehouses.iter().map(warehouse_view).collect::<Vec<_>>(),
            products => product_views,
            materials => materials.iter().map(product_view).collect::<Vec<_>>(),
        },
    ))
}

/// PHP `alpha_dash:ascii`.
fn alpha_dash(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[laravel::input]
#[validate(authenticated)]
pub struct WarehouseForm {
    #[validate(required, max_length(16))]
    code: String,
    #[validate(required, max_length(128))]
    name: String,
    #[validate(required, max_length(64))]
    city: String,
}

/// POST /warehouse/catalog/warehouses
pub async fn store_warehouse(
    _: Authenticated<User>,
    session: Session,
    Valid(form): Valid<WarehouseForm>,
) -> laravel::Result<Redirect> {
    if !alpha_dash(&form.code) {
        return Err(invalid(
            "code",
            "The code field must only contain letters, numbers, dashes, and underscores.",
        ));
    }
    if Warehouse::query()
        .filter(Warehouse::code.eq(form.code.as_str()))
        .exists()
        .await?
    {
        return Err(invalid("code", "The code has already been taken."));
    }
    create!(Warehouse {
        code: form.code,
        name: form.name,
        city: form.city,
        active: true
    })
    .await?;
    Ok(back(&session, "倉庫已建立。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProductForm {
    #[validate(required, max_length(32))]
    sku: String,
    #[validate(required, max_length(160))]
    name: String,
    #[validate(required, max_length(64))]
    category: String,
    #[validate(required)]
    r#type: String,
    #[validate(required, max_length(16))]
    unit: String,
    #[validate(min_value(0), max_value(100_000_000))]
    unit_weight_grams: i64,
    #[validate(min_value(0), max_value(100_000_000))]
    minimum_stock: i64,
}

/// POST /warehouse/catalog/products
pub async fn store_product(
    _: Authenticated<User>,
    session: Session,
    Valid(form): Valid<ProductForm>,
) -> laravel::Result<Redirect> {
    if !alpha_dash(&form.sku) {
        return Err(invalid(
            "sku",
            "The sku field must only contain letters, numbers, dashes, and underscores.",
        ));
    }
    if !["material", "finished_good", "consumable"].contains(&form.r#type.as_str()) {
        return Err(invalid("type", "The selected type is invalid."));
    }
    if InventoryProduct::query()
        .filter(InventoryProduct::sku.eq(form.sku.as_str()))
        .exists()
        .await?
    {
        return Err(invalid("sku", "The sku has already been taken."));
    }
    create!(InventoryProduct {
        sku: form.sku,
        name: form.name,
        category: form.category,
        r#type: form.r#type,
        unit: form.unit,
        unit_weight_grams: i32::try_from(form.unit_weight_grams).unwrap_or(0),
        minimum_stock: i32::try_from(form.minimum_stock).unwrap_or(0),
        active: true,
    })
    .await?;
    Ok(back(&session, "品項已建立。"))
}

/// One row in a bracketed BOM form.
#[derive(Clone, Debug, Default, Deserialize, laravel::validation::Validate)]
struct BomRow {
    #[serde(default)]
    material_id: Option<String>,
    #[serde(default)]
    quantity: Option<String>,
    #[serde(default)]
    scrap_rate: Option<String>,
}

use super::filled;

#[laravel::input]
#[validate(authenticated)]
pub struct BomForm {
    #[serde(default)]
    items: BTreeMap<String, BomRow>,
}

/// POST /warehouse/catalog/products/{product}/bom: replaces the finished good's BOM.
pub async fn update_bom(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<BomForm>,
) -> laravel::Result<Redirect> {
    let product = InventoryProduct::find(id).await?.or_abort(404)?;
    if product.r#type != "finished_good" {
        return Err(invalid("product", "只有成品可以設定 BOM。"));
    }
    let mut rows = Vec::new();
    for row in form.items.values() {
        let Some(material) = filled(row.material_id.as_ref()) else {
            continue;
        };
        let material: i64 = material
            .parse()
            .map_err(|_| invalid("items", "BOM 至少需要一項物料與單位用量。"))?;
        let Some(quantity) = filled(row.quantity.as_ref()) else {
            return Err(invalid("items", "BOM 至少需要一項物料與單位用量。"));
        };
        let quantity: laravel::numeric::Decimal = quantity
            .parse()
            .map_err(|_| invalid("items", "每單位用量必須是數字。"))?;
        let positive = quantity.to_f64().is_some_and(|q| q > 0.0 && q <= 1_000_000.0);
        if !positive {
            return Err(invalid("items", "每單位用量必須大於 0。"));
        }
        let scrap: laravel::numeric::Decimal = filled(row.scrap_rate.as_ref())
            .unwrap_or("0")
            .parse()
            .map_err(|_| invalid("items", "耗損率必須是數字。"))?;
        if !scrap.to_f64().is_some_and(|s| (0.0..=100.0).contains(&s)) {
            return Err(invalid("items", "耗損率必須介於 0 與 100 之間。"));
        }
        rows.push((material, quantity, scrap));
    }
    if rows.is_empty() {
        return Err(invalid("items", "BOM 至少需要一項物料與單位用量。"));
    }
    let mut ids: Vec<i64> = rows.iter().map(|(m, _, _)| *m).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != rows.len() {
        return Err(invalid("items", "同一物料不可重複出現在 BOM。"));
    }
    let valid = InventoryProduct::query()
        .filter(col("id").is_in(&ids) & col("type").is_in(["material", "consumable"]))
        .count()
        .await?;
    if valid != ids.len() as u64 {
        return Err(invalid("items", "BOM 僅能使用原料或耗材品項。"));
    }
    atomically!({
        BillOfMaterial::query()
            .filter(BillOfMaterial::product_id.eq(product.id))
            .delete()
            .await?;
        for (material, quantity, scrap) in &rows {
            create!(BillOfMaterial {
                product_id: product.id,
                material_id: *material,
                quantity: quantity.clone(),
                scrap_rate: scrap.clone()
            })
            .await?;
        }
        Ok(())
    })?;
    Ok(back(&session, &format!("{} 的 BOM 已更新。", product.sku)))
}
