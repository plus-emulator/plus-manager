use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::services::assets::{AssetError, Assets, clean};
use crate::services::habbo_assets::HabboAssets;

#[laravel::query]
pub struct Browse {
    path: Option<String>,
    search: Option<String>,
    #[default = 1]
    page: usize,
}

pub async fn index(assets: Inject<Assets>) -> Page {
    let roots = assets.roots().to_vec();

    inertia::render("Assets/Index", props! { roots })
}

pub async fn show(
    Params(key): Params<String>,
    Query(browse): Query<Browse>,
    assets: Inject<Assets>,
    provider: Inject<HabboAssets>,
) -> laravel::Result<Page> {
    let Some(root) = assets.root(&key) else {
        laravel::abort!(404);
    };
    let path = browse.path.unwrap_or_default();
    let Some(cleaned) = clean(&path) else {
        laravel::abort!(404);
    };

    let entries = match assets.list(root, &path, browse.search.as_deref(), browse.page).await {
        Ok(entries) => entries,
        Err(AssetError::NotFound) => laravel::abort!(404),
        Err(error) => return Err(laravel::Error::msg(error.to_string())),
    };

    let game_folder = assets.game_folder(root, &cleaned, provider.config().hotel_files.as_deref());
    Ok(inertia::render(
        "Assets/Show",
        props! {
            root => root.clone(),
            roots => assets.roots().to_vec(),
            path => cleaned,
            search => browse.search,
            entries,
            game_folder,
            max_upload_mb => assets.max_upload_mb(),
        },
    ))
}
