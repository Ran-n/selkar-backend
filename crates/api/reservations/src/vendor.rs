/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:08.469070
+ Revised: 	2026/12/25 17:55:31.976642
*/

//! What a preorder's vendor does with its sign-ups: list them, share out the units, cancel, and mark collected.

use axum::Json as Answer;
use axum::extract::State;
use axum::http::StatusCode;
use selkar_backend_api_shared::{ApiError, AppState, CurrentAccount, Json, Paging, Path, Query, access};
use selkar_backend_preorders::Sharing;
use selkar_backend_reservations::Settle;
use selkar_backend_vendors::note;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::LOG;
use crate::answer::ForVendor;

pub(crate) async fn list(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
    Query(paging): Query<Paging>,
) -> Result<Answer<Value>, ApiError> {
    let (_, _, is_own) = access::visible(&state, preorder, Some(session.account.id)).await?;
    if !is_own {
        return Err(ApiError::forbidden());
    }
    let found = state.reservations.reservations_for(preorder, paging.page()?).await?;
    let shown: Vec<ForVendor> = found.into_iter().map(Into::into).collect();
    Ok(Answer(json!({ "data": shown })))
}

pub(crate) async fn share_out(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
    Json(sharing): Json<Sharing>,
) -> Result<StatusCode, ApiError> {
    access::changeable(&state, preorder, session.account.id).await?;
    let now = state.clock.now();
    let changed = state.reservations.share_out(preorder, sharing, now).await??;
    tracing::info!(target: LOG, preorder, limit = sharing.limit, changed = changed.len(), "units shared out");
    Ok(StatusCode::NO_CONTENT)
}

/// What a vendor can do to many sign-ups at once.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum End {
    Collected,
    CancelledByVendor,
}

#[derive(Deserialize)]
pub(crate) struct Ending {
    reservations: Vec<i64>,
    status: End,
    note: Option<String>,
}

pub(crate) async fn settle(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
    Json(body): Json<Ending>,
) -> Result<StatusCode, ApiError> {
    access::changeable(&state, preorder, session.account.id).await?;
    let settle = Settle {
        reservations: body.reservations,
        is_collected: body.status == End::Collected,
        note: note(body.note.as_deref())?,
        at: state.clock.now(),
    };
    let status = settle.status().as_str();
    let changed = state.reservations.settle(preorder, settle).await??;
    tracing::info!(target: LOG, preorder, changed = changed.len(), status, "sign-ups settled");
    Ok(StatusCode::NO_CONTENT)
}
