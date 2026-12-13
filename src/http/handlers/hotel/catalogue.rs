use crate::models::{AuditAction, User};
use crate::services::hotel::{
    Hotel,
    catalogue::{PageDetails, Pricing},
};
use crate::services::rcon::{Rcon, Reload};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::query]
pub struct Filters {
    page_id: Option<i32>,
    #[default = 1]
    #[validate(min_value(1), max_value(100000))]
    page: u32,
}

pub async fn index(hotel: Inject<Hotel>, Query(filters): Query<Filters>) -> Page {
    let page = filters.page;
    let (catalogue, problem) = super::page_data(hotel.catalogue(filters.page_id, (page - 1) * 40).await);
    inertia::render("Catalogue/Index", props! { catalogue,problem,page })
}

pub mod pages {
    use super::*;
    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<PageDetails>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.create_page(&input).await;
        super::super::finish(
            &user,
            input.request(),
            AuditAction::PageCreate,
            result,
            Some((&rcon, &[Reload::CATALOG])),
        )
        .await
    }

    pub async fn update(
        Authenticated(user): Authenticated<User>,
        Params(id): Params<i32>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<PageDetails>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.edit_page(id, &input).await;
        super::super::finish(
            &user,
            input.request(),
            AuditAction::PageUpdate,
            result,
            Some((&rcon, &[Reload::CATALOG])),
        )
        .await
    }
}

pub mod offers {
    use super::*;
    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Pricing>,
    ) -> laravel::Result<Redirect> {
        let Some(page) = input.page_id else {
            invalid!(page_id=>"Choose a catalogue page.");
        };
        let Some(furniture) = input.furniture_id else {
            invalid!(furniture_id=>"Choose a furniture ID.");
        };
        let result = hotel.create_offer(&input, page, furniture).await;
        super::super::finish(
            &user,
            input.request(),
            AuditAction::OfferCreate,
            result,
            Some((&rcon, &[Reload::CATALOG])),
        )
        .await
    }

    pub async fn update(
        Authenticated(user): Authenticated<User>,
        Params(id): Params<i32>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Pricing>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.edit_offer(id, &input).await;
        super::super::finish(
            &user,
            input.request(),
            AuditAction::OfferUpdate,
            result,
            Some((&rcon, &[Reload::CATALOG])),
        )
        .await
    }
}
