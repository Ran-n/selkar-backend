/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.819277
+ Revised: 	2026/12/25 17:55:32.274482
*/

//! What admins do with vendors: list them by status, and decide.

use axum::Json as Answer;
use axum::extract::State;
use selkar_backend_api_shared::{Admin, ApiError, AppState, Expand, Json, Paging, Path, Query};
use selkar_backend_vendors::{Decided, Decision, VendorStatus, note};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::answer::{OwnVendor, Owner, shown};

#[derive(Deserialize)]
pub(crate) struct Wanted {
    status: VendorStatus,
}

pub(crate) async fn list(
    Admin(_): Admin,
    State(state): State<AppState>,
    (Query(wanted), Query(paging), Query(expand)): (Query<Wanted>, Query<Paging>, Query<Expand>),
) -> Result<Answer<Value>, ApiError> {
    let vendors = state.vendors.vendors(wanted.status, paging.page()?).await?;
    Ok(Answer(
        json!({ "data": shown(&state, (vendors, Owner::for_admin), &expand).await? }),
    ))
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
            let next = now.next().iter().map(|status| status.as_str());
            Err(ApiError::not_allowed("shop", now.as_str(), next))
        }
        Decided::Missing => Err(ApiError::not_found()),
    }
}
