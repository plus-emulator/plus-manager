use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::browser::{Browser, Change};
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

#[laravel::input]
#[validate(authenticated)]
pub struct Edit {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, max_length(64))]
    table: String,
    #[validate(required, max_length(64))]
    column: String,
    #[validate(required, max_length(4096))]
    keys: String,
    #[validate(max_length(512))]
    original: Option<String>,
    #[validate(max_length(512))]
    value: Option<String>,
    #[validate(required, max_length(129))]
    confirmation: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<Edit>,
) -> laravel::Result<Json<Value>> {
    let change = Change {
        table: &input.table,
        column: &input.column,
        keys: &input.keys,
        original: input.original.as_deref().unwrap_or_default(),
        value: input.value.as_deref().unwrap_or_default(),
        confirmation: &input.confirmation,
    };
    let ip = input.request().ip();
    let body = input
        .request()
        .content()
        .and_then(|body| serde_json::from_slice::<Value>(body).ok());
    if !body.is_some_and(|raw| raw["value"] == change.value && raw["original"] == change.original) {
        AuditLog::record(&user, AuditAction::DatabaseDenied, None, ip).await?;
        return Ok(Json(
            json!({"error":"Use the exact original value and remove extra spaces from the new value."}),
        ));
    }
    let (pending, error) = super::page_data(browser.prepare_edit(change).await);
    let Some(pending) = pending else {
        AuditLog::record(&user, AuditAction::DatabaseDenied, None, ip).await?;
        return Ok(Json(json!({"error":error})));
    };
    let target = pending.target.clone();
    AuditLog::record(&user, AuditAction::DatabasePending, Some(&target), ip).await?;
    pending.commit().await?;
    AuditLog::record(&user, AuditAction::DatabaseEdit, Some(&target), ip).await?;
    Ok(Json(json!({"error":null})))
}
