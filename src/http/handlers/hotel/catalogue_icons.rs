use crate::services::assets::Assets;
use crate::services::hotel::catalogue::PageArtwork;
use laravel::http::File;
use laravel::prelude::*;

#[laravel::query]
pub struct Artwork {
    kind: String,
    name: String,
}

pub async fn index(assets: Inject<Assets>) -> laravel::Result<Json<PageArtwork>> {
    Ok(Json(PageArtwork::available(&assets).await?))
}

pub async fn show(Query(art): Query<Artwork>, assets: Inject<Assets>) -> laravel::Result<File> {
    let name = art.name;
    if name.is_empty() || name.len() > 200 || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
        laravel::abort!(404);
    }
    let (key, filename) = match art.kind.as_str() {
        "page" if name.bytes().all(|b| b.is_ascii_digit()) => ("catalogue-images", format!("icon_{name}.png")),
        "header" => ("catalogue-images", format!("{name}.gif")),
        "furni" => ("furniture", format!("{}_icon.png", name.replace('*', "_"))),
        _ => laravel::abort!(404),
    };
    let path = if key == "furniture" {
        format!("icons/{filename}")
    } else {
        filename.clone()
    };
    for (folder, relative) in [(key, path), ("catalogue-icons", filename)] {
        let Some(root) = assets.root(folder) else {
            continue;
        };
        let Ok(file) = assets.file(root, &relative) else {
            continue;
        };
        if file == root.path.canonicalize()?.join(relative) {
            return Ok(File::new(file));
        }
    }
    laravel::abort!(404)
}
