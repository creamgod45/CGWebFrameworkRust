use crate::models::Customer;

/// Checks whether an email belongs to another customer.
pub async fn email_taken(email: &str, except: Option<i64>) -> laravel::Result<bool> {
    let mut query = Customer::query().filter(Customer::email.eq(email));
    if let Some(id) = except {
        query = query.filter(Customer::id.ne(id));
    }
    query.exists().await
}

/// Applies avatar removal, upload claiming, or replacement for a customer.
pub async fn sync_avatar(
    current: Option<String>,
    remove: bool,
    file_id: Option<i64>,
    upload: Option<&laravel::http::UploadedFile>,
    owner: i64,
) -> laravel::Result<Option<String>> {
    let mut avatar = current;
    if remove {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        avatar = None;
    }
    if let Some(file_id) = file_id {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        return Ok(Some(
            crate::actions::files::claim_uploaded_file(file_id, "customers", owner, "image/").await?,
        ));
    }
    if let Some(upload) = upload {
        if let Some(path) = &avatar {
            crate::storage::delete_public(path).await;
        }
        let name = format!("{}.{}", laravel::str::random(40), upload.extension().unwrap_or("bin"));
        avatar = Some(upload.store_as("customers", name).disk("public").await?);
    }
    Ok(avatar)
}
