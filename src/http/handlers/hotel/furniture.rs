use crate::http::handlers::authorize_write;
use crate::models::{AuditAction, User};
use crate::services::habbo_assets::HabboAssets;
use crate::services::hotel::{
    Hotel, Result as HotelResult,
    furniture::{Edit, PreparedImport, names},
};
use crate::services::rcon::{Rcon, Reload};
use crate::support::permissions::Permission;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

#[laravel::query]
pub struct Filters {
    #[validate(max_length(70))]
    search: Option<String>,
    source: Option<String>,
    #[default = 1]
    #[validate(min_value(1), max_value(100000))]
    page: u32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required)]
    bundle: UploadedFile,
    #[validate(required, max_length(56))]
    name: String,
    wall: Option<bool>,
}

pub async fn index(hotel: Inject<Hotel>, provider: Inject<HabboAssets>, Query(filters): Query<Filters>) -> Page {
    let page = filters.page;
    let search = filters.search.unwrap_or_default();
    let remote = filters.source.as_deref() == Some("habboassets");
    let (items, suggestions, problem) = if remote {
        let (rows, error) = super::page_data(hotel.suggestions(&provider, page, &search).await);
        (None, rows, error)
    } else {
        let (rows, error) = super::page_data(hotel.furniture(&provider, &search, (page - 1) * 40).await);
        (rows, None, error)
    };
    let token = provider.config().token.is_some();
    let files = provider.config().hotel_files.is_some();
    let converter = provider.config().converter.is_some();
    inertia::render(
        "Furniture/Index",
        props! { items,suggestions,problem,page,search,remote,token,files,converter },
    )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    hotel: Inject<Hotel>,
    provider: Inject<HabboAssets>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let result = hotel
        .upload(&provider, &input.bundle, &input.name, input.wall.unwrap_or(false))
        .await;
    publish(user.id, input.request(), AuditAction::FurnitureCreate, result, &rcon).await
}

async fn publish(
    user_id: u64,
    request: &Request,
    action: AuditAction,
    result: HotelResult<PreparedImport<'_>>,
    rcon: &Rcon,
) -> laravel::Result<Redirect> {
    let prepared = match result {
        Ok(prepared) => prepared,
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };
    let (actor, _) = authorize_write(user_id, Permission::FurnitureManage).await?;
    super::finish(
        &actor,
        request,
        action,
        prepared.publish().await,
        Some((rcon, &[Reload::ITEMS, Reload::CATALOG])),
    )
    .await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u32>,
    hotel: Inject<Hotel>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Edit>,
) -> laravel::Result<Redirect> {
    let result = hotel.edit_item(id, &input).await;
    super::finish(
        &user,
        input.request(),
        AuditAction::FurnitureUpdate,
        result,
        Some((&rcon, &[Reload::ITEMS, Reload::CATALOG])),
    )
    .await
}

pub mod imports {
    use super::*;
    #[laravel::input]
    #[validate(authenticated)]
    pub struct Import {
        #[validate(required, max_length(1800))]
        selection: String,
        wall: Option<bool>,
    }
    pub async fn store(
        Authenticated(user): Authenticated<User>,
        hotel: Inject<Hotel>,
        provider: Inject<HabboAssets>,
        rcon: Inject<Rcon>,
        input: ValidRequest<Import>,
    ) -> laravel::Result<Redirect> {
        let Some(names) = names(&input.selection) else {
            invalid!(selection=>"Choose 1 to 25 different class names.");
        };
        let result = hotel.sync(&provider, names, input.wall.unwrap_or(false)).await;
        publish(user.id, input.request(), AuditAction::FurnitureImport, result, &rcon).await
    }
}
