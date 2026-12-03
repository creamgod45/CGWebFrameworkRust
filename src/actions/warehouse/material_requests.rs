use super::{Entry, Reference, expect, invalid, issue};
use crate::models::{InventoryProduct, MaterialRequest, MaterialRequestItem, Warehouse};

async fn lock_request(id: i64) -> laravel::Result<MaterialRequest> {
    MaterialRequest::query()
        .filter(MaterialRequest::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))
}

pub async fn submit_request(id: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["draft"], "只有草稿可以送審。")?;
    if !MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .exists()
        .await?
    {
        return Err(invalid("items", "申請單至少需要一項物料。"));
    }
    laravel::model::update!(request {
        status: "submitted",
        submitted_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Approves with per-item quantities (missing ones approve the requested quantity).
pub async fn approve_request(
    id: i64,
    approver: i64,
    approved: &std::collections::HashMap<i64, i64>,
) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["submitted"], "只有待審核申請可以核准。")?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .lock_for_update()
        .get()
        .await?;
    let mut total = 0;
    for mut item in items {
        let quantity = approved
            .get(&item.id)
            .copied()
            .unwrap_or_else(|| i64::from(item.requested_quantity));
        if quantity < 0 || quantity > i64::from(item.requested_quantity) {
            return Err(invalid(
                &format!("approved_quantities.{}", item.id),
                "核准數量必須介於 0 與申請數量之間。",
            ));
        }
        let quantity = i32::try_from(quantity).unwrap_or(0);
        laravel::model::update!(item {
            approved_quantity: quantity
        })
        .await?;
        total += quantity;
    }
    if total < 1 {
        return Err(invalid("approved_quantities", "至少需核准一項物料。"));
    }
    laravel::model::update!(request {
        status: "approved",
        approved_by: Some(approver),
        approved_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

/// Issues every approved item from the request's warehouse and marks it issued.
pub async fn issue_request(id: i64, issuer: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["approved"], "只有已核准申請可以領料。")?;
    let warehouse = Warehouse::find(request.warehouse_id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let items: Vec<MaterialRequestItem> = MaterialRequestItem::query()
        .filter(MaterialRequestItem::material_request_id.eq(id))
        .order_by("id")
        .get()
        .await?;
    let note = format!("物料申請 {}", request.number);
    for mut item in items {
        if item.approved_quantity < 1 {
            continue;
        }
        let product = InventoryProduct::find(item.inventory_product_id)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        let entry = Entry {
            user: Some(issuer),
            note: &note,
            reference: Some(Reference::material_request(id)),
            r#type: "material_issue",
        };
        issue(&warehouse, &product, item.approved_quantity, entry).await?;
        let approved = item.approved_quantity;
        laravel::model::update!(item {
            issued_quantity: approved
        })
        .await?;
    }
    laravel::model::update!(request {
        status: "issued",
        issued_by: Some(issuer),
        issued_at: Some(laravel::now())
    })
    .await?;
    Ok(())
}

pub async fn reject_request(id: i64, approver: i64, note: &str) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    expect(&request.status, &["submitted"], "只有待審核申請可以駁回。")?;
    laravel::model::update!(request {
        status: "rejected",
        approved_by: Some(approver),
        approved_at: Some(laravel::now()),
        decision_note: Some(note.to_owned()),
    })
    .await?;
    Ok(())
}

/// Only the requester may cancel, while it's a draft or waiting for review.
pub async fn cancel_request(id: i64, user: i64) -> laravel::Result<()> {
    let mut request = lock_request(id).await?;
    laravel::abort_unless(request.requested_by == user, 403)?;
    expect(&request.status, &["draft", "submitted"], "此申請單目前無法取消。")?;
    laravel::model::update!(request { status: "cancelled" }).await?;
    Ok(())
}

// ---------------------------------------------------------------- production orders
