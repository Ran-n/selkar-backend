/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.007897
+ Revised: 	2026/12/24 13:03:00.710658
*/

//! Vendor profiles: applying and editing for the owner, reading for everyone, deciding for admins.

mod admin;
mod answer;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json as Answer, Router};
use selkar_backend_accounts::StoreError;
use selkar_backend_api_shared::{ApiError, AppState, CurrentAccount, Json, Path};
use selkar_backend_vendors::{Profile, VendorStatus};
use serde::Deserialize;

use crate::answer::{OwnVendor, PublicVendor};

/// The routes of this crate.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/vendors", post(apply))
        .route("/api/v1/vendors/{id}", get(read).patch(edit))
        .route("/api/v1/me/vendor", get(mine))
        .route("/api/v1/admin/vendors", get(admin::list))
        .route("/api/v1/admin/vendors/{id}/status", post(admin::decide))
}

#[derive(Deserialize)]
struct Application {
    name: String,
    #[serde(default)]
    description: String,
}

async fn apply(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Json(body): Json<Application>,
) -> Result<(StatusCode, Answer<OwnVendor>), ApiError> {
    let profile = Profile::new(&body.name, &body.description)?;
    let owner = session.account.id;
    if state.vendors.vendor_of(owner).await?.is_some() {
        return Err(ApiError::conflict("already_vendor", "This account has a shop already."));
    }
    let added = state.vendors.add_vendor(owner, profile, state.clock.now()).await;
    let vendor = added.map_err(name_taken)?;
    tracing::info!(target: "selkar_backend::vendors", vendor = vendor.id, "vendor applied");
    Ok((StatusCode::CREATED, Answer(vendor.into())))
}

fn name_taken(error: StoreError) -> ApiError {
    match error {
        StoreError::Taken => ApiError::conflict("name_taken", "Another shop has this name."),
        failed => failed.into(),
    }
}

/// Only approved vendors exist for others.
async fn read(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Answer<PublicVendor>, ApiError> {
    let vendor = state.vendors.vendor(id).await?;
    let shown = vendor.filter(|vendor| vendor.status == VendorStatus::Approved);
    shown
        .map(|vendor| Answer(vendor.into()))
        .ok_or_else(ApiError::not_found)
}

async fn mine(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
) -> Result<Answer<OwnVendor>, ApiError> {
    let vendor = state.vendors.vendor_of(session.account.id).await?;
    vendor
        .map(|vendor| Answer(vendor.into()))
        .ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
struct Edit {
    name: Option<String>,
    description: Option<String>,
}

async fn edit(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(id): Path<i64>,
    Json(body): Json<Edit>,
) -> Result<Answer<OwnVendor>, ApiError> {
    let vendor = state.vendors.vendor(id).await?.ok_or_else(ApiError::not_found)?;
    if vendor.account != session.account.id {
        return Err(ApiError::forbidden());
    }
    let name = body.name.unwrap_or(vendor.name);
    let description = body.description.unwrap_or(vendor.description);
    let edited = state.vendors.edit_vendor(id, Profile::new(&name, &description)?).await;
    Ok(Answer(edited.map_err(name_taken)?.into()))
}
