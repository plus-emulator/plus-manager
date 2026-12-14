use crate::models::{AuditAction, User};
use crate::services::hotel::{
    Hotel, Result as HotelResult,
    catalogue::{Bundle, MoveOffers, MovePage, OfferPrices, PageDetails, Pricing, Removal, SortPages},
};
use crate::services::rcon::{Rcon, Reload};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::query]
pub struct Filters {
    page_id: Option<i32>,
    #[validate(max_length(100))]
    q: Option<String>,
    #[default = 1]
    #[validate(min_value(1), max_value(100000))]
    page: u32,
}

pub async fn index(hotel: Inject<Hotel>, Query(filters): Query<Filters>) -> Page {
    let page = filters.page;
    let q = filters.q.unwrap_or_default();
    let (catalogue, problem) = super::page_data(hotel.catalogue(filters.page_id, (page - 1) * 40, &q).await);
    inertia::render("Catalogue/Index", props! { catalogue,problem,page,q })
}

async fn publish(
    user: &User,
    request: &Request,
    action: AuditAction,
    result: HotelResult<String>,
    rcon: &Rcon,
) -> laravel::Result<Redirect> {
    super::finish(user, request, action, result, Some((rcon, &[Reload::CATALOG]))).await
}

pub mod pages {
    use super::*;
    use crate::services::assets::Assets;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        assets: Inject<Assets>,
        input: ValidRequest<PageDetails>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.create_page(&input, &assets).await;
        publish(&user, input.request(), AuditAction::PageCreate, result, &rcon).await
    }

    pub async fn update(
        Authenticated(user): Authenticated<User>,
        Params(id): Params<i32>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        assets: Inject<Assets>,
        input: ValidRequest<PageDetails>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.edit_page(id, &input, &assets).await;
        publish(&user, input.request(), AuditAction::PageUpdate, result, &rcon).await
    }

    pub async fn destroy(
        Authenticated(user): Authenticated<User>,
        Params(id): Params<i32>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        request: Request,
    ) -> laravel::Result<Redirect> {
        let result = hotel.delete_page(id).await;
        publish(&user, &request, AuditAction::PageDelete, result, &rcon).await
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
        publish(&user, input.request(), AuditAction::OfferCreate, result, &rcon).await
    }

    pub async fn update(
        Authenticated(user): Authenticated<User>,
        Params(id): Params<i32>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Pricing>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.edit_offer(id, &input).await;
        publish(&user, input.request(), AuditAction::OfferUpdate, result, &rcon).await
    }
}

pub mod furniture {
    use super::*;
    use serde_json::{Value, json};

    pub async fn index(hotel: Inject<Hotel>, Query(filters): Query<Filters>) -> Json<Value> {
        let (items, error) = super::super::page_data(
            hotel
                .catalogue_furniture(filters.q.as_deref().unwrap_or_default())
                .await,
        );
        Json(json!({"items":items.unwrap_or_default(),"error":error}))
    }
}

pub mod roles {
    use super::*;
    use serde_json::{Value, json};

    pub async fn index(hotel: Inject<Hotel>) -> Json<Value> {
        let (roles, error) = super::super::page_data(hotel.catalogue_roles().await);
        Json(json!({"roles":roles.unwrap_or_default(),"error":error}))
    }
}

pub mod page_sorts {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<SortPages>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.sort_pages(&input).await;
        publish(&user, input.request(), AuditAction::PageSort, result, &rcon).await
    }
}

pub mod page_moves {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<MovePage>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.move_page(&input).await;
        publish(&user, input.request(), AuditAction::PageMove, result, &rcon).await
    }
}

pub mod moves {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<MoveOffers>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.move_offers(&input).await;
        publish(&user, input.request(), AuditAction::OffersMove, result, &rcon).await
    }
}

pub mod removals {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Removal>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.remove_offers(&input).await;
        publish(&user, input.request(), AuditAction::OffersRemove, result, &rcon).await
    }
}

pub mod prices {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<OfferPrices>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.update_prices(&input).await;
        publish(&user, input.request(), AuditAction::PricesUpdate, result, &rcon).await
    }
}

pub mod bundles {
    use super::*;

    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Bundle>,
    ) -> laravel::Result<Redirect> {
        let result = hotel.create_bundle(&input).await;
        publish(&user, input.request(), AuditAction::BundleCreate, result, &rcon).await
    }
}
