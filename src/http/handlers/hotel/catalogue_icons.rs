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
    let candidates = match art.kind.as_str() {
        "badge"
            if name.len() <= 35
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) =>
        {
            vec![
                ("badges", format!("{name}.gif")),
                ("badges", format!("{name}.png")),
                ("catalogue-icons", format!("badges/{name}.gif")),
                ("catalogue-icons", format!("badges/{name}.png")),
            ]
        }
        "page" if name.bytes().all(|b| b.is_ascii_digit()) => page_images(format!("icon_{name}.png")),
        "header" => page_images(format!("{name}.gif")),
        "furni" => {
            let filename = format!("{}_icon.png", name.replace('*', "_"));
            vec![
                ("furniture", format!("icons/{filename}")),
                ("catalogue-icons", filename),
            ]
        }
        _ => laravel::abort!(404),
    };
    for (folder, relative) in candidates {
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

fn page_images(filename: String) -> Vec<(&'static str, String)> {
    vec![("catalogue-images", filename.clone()), ("catalogue-icons", filename)]
}
