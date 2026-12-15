use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::browser::{Action, Browser};
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

#[laravel::query]
pub struct RowKey {
    #[validate(required, max_length(64))]
    table: String,
    #[validate(required, max_length(4096))]
    keys: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Row {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, max_length(64))]
    table: String,
    #[validate(required, max_length(8192))]
    values: String,
    #[validate(required, max_length(255))]
    confirmation: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Update {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, max_length(64))]
    table: String,
    #[validate(required, max_length(4096))]
    keys: String,
    #[validate(required, max_length(786432))]
    changes: String,
    #[validate(required, max_length(64))]
    confirmation: String,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    Query(key): Query<RowKey>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let (result, error) = super::page_data(browser.row(&key.table, &key.keys).await);
    let action = if result.is_some() {
        AuditAction::DatabaseQuery
    } else {
        AuditAction::DatabaseDenied
    };
    AuditLog::record(
        &user,
        action,
        result.as_ref().map(|page| page.table.as_str()),
        request.ip(),
    )
    .await?;
    Ok(Json(json!({ "result":result,"error":error })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<Row>,
) -> laravel::Result<Json<Value>> {
    apply(user, &browser, input, Action::Create).await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<Update>,
) -> laravel::Result<Json<Value>> {
    let result = browser
        .prepare_row_edit(&input.table, &input.keys, &input.changes, &input.confirmation)
        .await;
    super::database_edits::finish(&user, input.request().ip(), AuditAction::DatabaseEdit, result).await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<Row>,
) -> laravel::Result<Json<Value>> {
    apply(user, &browser, input, Action::Delete).await
}

async fn apply(
    user: User,
    browser: &Browser,
    input: ValidRequest<Row>,
    action: Action,
) -> laravel::Result<Json<Value>> {
    let audit = match action {
        Action::Create => AuditAction::DatabaseCreate,
        Action::Delete => AuditAction::DatabaseDelete,
    };
    let result = browser
        .prepare_row(action, &input.table, &input.values, &input.confirmation)
        .await;
    super::database_edits::finish(&user, input.request().ip(), audit, result).await
}
