/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 17:08:58.618767
+ Revised: 	2026/12/24 17:55:59.756514
*/

//! The web app, served from a folder on the API's own address: its sign-in cookie is `SameSite=Strict`, and no
//! cross-origin rule is needed. Unknown paths under `/api` still answer as the API does.

use std::path::Path;

use axum::Router;
use axum::extract::Request;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderName, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{Next, from_fn};
use axum::response::Response;
use axum::routing::any;
use selkar_backend_api_shared::ApiError;
use tower_http::services::ServeDir;

/// Nothing is loaded from or sent anywhere else. Dioxus runs its own scripts through `eval`, and its page starts them
/// inline.
const POLICY: &str = "default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval'; \
    style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; object-src 'none'; base-uri 'self'; \
    form-action 'self'; frame-ancestors 'none'";
/// The build names each of these after its content, so a name never holds anything else.
const NAMED_BY_CONTENT: &str = "/assets/";

/// The site in `folder`, for every path that isn't the API's.
pub fn site(folder: &Path) -> Router {
    Router::new()
        .route("/api/{*rest}", any(|| async { ApiError::not_found() }))
        .fallback_service(ServeDir::new(folder))
        .layer(from_fn(headers))
}

async fn headers(request: Request, next: Next) -> Response {
    let is_named = request.uri().path().starts_with(NAMED_BY_CONTENT);
    let mut response = next.run(request).await;
    let is_kept = is_named && response.status() == StatusCode::OK;
    let cache = if is_kept {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let added: [(HeaderName, &str); 5] = [
        (CACHE_CONTROL, cache),
        (CONTENT_SECURITY_POLICY, POLICY),
        (REFERRER_POLICY, "no-referrer"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (X_FRAME_OPTIONS, "DENY"),
    ];
    for (name, value) in added {
        response.headers_mut().insert(name, HeaderValue::from_static(value));
    }
    response
}
