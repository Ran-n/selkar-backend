/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 17:08:58.693712
+ Revised: 	2026/12/24 17:56:01.247681
*/

//! The web app beside the API: each keeps to its own paths.

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use http_body_util::BodyExt;
use selkar_backend::{SystemClock, server};
use sqlx::PgPool;
use tower::ServiceExt;

/// A site of two files, deleted at the end.
struct Site(PathBuf);

impl Site {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("selkar-site-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("assets")).unwrap();
        std::fs::write(folder.join("index.html"), "<h1>Selkar</h1>").unwrap();
        std::fs::write(folder.join("assets/app-1a2b.wasm"), "wasm").unwrap();
        std::fs::write(folder.with_extension("secret"), "secret").unwrap();
        Self(folder)
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("secret"));
    }
}

fn header<'a>(answer: &'a Response, name: &str) -> &'a str {
    answer.headers().get(name).map_or("", |value| value.to_str().unwrap())
}

#[sqlx::test(migrations = false)]
async fn the_site_and_the_api_keep_to_their_own_paths(pool: PgPool) {
    let site = Site::new();
    let state = selkar_backend::state(pool.into(), Arc::new(SystemClock)).unwrap();
    let router = server::router(state, Some(&site.0));
    let ask = |path: &str| {
        let request = Request::get(path).body(Body::empty()).unwrap();
        router.clone().oneshot(request)
    };

    let page = ask("/").await.unwrap();
    assert_eq!(
        (page.status(), header(&page, "cache-control")),
        (StatusCode::OK, "no-cache")
    );
    assert!(header(&page, "content-security-policy").contains("frame-ancestors 'none'"));
    assert_eq!(page.into_body().collect().await.unwrap().to_bytes(), "<h1>Selkar</h1>");

    let asset = ask("/assets/app-1a2b.wasm").await.unwrap();
    assert_eq!(header(&asset, "content-type"), "application/wasm");
    assert!(header(&asset, "cache-control").contains("immutable"));

    let gone = ask("/assets/old.wasm").await.unwrap();
    assert_eq!(
        (gone.status(), header(&gone, "cache-control")),
        (StatusCode::NOT_FOUND, "no-cache")
    );

    let outside = format!("/../selkar-site-{}.secret", std::process::id());
    for path in [outside.replace("..", "%2e%2e"), outside] {
        assert_ne!(ask(&path).await.unwrap().status(), StatusCode::OK, "{path}");
    }

    assert_eq!(ask("/api/v1/health").await.unwrap().status(), StatusCode::OK);
    let unknown = ask("/api/v1/nothing").await.unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    assert_eq!(header(&unknown, "content-type"), "application/json");
}
