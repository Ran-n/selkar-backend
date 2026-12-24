/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:51.733514
+ Revised: 	2026/12/24 14:03:05.679797
*/

//! Accounts and sessions: signing up, in and out, who is signed in, and the admins' account search.

mod admin;
mod sessions;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{delete, get, patch, post};
use axum::{Json as Answer, Router};
use selkar_backend_accounts::{Account, DisplayName, Email, NewAccount, Password, StoreError};
use selkar_backend_api_shared::{ApiError, AppState, CurrentAccount, From, Json};
use serde::Deserialize;

/// The routes of this crate.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/accounts", post(sign_up))
        .route(
            "/api/v1/sessions",
            post(sessions::sign_in).delete(sessions::sign_out_everywhere),
        )
        .route("/api/v1/sessions/current", delete(sessions::sign_out))
        .route("/api/v1/me", get(me))
        .route("/api/v1/admin/accounts", get(admin::find))
        .route("/api/v1/admin/accounts/{id}", patch(admin::set_kind))
}

#[derive(Deserialize)]
struct SignUp {
    email: String,
    display_name: String,
    password: String,
}

async fn sign_up(
    State(state): State<AppState>,
    From(place): From,
    Json(body): Json<SignUp>,
) -> Result<(StatusCode, Answer<Account>), ApiError> {
    let email = Email::parse(&body.email)?;
    let display_name = DisplayName::parse(&body.display_name)?;
    let password = Password::new(body.password)?;
    if !state.attempts.try_sign_up(place, state.clock.now()) {
        return Err(ApiError::too_many_attempts());
    }
    let password_hash = state.crypto.hash_password(password).await?;
    let new = NewAccount {
        email,
        display_name,
        password_hash,
    };
    let account = match state.accounts.add_account(new, state.clock.now()).await {
        Err(StoreError::Taken) => {
            return Err(ApiError::conflict(
                "email_taken",
                "An account with this email already exists.",
            ));
        }
        added => added?,
    };
    tracing::info!(target: "selkar_backend::accounts", account = account.id.0, "account made");
    Ok((StatusCode::CREATED, Answer(account)))
}

async fn me(CurrentAccount(session): CurrentAccount) -> Answer<Account> {
    Answer(session.account)
}
