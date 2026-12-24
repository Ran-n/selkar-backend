/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:08.025488
+ Revised: 	2026/12/24 14:36:08.025488
*/

//! Sign-ups: for buyers, and for the preorder's vendor.

mod answer;
mod buyer;
mod vendor;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{get, post, put};
use selkar_backend_api_shared::AppState;

const LOG: &str = "selkar_backend::reservations";
/// Room for about 20,000 sign-ups in one request, because an allocation is applied whole or not at all.
const BULK_LIMIT: usize = 1024 * 1024;

/// The routes of this crate.
pub fn routes() -> Router<AppState> {
    let bulk = Router::new()
        .route("/api/v1/preorders/{id}/allocation", put(vendor::allocate))
        .route("/api/v1/preorders/{id}/reservations/bulk-status", post(vendor::settle))
        .layer(DefaultBodyLimit::max(BULK_LIMIT));
    let own = get(buyer::mine).put(buyer::sign_up).delete(buyer::cancel);
    Router::new()
        .route("/api/v1/preorders/{id}/reservation", own)
        .route("/api/v1/preorders/{id}/reservation/decline", post(buyer::decline))
        .route("/api/v1/me/reservations", get(buyer::all_mine))
        .route("/api/v1/preorders/{id}/reservations", get(vendor::list))
        .merge(bulk)
}
