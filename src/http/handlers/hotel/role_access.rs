use crate::models::{AuditAction, User};
use crate::services::hotel::Hotel;
use crate::services::hotel::roles::AccessChange;
use crate::services::rcon::{Rcon, Reload};
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;

#[laravel::input]
#[validate(authenticated)]
pub struct Access {
    #[validate(required, current_password)]
    current_password: Password,
    #[serde(default)]
    #[validate(bail, max_items(2000), each(regex(r"\A[!-~]{1,191}\z")))]
    original: Vec<String>,
    #[serde(default)]
    #[validate(bail, max_items(2000), each(regex(r"\A[!-~]{1,191}\z")))]
    permissions: Vec<String>,
    #[serde(default)]
    #[validate(max_items(100))]
    limits: Vec<Limit>,
}

#[laravel::input]
pub struct Limit {
    #[validate(required, regex(r"\A[!-~]{1,191}\z"))]
    key: String,
    #[validate(required, min_value(0), max_value(2147483647))]
    value: i64,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i32>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Access>,
) -> laravel::Result<Redirect> {
    let limits: Vec<(String, i32)> = input
        .limits
        .iter()
        .map(|limit| (limit.key.clone(), limit.value as i32))
        .collect();
    let change = AccessChange {
        original: &input.original,
        permissions: &input.permissions,
        limits: &limits,
        wildcards_allowed: user.is_super_admin,
    };
    let result = hotel.change_hotel_role_access(id, &change).await;
    super::finish(
        &user,
        input.request(),
        AuditAction::HotelRolesAccess,
        result,
        Some((&rcon, &[Reload::RANKS])),
    )
    .await
}
