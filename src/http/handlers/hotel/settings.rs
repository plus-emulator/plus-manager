use crate::models::{AuditAction, User};
use crate::services::hotel::{Hotel, settings::limit};
use crate::services::rcon::{Rcon, Reload};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::input]
#[validate(authenticated)]
pub struct Change {
    #[validate(required, max_length(100))]
    key: String,
    value: u32,
    #[validate(max_length(10))]
    previous: Option<String>,
}

pub async fn index(hotel: Inject<Hotel>) -> Page {
    let (settings, problem) = super::page_data(hotel.settings().await);
    inertia::render("Hotel/Index", props! {settings,problem})
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Change>,
) -> laravel::Result<Redirect> {
    let Some(max) = limit(&input.key) else {
        invalid!(key=>"Choose a supported hotel setting.");
    };
    if input.value > max {
        invalid!(value=>"This value is outside the allowed range.");
    }
    let result = hotel
        .save_setting(&input.key, input.value, input.previous.as_deref().unwrap_or_default())
        .await
        .map(|_| input.key.clone());
    super::finish(
        &user,
        input.request(),
        AuditAction::HotelUpdate,
        result,
        Some((&rcon, &[Reload::SETTINGS])),
    )
    .await
}
