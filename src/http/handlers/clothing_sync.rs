use laravel::prelude::*;
use laravel::validation::ValidRequest;

use super::clothing;
use crate::models::{AuditAction, User};
use crate::services::clothing::{Clothing, Import};
use crate::services::habbo_assets::HabboAssets;

#[laravel::input]
#[validate(authenticated)]
pub struct Selection {
    #[validate(required, min_items(1), max_items(12), each(max_length(80)))]
    libraries: Vec<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    clothing: Inject<Clothing>,
    provider: Inject<HabboAssets>,
    input: ValidRequest<Selection>,
) -> laravel::Result<Redirect> {
    let imports = Import::sync(&provider, &input.libraries)
        .await
        .map_err(|error| clothing::invalid("libraries", error))?;
    clothing::save(
        user,
        clothing,
        imports,
        AuditAction::ClothingSync,
        "libraries",
        input.request(),
    )
    .await
}
