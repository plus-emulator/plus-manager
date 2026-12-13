use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::browser::Browser;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

#[laravel::input]
#[validate(authenticated)]
pub struct QueryInput {
    #[validate(required, max_length(4096))]
    sql: String,
    page: u32,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<QueryInput>,
) -> laravel::Result<Json<Value>> {
    if !user
        .permissions()
        .await?
        .contains(&crate::support::permissions::Permission::DatabaseQuery)
        && !input
            .sql
            .strip_prefix("SELECT * FROM ")
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    {
        laravel::abort!(403);
    }
    let (result, error) = super::page_data(browser.query(&input.sql, input.page).await);
    if let Some(page) = &result {
        AuditLog::record(
            &user,
            AuditAction::DatabaseQuery,
            Some(&page.table),
            input.request().ip(),
        )
        .await?;
    } else {
        AuditLog::record(&user, AuditAction::DatabaseDenied, None, input.request().ip()).await?;
    }
    Ok(Json(json!({ "result":result,"error":error })))
}
