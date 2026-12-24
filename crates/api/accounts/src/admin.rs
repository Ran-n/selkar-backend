/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:51.658046
+ Revised: 	2026/12/24 13:02:58.166197
*/

//! What admins do with accounts: find one by its email, and set its type.

use axum::Json as Answer;
use axum::extract::State;
use selkar_backend_accounts::{Account, AccountId, AccountKind, Email};
use selkar_backend_api_shared::{Admin, ApiError, AppState, Json, Path, Query};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Wanted {
    email: String,
}

/// The whole email is needed, so the list of accounts can't be browsed.
pub(crate) async fn find(
    Admin(_): Admin,
    State(state): State<AppState>,
    Query(wanted): Query<Wanted>,
) -> Result<Answer<Account>, ApiError> {
    let account = state.accounts.account_by_email(Email::parse(&wanted.email)?).await?;
    account.map(Answer).ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
pub(crate) struct Change {
    kind: AccountKind,
}

pub(crate) async fn set_kind(
    Admin(session): Admin,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(change): Json<Change>,
) -> Result<Answer<Account>, ApiError> {
    let admin = session.account.id;
    let changed = state
        .accounts
        .set_kind(admin, AccountId(id), (change.kind, state.clock.now()))
        .await?;
    let account = changed.ok_or_else(ApiError::not_found)?;
    let kind = change.kind.as_str();
    tracing::info!(target: "selkar_backend::admin", admin = admin.0, account = id, kind, "account type set");
    Ok(Answer(account))
}
