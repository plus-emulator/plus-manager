use laravel::http::{Next, Request, Response, middleware};
use reqwest::Url;

#[middleware]
pub async fn redirect_to_page(request: Request, next: Next) -> Response {
    if request.method().is_safe() {
        return next.run(request).await;
    }

    let path = request.path().to_owned();
    let response = next.run(request).await;
    if response.status().is_redirection()
        && let Some(location) = response.headers().get("location").and_then(|value| value.to_str().ok())
        && is_resource(location)
    {
        return response.with_header("location", section(&path));
    }
    response
}

// A background GET can be the session's last URL when the browser omits the referrer.
fn is_resource(location: &str) -> bool {
    let url = Url::parse(location).ok();
    let path = url
        .as_ref()
        .map_or_else(|| location.split(['?', '#']).next().unwrap_or_default(), Url::path);
    matches!(
        path,
        "/catalogue/icons" | "/catalogue/artwork" | "/catalogue/roles" | "/catalogue/furniture"
    ) || path
        .strip_prefix("/assets/")
        .is_some_and(|tail| tail.ends_with("/file"))
}

fn section(path: &str) -> &str {
    if let Some(directory) = path.strip_suffix("/files")
        && let Some(root) = directory.strip_prefix("/assets/")
        && valid_slug(root)
    {
        return directory;
    }
    let name = path.split('/').nth(1).unwrap_or_default();
    match name {
        "client-plugins" => "/plugins",
        _ if valid_slug(name) => &path[..name.len() + 1],
        _ => "/",
    }
}

fn valid_slug(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}
