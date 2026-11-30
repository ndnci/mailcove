//! Embedded web UI (`web/dist`) served with SPA fallback. Built without the `ui` feature, the
//! server is headless and `/` only describes the API.

use axum::Router;

use crate::state::AppState;

#[cfg(feature = "ui")]
mod embedded {
    use axum::body::Body;
    use axum::http::{header, HeaderValue, StatusCode, Uri};
    use axum::response::{IntoResponse, Response};

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../web/dist/"]
    struct Assets;

    const CSP: &str = "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; \
                       frame-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'self'";

    fn serve(path: &str) -> Option<Response> {
        let file = Assets::get(path)?;
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        let mut res = Response::new(Body::from(file.data.into_owned()));
        let headers = res.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")),
        );
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        if path.ends_with(".html") {
            headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
        }
        Some(res)
    }

    pub async fn handler(uri: Uri) -> Response {
        let path = uri.path().trim_start_matches('/');
        if path.starts_with("api/") {
            return StatusCode::NOT_FOUND.into_response();
        }
        if !path.is_empty() {
            if let Some(res) = serve(path) {
                return res;
            }
            // Missing hashed asset: do not mask it with the SPA shell.
            if path.starts_with("assets/") {
                return StatusCode::NOT_FOUND.into_response();
            }
        }
        serve("index.html").unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
    }
}

#[cfg(feature = "ui")]
pub fn routes() -> Router<AppState> {
    Router::new().fallback(embedded::handler)
}

#[cfg(not(feature = "ui"))]
pub fn routes() -> Router<AppState> {
    use axum::routing::get;
    use axum::Json;
    Router::new().route(
        "/",
        get(|| async {
            Json(serde_json::json!({
                "name": "Mailcove",
                "version": env!("CARGO_PKG_VERSION"),
                "edition": "headless",
                "api": "/api/v1",
                "docs": "https://ndnci.github.io/mailcove/",
            }))
        }),
    )
}
