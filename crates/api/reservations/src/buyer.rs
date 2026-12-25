/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:07.753761
+ Revised: 	2026/12/25 17:55:31.324925
*/

//! What buyers do: sign up, change it, leave, and see their sign-ups.

use axum::Json as Answer;
use axum::extract::State;
use selkar_backend_api_shared::{ApiError, AppState, CurrentAccount, Expand, Json, Paging, Path, Query, access};
use selkar_backend_reservations::{Leave, SignUp};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::LOG;
use crate::answer::{Shown, with_preorders};

#[derive(Deserialize)]
pub(crate) struct Wish {
    quantity: i32,
}

pub(crate) async fn sign_up(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
    Json(wish): Json<Wish>,
) -> Result<Answer<Shown>, ApiError> {
    let buyer = session.account.id;
    let (_, _, is_own) = access::visible(&state, preorder, Some(buyer)).await?;
    if is_own {
        return Err(ApiError::conflict(
            "own_preorder",
            "You can't sign up for your own preorder.",
        ));
    }
    let sign_up = SignUp {
        preorder,
        buyer,
        quantity: wish.quantity,
        at: state.clock.now(),
    };
    let reservation = state.reservations.sign_up(sign_up).await??;
    let (id, status) = (reservation.id, reservation.status.as_str());
    tracing::info!(target: LOG, reservation = id, preorder, status, "signed up");
    Ok(Answer(reservation.into()))
}

pub(crate) async fn mine(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
) -> Result<Answer<Shown>, ApiError> {
    let found = state.reservations.reservation_of(preorder, session.account.id).await?;
    found.map(|found| Answer(found.into())).ok_or_else(ApiError::not_found)
}

pub(crate) async fn cancel(
    state: State<AppState>,
    account: CurrentAccount,
    preorder: Path<i64>,
) -> Result<Answer<Shown>, ApiError> {
    leave(state, account, preorder, Leave::Cancel).await
}

pub(crate) async fn decline(
    state: State<AppState>,
    account: CurrentAccount,
    preorder: Path<i64>,
) -> Result<Answer<Shown>, ApiError> {
    leave(state, account, preorder, Leave::Decline).await
}

/// Asks nothing about the vendor, so a buyer can leave a suspended vendor's preorder too.
async fn leave(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(preorder): Path<i64>,
    how: Leave,
) -> Result<Answer<Shown>, ApiError> {
    let when = (how, state.clock.now());
    let left = state.reservations.leave(preorder, session.account.id, when).await??;
    let (id, status) = (left.id, left.status.as_str());
    tracing::info!(target: LOG, reservation = id, preorder, status, "the buyer left");
    Ok(Answer(left.into()))
}

pub(crate) async fn all_mine(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    (Query(paging), Query(expand)): (Query<Paging>, Query<Expand>),
) -> Result<Answer<Value>, ApiError> {
    let buyer = session.account.id;
    let found = state.reservations.reservations_by(buyer, paging.page()?).await?;
    let shown = with_preorders(&state, (buyer, found), &expand).await?;
    Ok(Answer(json!({ "data": shown })))
}
