use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

use laravel::auth::Authenticated;
use laravel::db::col;
use laravel::model::create;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::view::View;
use serde_json::{Value, json};

use crate::actions::warehouse::{self, atomically, invalid, today};
use crate::models::{
    InventoryProduct, MATERIAL_REQUEST_STATUSES, MaterialRequest, MaterialRequestItem, User, Warehouse,
};
use crate::pagination::{page_number, pager};

use super::{StatusPageQuery, status_filter};
use crate::modules::warehouse::{active_warehouses, iso};

use super::{date_input, filled};
use crate::modules::warehouse::{
    back, is_past, number, page, product_view, products_by_id, time, warehouses_by_id, ymd,
};

/// GET /warehouse/material-requests
pub async fn requests_index(
    _: Authenticated<User>,
    session: Session,
    Query(query): Query<StatusPageQuery>,
) -> laravel::Result<View> {
    let status = status_filter(query.status.as_deref(), &MATERIAL_REQUEST_STATUSES)?;
    let page_number = page_number(query.page.as_deref());
    let scoped = || {
        let query = MaterialRequest::query();
        match &status {
            Some(status) => query.filter(MaterialRequest::status.eq(status.as_str())),
            None => query,
        }
    };
    let total = scoped().count().await?;
    let rows: Vec<MaterialRequest> = scoped()
        .order_by(col("created_at").desc())
        .for_page(page_number, 25)
        .get()
        .await?;
    let users = crate::modules::issue::user_names(&rows.iter().map(|r| r.requested_by).collect::<Vec<_>>()).await?;
    let warehouses = warehouses_by_id(rows.iter().map(|r| r.warehouse_id)).await?;
    let counts = item_counts(&rows.iter().map(|r| r.id).collect::<Vec<_>>()).await?;
    let locale = crate::lang::locale(&session);
    let keep: Vec<(&str, String)> = status.iter().map(|s| ("status", s.clone())).collect();
    Ok(view(
        "pages.warehouse.material-requests.index",
        data! {
            page => page(&session, "material-requests"),
            status => status.clone().unwrap_or_default(),
            requests => rows.iter().map(|r| json!({
                "id": r.id,
                "number": r.number,
                "created_at": time(r.created_at, "Y/m/d H:i"),
                "requester": users.get(&r.requested_by),
                "department": r.department,
                "warehouse": warehouses.get(&r.warehouse_id).map(|w| w.name.clone()),
                "purpose": r.purpose,
                "needed_at": ymd(r.needed_at),
                "overdue": (is_past(r.needed_at) && !["issued", "cancelled", "rejected"].contains(&r.status.as_str())),
                "items": counts.get(&r.id).copied().unwrap_or(0),
                "status": r.status,
            })).collect::<Vec<_>>(),
            pager => pager(&locale, total, 25, page_number, "/warehouse/material-requests", &keep, None),
        },
    ))
}

async fn item_counts(ids: &[i64]) -> laravel::Result<HashMap<i64, i64>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let owners: Vec<i64> = laravel::db::table("material_request_items")
        .filter(col("material_request_id").is_in(ids))
        .pluck("material_request_id")
        .await?;
    let mut counts = HashMap::new();
    for id in owners {
        *counts.entry(id).or_insert(0) += 1;
    }
    Ok(counts)
}

async fn request_materials() -> laravel::Result<Vec<Value>> {
    let products: Vec<InventoryProduct> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true) & col("type").is_in(["material", "consumable"]))
        .order_by("sku")
        .get()
        .await?;
    Ok(products.iter().map(product_view).collect())
}

/// GET /warehouse/material-requests/create
pub async fn requests_create(_: Authenticated<User>, session: Session) -> laravel::Result<View> {
    let now = cg_component::php::now();
    let in_three = now
        .checked_add(laravel::time::Span::new().days(3))
        .unwrap_or_else(|_| now.clone());
    Ok(view(
        "pages.warehouse.material-requests.create",
        data! {
            page => page(&session, "material-requests"),
            warehouses => active_warehouses().await?,
            products => request_materials().await?,
            today => iso(now.date()),
            default_needed => iso(in_three.date()),
        },
    ))
}

#[derive(Clone, Debug, Default, Deserialize, laravel::validation::Validate)]
struct MaterialRequestItemForm {
    #[serde(default)]
    inventory_product_id: Option<String>,
    #[serde(default)]
    requested_quantity: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MaterialRequestForm {
    warehouse_id: i64,
    #[validate(required, max_length(80))]
    department: String,
    #[validate(required, max_length(180))]
    purpose: String,
    #[validate(required)]
    needed_at: String,
    #[serde(default)]
    #[validate(max_length(2000))]
    notes: Option<String>,
    #[serde(default)]
    items: BTreeMap<String, MaterialRequestItemForm>,
}

/// POST /warehouse/material-requests: a draft with its items.
pub async fn requests_store(
    user: Authenticated<User>,
    session: Session,
    Valid(form): Valid<MaterialRequestForm>,
) -> laravel::Result<Redirect> {
    if !Warehouse::query()
        .filter(Warehouse::id.eq(form.warehouse_id))
        .exists()
        .await?
    {
        return Err(invalid("warehouse_id", "The selected warehouse id is invalid."));
    }
    let needed = date_input("needed_at", Some(&form.needed_at))?
        .ok_or_else(|| invalid("needed_at", "The needed at field is required."))?;
    if needed < today() {
        return Err(invalid(
            "needed_at",
            "The needed at field must be a date after or equal to today.",
        ));
    }
    let allowed: Vec<i64> = InventoryProduct::query()
        .filter(InventoryProduct::active.eq(true) & col("type").is_in(["material", "consumable"]))
        .pluck(InventoryProduct::id)
        .await?;
    let mut items = Vec::new();
    // BTreeMap 的鍵是字串：依數字排序，保持表單的列順序
    let mut rows: Vec<(&String, &MaterialRequestItemForm)> = form.items.iter().collect();
    rows.sort_by_key(|(key, _)| key.parse::<i64>().unwrap_or(i64::MAX));
    for (_, row) in rows {
        let Some(product) = filled(row.inventory_product_id.as_ref()) else {
            continue;
        };
        let product: i64 = product
            .parse()
            .map_err(|_| invalid("items", "請至少填寫一項物料與申請數量。"))?;
        if !allowed.contains(&product) {
            return Err(invalid("items", "The selected inventory product id is invalid."));
        }
        let Some(quantity) = filled(row.requested_quantity.as_ref()) else {
            return Err(invalid("items", "請至少填寫一項物料與申請數量。"));
        };
        let quantity: i32 = quantity
            .parse()
            .ok()
            .filter(|q| (1..=100_000_000).contains(q))
            .ok_or_else(|| invalid("items", "申請數量必須介於 1 與 100000000 之間。"))?;
        let note = filled(row.note.as_ref()).map(str::to_owned);
        if note.as_deref().is_some_and(|n| n.chars().count() > 180) {
            return Err(invalid("items", "明細備註不可超過 180 字。"));
        }
        items.push((product, quantity, note));
    }
    if items.is_empty() {
        return Err(invalid("items", "請至少填寫一項物料與申請數量。"));
    }
    let mut ids: Vec<i64> = items.iter().map(|(p, _, _)| *p).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != items.len() {
        return Err(invalid("items", "同一物料不可重複申請。"));
    }
    let now = cg_component::php::now();
    let number = format!(
        "MR-{}-{}",
        cg_component::php::date_format(&now, "ymd"),
        laravel::str::random(5).to_uppercase()
    );
    let notes = form
        .notes
        .clone()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty());
    let record = atomically!({
        let record = create!(MaterialRequest {
            number: number.clone(),
            requested_by: user.id,
            warehouse_id: form.warehouse_id,
            approved_by: None::<i64>,
            issued_by: None::<i64>,
            department: form.department.clone(),
            purpose: form.purpose.clone(),
            status: "draft",
            needed_at: needed,
            notes: notes.clone(),
            decision_note: None::<String>,
            submitted_at: None::<Timestamp>,
            approved_at: None::<Timestamp>,
            issued_at: None::<Timestamp>,
        })
        .await?;
        for (product, quantity, note) in &items {
            create!(MaterialRequestItem {
                material_request_id: record.id,
                inventory_product_id: *product,
                requested_quantity: *quantity,
                approved_quantity: 0,
                issued_quantity: 0,
                note: note.clone(),
            })
            .await?;
        }
        Ok(record)
    })?;
    session.flash("success", "物料申請草稿已建立。");
    Ok(Redirect::to(format!("/warehouse/material-requests/{}", record.id)))
}

/// GET /warehouse/material-requests/{materialRequest}
pub async fn requests_show(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<View> {
    let request = MaterialRequest::find(id).await?.or_abort(404)?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let products = products_by_id(items.iter().map(|i| i.inventory_product_id)).await?;
    let warehouse = Warehouse::find(request.warehouse_id).await?;
    let users = crate::modules::issue::user_names(&[request.requested_by]).await?;
    Ok(view(
        "pages.warehouse.material-requests.show",
        data! {
            page => page(&session, "material-requests"),
            request => json!({
                "id": request.id,
                "number": request.number,
                "purpose": request.purpose,
                "status": request.status,
                "requester": users.get(&request.requested_by),
                "department": request.department,
                "warehouse": warehouse.map(|w| w.name),
                "needed_at": ymd(request.needed_at),
                "notes": request.notes,
                "decision_note": request.decision_note,
                "can_cancel": (["draft", "submitted"].contains(&request.status.as_str()) && request.requested_by == user.id),
                "items": items.iter().map(|item| {
                    let product = products.get(&item.inventory_product_id);
                    let unit = product.map(|p| p.unit.clone()).unwrap_or_default();
                    json!({
                        "id": item.id,
                        "sku": product.map(|p| p.sku.clone()),
                        "product": product.map(|p| p.name.clone()),
                        "unit": unit,
                        "requested_raw": item.requested_quantity,
                        "requested": number(i64::from(item.requested_quantity)),
                        "approved": number(i64::from(item.approved_quantity)),
                        "issued": number(i64::from(item.issued_quantity)),
                        "note": item.note.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "—".to_owned()),
                    })
                }).collect::<Vec<_>>(),
            }),
        },
    ))
}

/// POST /warehouse/material-requests/{id}/submit
pub async fn requests_submit(
    _: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::submit_request(id).await)?;
    Ok(back(&session, "申請已送審。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApproveForm {
    #[serde(default)]
    approved_quantities: BTreeMap<String, String>,
}

/// POST /warehouse/material-requests/{id}/approve
pub async fn requests_approve(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<ApproveForm>,
) -> laravel::Result<Redirect> {
    if form.approved_quantities.is_empty() {
        return Err(invalid(
            "approved_quantities",
            "The approved quantities field is required.",
        ));
    }
    let mut approved = HashMap::new();
    for (key, value) in &form.approved_quantities {
        let item: i64 = key
            .parse()
            .map_err(|_| invalid("approved_quantities", "核准數量格式不正確。"))?;
        let quantity: i64 = value
            .trim()
            .parse()
            .ok()
            .filter(|q| *q >= 0)
            .ok_or_else(|| invalid(&format!("approved_quantities.{key}"), "核准數量必須是 0 以上的整數。"))?;
        approved.insert(item, quantity);
    }
    atomically!(warehouse::approve_request(id, user.id, &approved).await)?;
    Ok(back(&session, "申請已核准，可由倉管執行領料。"))
}

/// POST /warehouse/material-requests/{id}/issue
pub async fn requests_issue(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::issue_request(id, user.id).await)?;
    Ok(back(&session, "領料完成，庫存已扣除並寫入異動帳。"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct RejectForm {
    #[validate(required, max_length(1000))]
    decision_note: String,
}

/// POST /warehouse/material-requests/{id}/reject
pub async fn requests_reject(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
    Valid(form): Valid<RejectForm>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::reject_request(id, user.id, &form.decision_note).await)?;
    Ok(back(&session, "申請已駁回。"))
}

/// POST /warehouse/material-requests/{id}/cancel
pub async fn requests_cancel(
    user: Authenticated<User>,
    session: Session,
    Params(id): Params<i64>,
) -> laravel::Result<Redirect> {
    atomically!(warehouse::cancel_request(id, user.id).await)?;
    Ok(back(&session, "申請已取消。"))
}
