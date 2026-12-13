use crate::models::{AuditAction, User};
use crate::services::hotel::{Hotel, database::supported};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::input]
#[validate(authenticated)]
pub struct Check {
    table: String,
    operation: String,
}

pub async fn show(hotel: Inject<Hotel>) -> Page {
    let (database, problem) = super::page_data(hotel.database().await);
    inertia::render("Database/Index", props! {database,problem})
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
    let result = hotel
        .check(&input.table, action == AuditAction::DatabaseAnalyze)
        .await
        .map(|_| input.table.clone());
    super::finish(&user, input.request(), action, result, None).await
}
