use crate::models::{AuditAction, User};
use crate::services::hotel::Hotel;
use crate::services::hotel::roles::RoleDetails;
use crate::services::rcon::{Rcon, Reload};
use crate::support::permissions::Permission;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::input]
#[validate(authenticated)]
pub struct RoleForm {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(regex(r"\A[a-z][a-z0-9_]{1,47}\z"))]
    slug: Option<String>,
    #[validate(required, max_length(100))]
    name: String,
    #[validate(max_length(255))]
    description: Option<String>,
    #[validate(required, min_value(0), max_value(100000))]
    weight: i32,
    #[validate(required, min_value(1), max_value(7))]
    security_level: u8,
    #[validate(regex(r"\A[A-Za-z0-9_]{0,64}\z"))]
    badge_code: Option<String>,
    is_staff: bool,
    is_hidden: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Removal {
    #[validate(required, current_password)]
    current_password: Password,
}

impl RoleForm {
    fn role(&self) -> RoleDetails<'_> {
        RoleDetails {
            name: self.name.trim(),
            description: self.description.as_deref().unwrap_or_default().trim(),
            weight: self.weight,
            security_level: self.security_level,
            badge_code: self.badge_code.as_deref().unwrap_or_default(),
            is_staff: self.is_staff,
            is_hidden: self.is_hidden,
        }
    }
}

pub async fn index(Authenticated(user): Authenticated<User>, hotel: Inject<Hotel>) -> laravel::Result<Page> {
    let (hotel, problem) = super::page_data(hotel.hotel_roles().await);
    let can_manage = user.permissions().await?.contains(&Permission::HotelRolesManage);
    let can_use_wildcards = user.is_super_admin;
    Ok(inertia::render(
        "HotelRoles/Index",
        props! { hotel, problem, can_manage, can_use_wildcards },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<RoleForm>,
) -> laravel::Result<Redirect> {
    let Some(slug) = input.slug.as_deref() else {
        invalid!(slug => "Choose a slug.");
    };
    let result = hotel.create_hotel_role(slug, &input.role()).await;
    super::finish(
        &user,
        input.request(),
        AuditAction::HotelRolesCreate,
        result,
        Some((&rcon, &[Reload::RANKS])),
    )
    .await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i32>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<RoleForm>,
) -> laravel::Result<Redirect> {
    let result = hotel.edit_hotel_role(id, &input.role()).await;
    super::finish(
        &user,
        input.request(),
        AuditAction::HotelRolesUpdate,
        result,
        Some((&rcon, &[Reload::RANKS])),
    )
    .await
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i32>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Removal>,
) -> laravel::Result<Redirect> {
    let result = hotel.delete_hotel_role(id).await;
    super::finish(
        &user,
        input.request(),
        AuditAction::HotelRolesDelete,
        result,
        Some((&rcon, &[Reload::RANKS])),
    )
    .await
}
