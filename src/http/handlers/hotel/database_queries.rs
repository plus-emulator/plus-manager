use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::browser::{self, Browser, Preview};
use crate::support::permissions::Permission;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

#[laravel::input]
#[validate(authenticated)]
pub struct QueryInput {
    #[validate(required, max_length(4096))]
    sql: String,
    page: u32,
    #[validate(max_length(64))]
    sort: Option<String>,
    descending: Option<bool>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    browser: Inject<Browser>,
    input: ValidRequest<QueryInput>,
) -> laravel::Result<Json<Value>> {
    let permissions = user.permissions().await?;
    if !permissions.contains(&Permission::DatabaseQuery)
        && !input
            .sql
            .strip_prefix("SELECT * FROM ")
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    {
        laravel::abort!(403);
    }
    let request = match browser::parse(&input.sql) {
        Ok(query) => {
            let required = match &query.preview {
                Some(Preview::Create(_)) => Some(Permission::DatabaseCreate),
                Some(Preview::Edit(_)) => Some(Permission::DatabaseEdit),
                Some(Preview::Delete) => Some(Permission::DatabaseDelete),
                None => None,
            };
            if required.is_some_and(|permission| !permissions.contains(&permission)) {
                laravel::abort!(403);
            }
            let query = match &input.sort {
                Some(column) => query.sorted_by(column.clone(), input.descending.unwrap_or(false)),
                None => query,
            };
            browser.query(query, input.page).await
        }
        Err(error) => Err(error),
    };
    let (result, error) = super::page_data(request);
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
