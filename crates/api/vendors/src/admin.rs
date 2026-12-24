/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.819277
+ Revised: 	2026/12/24 14:03:06.119224
*/

//! What admins do with vendors: list them by status, and decide.

use axum::Json as Answer;
use axum::extract::State;
use selkar_backend_api_shared::{Admin, ApiError, AppState, Json, Path, Query};
use selkar_backend_vendors::{Decided, Decision, Page, VendorStatus, note};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::{Expand, OwnVendor, shown};

const LIMIT_MAX: i64 = 100;

#[derive(Deserialize)]
pub(crate) struct Wanted {
    status: VendorStatus,
    #[serde(default)]
    after: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    20
}

pub(crate) async fn list(
    Admin(_): Admin,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
    Query(expand): Query<Expand>,
) -> Result<Answer<Value>, ApiError> {
    if !(1..=LIMIT_MAX).contains(&wanted.limit) {
        return Err(ApiError::invalid("invalid_limit", "A page has 1 to 100 entries."));
    }
    let page = Page {
        after: wanted.after,
        limit: wanted.limit,
    };
    let vendors = state.vendors.vendors(wanted.status, page).await?;
    Ok(Answer(json!({ "data": shown(&state, vendors, &expand).await? })))
}

#[derive(Deserialize)]
pub(crate) struct Verdict {
    status: VendorStatus,
    note: Option<String>,
}

pub(crate) async fn decide(
    Admin(session): Admin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(verdict): Json<Verdict>,
) -> Result<Answer<OwnVendor>, ApiError> {
    let admin = session.account.id;
    let status = verdict.status;
    let decision = Decision {
        admin,
        status,
        note: note(verdict.note.as_deref())?,
        at: state.clock.now(),
    };
    match state.vendors.decide(id, decision).await? {
        Decided::Done(vendor) => {
            let status = status.as_str();
            tracing::info!(target: "selkar_backend::admin", admin = admin.0, vendor = id, status, "vendor decided");
            Ok(Answer(vendor.into()))
        }
        Decided::NotFrom(now) => {
            let next: Vec<_> = now.next().iter().map(|status| status.as_str()).collect();
            let message = format!("This shop is {}; it can become: {}.", now.as_str(), next.join(", "));
            Err(ApiError::conflict("status_not_allowed", message))
        }
        Decided::Missing => Err(ApiError::not_found()),
    }
}
