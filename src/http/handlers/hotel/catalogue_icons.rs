use crate::services::assets::Assets;
use laravel::http::File;
use laravel::prelude::*;

#[laravel::query]
pub struct Artwork {
    kind: String,
    name: String,
}

pub async fn show(Query(art): Query<Artwork>, assets: Inject<Assets>) -> laravel::Result<File> {
    let name = art.name;
    if name.is_empty() || name.len() > 200 || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
        laravel::abort!(404);
    }
    let (key, path) = match art.kind.as_str() {
        "page" if name.bytes().all(|b| b.is_ascii_digit()) => ("catalogue-images", format!("icon_{name}.png")),
        "header" => ("catalogue-images", format!("{name}.gif")),
        "furni" => ("furniture", format!("icons/{name}_icon.png")),
        _ => laravel::abort!(404),
    };
    let Some(root) = assets.root(key) else {
        laravel::abort!(404);
    };
    let Ok(file) = assets.file(root, &path) else {
        laravel::abort!(404);
    };
    if file != root.path.canonicalize()?.join(path) {
        laravel::abort!(404);
    }
    Ok(File::new(file))
}
