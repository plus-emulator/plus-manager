use laravel::http::{Next, Request, Response, middleware};
use laravel::view;

/// Allows only the panel's own files and the inline scripts that carry this response's nonce.
#[middleware]
pub async fn send_content_security_policy(request: Request, next: Next) -> Response {
    let nonce = laravel::str::random(32);
    view::use_csp_nonce(&nonce);
    let dev_server = vite_dev_server().await;

    let response = next.run(request).await;

    response.with_header("content-security-policy", policy(&nonce, dev_server.as_deref()))
}

fn policy(nonce: &str, dev_server: Option<&str>) -> String {
    let dev = dev_server.map(|url| format!(" {url}")).unwrap_or_default();
    let socket = dev_server
        .map(|url| format!(" {url} {}", url.replacen("http", "ws", 1)))
        .unwrap_or_default();

    [
        "default-src 'self'".to_owned(),
        format!("script-src 'self' 'nonce-{nonce}'{dev}"),
        format!("style-src 'self' 'unsafe-inline'{dev}"),
        format!("img-src 'self' data: blob:{dev}"),
        format!("font-src 'self' data:{dev}"),
        format!("connect-src 'self'{socket}"),
        "object-src 'none'".to_owned(),
        "base-uri 'self'".to_owned(),
        "form-action 'self'".to_owned(),
        "frame-ancestors 'none'".to_owned(),
    ]
    .join("; ")
}

/// `npm run dev` serves the scripts, styles and fonts from the Vite dev server and pushes changes
/// over a websocket. Vite writes the server's URL to `public/hot` while it runs.
async fn vite_dev_server() -> Option<String> {
    let config = laravel::config();
    if !config.app.env.is_local() {
        return None;
    }
    let url = tokio::fs::read_to_string(config.app.public_path("hot")).await.ok()?;
    let url = url.trim().trim_end_matches('/');

    (url.starts_with("http") && !url.contains([' ', ';', '\''])).then(|| url.to_owned())
}
