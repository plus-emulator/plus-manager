use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::{Hotel, browser::Browser, database::supported};
use crate::support::permissions::Permission;
use laravel::http::{Next, Response, middleware};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

#[laravel::input]
#[validate(authenticated)]
pub struct Check {
    table: String,
    operation: String,
}

pub async fn show(hotel: Inject<Hotel>, browser: Inject<Browser>) -> Page {
    let (database, problem) = super::page_data(hotel.database(&browser).await);
    inertia::render("Database/Index", props! {database,problem})
}

#[middleware]
pub async fn maintenance(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let permissions = user.permissions().await?;
    if !permissions.contains(&Permission::DatabaseView)
        || !(permissions.contains(&Permission::DatabaseManage) || permissions.contains(&Permission::DatabaseAnalyze))
    {
        laravel::abort!(403);
    }
    Ok(next.run(request).await)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    hotel: Inject<Hotel>,
    input: ValidRequest<Check>,
) -> laravel::Result<Redirect> {
    if !supported(&input.table) {
        invalid!(table=>"Choose a supported table.");
    }
    let action = match input.operation.as_str() {
        "analyze" => AuditAction::DatabaseAnalyze,
        "check" => AuditAction::DatabaseCheck,
        _ => invalid!(operation=>"Choose a database operation."),
    };
    let permission = if action == AuditAction::DatabaseAnalyze {
        Permission::DatabaseAnalyze
    } else {
        Permission::DatabaseManage
    };
    super::super::authorize_write(user.id, permission).await?;
    let result = hotel
        .check(&input.table, action == AuditAction::DatabaseAnalyze)
        .await
        .map(|_| input.table.clone());
    super::finish(&user, input.request(), action, result, None).await
}

#[middleware]
pub async fn limit_requests(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
    edit: bool,
) -> laravel::Result<Response> {
    let key = format!("database:{}:{edit}", user.id);
    if rate_limit::attempt(&key, Limit::per_minute(if edit { 15 } else { 60 }))
        .await?
        .is_err()
    {
        laravel::abort!(429);
    }
    let password_key = format!("database-password:{}", user.id);
    if edit
        && rate_limit::attempt(&password_key, Limit::per(5, 15.minutes()))
            .await?
            .is_err()
    {
        laravel::abort!(429);
    }
    if !edit
        && rate_limit::attempt(&format!("database-day:{}", user.id), Limit::per_day(1000))
            .await?
            .is_err()
    {
        laravel::abort!(429);
    }
    let ip = request.ip();
    let response = next.run(request).await;
    if edit && response.status().is_success() {
        rate_limit::clear(&password_key).await?;
    }
    if !response.status().is_success() {
        AuditLog::record(&user, AuditAction::DatabaseDenied, None, ip).await?;
    }
    Ok(response.with_header("cache-control", "private, no-store"))
}
