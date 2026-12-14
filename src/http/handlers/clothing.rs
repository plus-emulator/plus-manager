use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::clothing::{Clothing, Import, Rules};
use crate::services::habbo_assets::HabboAssets;
use crate::support::permissions::Permission;

const RESTART: &str = "Clothing saved. Restart the emulator and reload the client to apply the changes.";

#[laravel::query]
pub struct Browse {
    source: Option<String>,
    #[validate(max_length(64))]
    search: Option<String>,
    #[default = 1]
    page: usize,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Settings {
    #[validate(required, max_value(2))]
    club: u8,
    #[validate(required)]
    selectable: bool,
    #[validate(required)]
    sellable: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    keep_pending: Option<bool>,
    #[validate(required, max_kilobytes(256))]
    metadata: UploadedFile,
    #[validate(required, max_kilobytes(16384))]
    bundle: UploadedFile,
}

pub async fn index(Query(query): Query<Browse>, clothing: Inject<Clothing>, provider: Inject<HabboAssets>) -> Page {
    let remote = query.source.as_deref() == Some("habboassets");
    let search = query.search.unwrap_or_default();
    let page = query.page.max(1);
    let (listing, problem) = match clothing.list(&provider, remote, search.clone(), page).await {
        Ok(listing) => (listing, None),
        Err(error) => (Default::default(), Some(error)),
    };
    let converter = provider
        .config()
        .converter
        .as_ref()
        .is_some_and(|p| std::path::Path::new(p).is_absolute());
    inertia::render(
        "Clothing/Index",
        props! {
            remote,
            search,
            page,
            problem,
            converter,
            sets => listing.sets,
            pending => listing.pending.into_iter().map(|item| serde_json::json!({
                "name": item.name, "revision": item.revision, "parts": item.parts
            })).collect::<Vec<_>>(),
            setTypes => listing.set_types,
            libraries => listing.libraries,
            total => listing.total,
            last_page => listing.last_page,
        },
    )
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params((kind, id)): Params<(String, u32)>,
    clothing: Inject<Clothing>,
    input: ValidRequest<Settings>,
) -> laravel::Result<Redirect> {
    let rules = Rules {
        club: input.club,
        selectable: input.selectable,
        sellable: input.sellable,
    };
    let target = format!("{kind}-{id}");
    clothing
        .edit(kind, id, rules)
        .await
        .map_err(|error| invalid("club", error))?;
    AuditLog::record(&user, AuditAction::ClothingUpdate, Some(&target), input.request().ip()).await?;
    Ok(Redirect::back().with("status", RESTART))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    clothing: Inject<Clothing>,
    provider: Inject<HabboAssets>,
    input: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let import = Import::upload(
        &provider,
        &input.metadata,
        &input.bundle,
        input.keep_pending.unwrap_or(false),
    )
    .await
    .map_err(|error| invalid("bundle", error))?;
    save(
        user,
        clothing,
        vec![import],
        AuditAction::ClothingUpload,
        "bundle",
        input.request(),
    )
    .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct Activation {
    #[validate(required, max_length(64))]
    library: String,
    #[validate(required, max_kilobytes(256))]
    metadata: UploadedFile,
}

pub async fn activate(
    Authenticated(user): Authenticated<User>,
    clothing: Inject<Clothing>,
    input: ValidRequest<Activation>,
) -> laravel::Result<Redirect> {
    let import = Import::activate(&input.library, &input.metadata)
        .await
        .map_err(|error| invalid("metadata", error))?;
    save(
        user,
        clothing,
        vec![import],
        AuditAction::ClothingUpload,
        "metadata",
        input.request(),
    )
    .await
}

pub(super) async fn save(
    user: User,
    clothing: Inject<Clothing>,
    imports: Vec<Import>,
    action: AuditAction,
    field: &'static str,
    request: &Request,
) -> laravel::Result<Redirect> {
    let (actor, _) = super::authorize_write(user.id, Permission::ClothingManage).await?;
    let pending = imports.iter().filter(|i| i.pending()).count();
    let message = if pending == imports.len() {
        "Clothing files saved. Add set data before players can wear them."
    } else if pending > 0 {
        "Some clothing is waiting for set data. Restart the emulator and reload the client for the available sets."
    } else {
        RESTART
    };
    let target = clothing.install(imports).await.map_err(|error| invalid(field, error))?;
    AuditLog::record(&actor, action, Some(&target), request.ip()).await?;
    Ok(Redirect::to("/clothing").with("status", message))
}

pub(super) fn invalid(field: &'static str, message: String) -> InvalidInput {
    let mut errors = InvalidInput::new();
    errors.add(field, message);
    errors
}
