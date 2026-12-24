/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:53.228029
+ Revised: 	2026/12/24 17:56:00.586320
*/

//! The health route, the answers for unknown requests, and the migrations.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use selkar_backend::{SystemClock, server};
use selkar_backend_database::Database;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

async fn ask(database: Database, method: Method, path: &str) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(path).body(Body::empty()).unwrap();
    let answer = server::router(selkar_backend::state(database, Arc::new(SystemClock)).unwrap(), None)
        .oneshot(request)
        .await
        .unwrap();
    let status = answer.status();
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

#[sqlx::test(migrations = false)]
async fn health_answers_the_contract(pool: PgPool) {
    let golden: Value = serde_json::from_str(include_str!("../../../../../contract/health.json")).unwrap();
    let answer = ask(pool.into(), Method::GET, "/api/v1/health").await;
    assert_eq!(answer, (StatusCode::OK, golden));
}

#[sqlx::test(migrations = false)]
async fn health_is_503_without_a_database(pool: PgPool) {
    pool.close().await;
    let (status, body) = ask(pool.into(), Method::GET, "/api/v1/health").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "unavailable");
}

#[sqlx::test(migrations = false)]
async fn unknown_paths_and_methods_answer_json(pool: PgPool) {
    let (status, body) = ask(pool.clone().into(), Method::GET, "/nowhere").await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (StatusCode::NOT_FOUND, &"not_found".into())
    );
    let (status, body) = ask(pool.into(), Method::POST, "/api/v1/health").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(body["error"]["code"], "method_not_allowed");
}

#[sqlx::test(migrations = false)]
async fn migrations_apply_to_an_empty_database_and_again(pool: PgPool) {
    let database = Database::from(pool);
    database.migrate().await.unwrap();
    database.migrate().await.unwrap();
}
