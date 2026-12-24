/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:47.194448
+ Revised: 	2026/12/24 12:21:47.194448
*/

//! `GET /api/v1/health`: 200 when the service and its database work, 503 otherwise.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use selkar_backend_api_shared::{ApiError, AppState};
use serde_json::{Value, json};

/// The health route.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/health", get(health))
}

async fn health(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state.health.check().await.map_err(|error| {
        tracing::error!(target: "selkar_backend::health", %error, "health check failed");
        ApiError::unavailable()
    })?;
    Ok(Json(json!({ "status": "ok" })))
}
