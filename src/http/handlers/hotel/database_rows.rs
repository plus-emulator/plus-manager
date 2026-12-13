use crate::models::{AuditAction, User};
use crate::services::hotel::browser::{Action, Browser};
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;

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

pub async fn store(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<Row>,
) -> laravel::Result<Json<Value>> {
    apply(user, &browser, input, Action::Create).await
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
