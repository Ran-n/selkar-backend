/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:51.803805
+ Revised: 	2026/12/24 14:03:05.746755
*/

//! Signing in and out. An app gets the token to keep; a web page asks for a cookie instead, which its
//! scripts can't read.

use axum::Json as Answer;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use selkar_backend_accounts::{Account, AccountId, Email, Password};
use selkar_backend_api_shared::{ApiError, AppState, CurrentAccount, From, Json, ended_cookie, session_cookie};
use serde::{Deserialize, Serialize};

const LOG: &str = "selkar_backend::accounts";

/// Where the token goes.
#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Keep {
    /// In the answer, for the app to store.
    #[default]
    Token,
    /// In a cookie.
    Cookie,
}

#[derive(Deserialize)]
pub(crate) struct SignIn {
    email: String,
    password: String,
    #[serde(default)]
    keep: Keep,
}

/// Who signed in, and the token unless it went into a cookie.
#[derive(Serialize)]
struct SignedIn {
    account: Account,
    #[serde(skip_serializing_if = "Option::is_none")]
    token: Option<String>,
}

pub(crate) async fn sign_in(
    State(state): State<AppState>,
    From(place): From,
    Json(body): Json<SignIn>,
) -> Result<Response, ApiError> {
    let email = Email::parse(&body.email).map_err(|_| wrong())?;
    if !state.attempts.try_sign_in(&email, place, state.clock.now()) {
        return Err(ApiError::too_many_attempts());
    }
    let checked = check_password(&state, &email, body.password).await;
    // only a wrong password counts against the person
    if !matches!(checked, Ok(None)) {
        state.attempts.take_back(&email, place);
    }
    let account = checked?.ok_or_else(wrong)?;
    let token = state.crypto.new_token()?;
    state
        .accounts
        .add_session(account.id, token.hash(), state.clock.now())
        .await?;
    tracing::info!(target: LOG, account = account.id.0, "signed in");
    let (kept, cookie) = match body.keep {
        Keep::Token => (Some(token.expose()), None),
        Keep::Cookie => (None, Some([(SET_COOKIE, session_cookie(&token))])),
    };
    Ok((StatusCode::CREATED, cookie, Answer(SignedIn { account, token: kept })).into_response())
}

/// The account with that email and password. A wrong password and an unknown email take as long and answer the same.
async fn check_password(state: &AppState, email: &Email, password: String) -> Result<Option<Account>, ApiError> {
    let known = state.accounts.password_hash(email.clone()).await?;
    let hash = known.as_ref().map(|(_, hash)| hash.clone());
    if !state.crypto.verify_password(password.clone(), hash).await? {
        let account = known.map(|(id, _)| id.0);
        tracing::warn!(target: LOG, account, "a sign-in was refused");
        return Ok(None);
    }
    if let Some((id, _)) = known.filter(|(_, hash)| state.crypto.is_outdated(hash)) {
        strengthen(state, id, password).await;
    }
    Ok(state.accounts.account_by_email(email.clone()).await?)
}

/// Hashes the password with today's settings. When that fails the old hash still works, so the person gets in and the
/// next sign-in tries again.
async fn strengthen(state: &AppState, account: AccountId, password: String) {
    let Ok(password) = Password::new(password) else { return };
    let done = match state.crypto.hash_password(password).await {
        Ok(hash) => state
            .accounts
            .set_password_hash(account, hash)
            .await
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = done {
        tracing::error!(target: LOG, account = account.0, error, "the password hash wasn't made stronger");
    }
}

fn wrong() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "wrong_credentials",
        "Email or password is wrong.",
    )
}

pub(crate) async fn sign_out(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
) -> Result<Response, ApiError> {
    state.accounts.end_session(session.id).await?;
    tracing::info!(target: LOG, account = session.account.id.0, "signed out");
    Ok(signed_out())
}

pub(crate) async fn sign_out_everywhere(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
) -> Result<Response, ApiError> {
    state.accounts.end_sessions(session.account.id).await?;
    tracing::info!(target: LOG, account = session.account.id.0, "signed out everywhere");
    Ok(signed_out())
}

fn signed_out() -> Response {
    (StatusCode::NO_CONTENT, [(SET_COOKIE, ended_cookie())]).into_response()
}
