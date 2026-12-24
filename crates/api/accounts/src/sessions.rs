/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:51.803805
+ Revised: 	2026/12/24 13:02:58.599986
*/

//! Signing in and out. An app gets the token to keep; a web page asks for a cookie instead, which its
//! scripts can't read.

use axum::Json as Answer;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::{IntoResponse, Response};
use selkar_backend_accounts::{AccountId, Email, Password, SESSION_LIFETIME, Token};
use selkar_backend_api_shared::{ApiError, AppState, COOKIE, CurrentAccount, Json};
use serde::Deserialize;
use serde_json::json;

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

pub(crate) async fn sign_in(State(state): State<AppState>, Json(body): Json<SignIn>) -> Result<Response, ApiError> {
    let email = Email::parse(&body.email).map_err(|_| wrong())?;
    let account = check_password(&state, email, body.password).await?;
    let token = state.crypto.new_token()?;
    state
        .accounts
        .add_session(account, token.hash(), state.clock.now())
        .await?;
    tracing::info!(target: LOG, account = account.0, "signed in");
    Ok(match body.keep {
        Keep::Token => (StatusCode::CREATED, Answer(json!({ "token": token.expose() }))).into_response(),
        Keep::Cookie => (StatusCode::NO_CONTENT, [(SET_COOKIE, cookie(&token))]).into_response(),
    })
}

/// The account with that email and password. The answer and its time are the same for a wrong password
/// and an unknown email.
async fn check_password(state: &AppState, email: Email, password: String) -> Result<AccountId, ApiError> {
    let now = state.clock.now();
    if state.attempts.blocked(&email, now) {
        let message = "Too many wrong passwords. Try again in 15 minutes.";
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            message,
        ));
    }
    let known = state.accounts.password_hash(email.clone()).await?;
    let hash = known.as_ref().map(|(_, hash)| hash.clone());
    let right = state.crypto.verify_password(password.clone(), hash).await?;
    let Some((account, hash)) = known.filter(|_| right) else {
        state.attempts.failed(email, now);
        tracing::warn!(target: LOG, "a sign-in was refused");
        return Err(wrong());
    };
    state.attempts.succeeded(&email);
    if state.crypto.is_outdated(&hash) {
        let stronger = state.crypto.hash_password(Password::new(password)?).await?;
        state.accounts.set_password_hash(account, stronger).await?;
    }
    Ok(account)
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

fn cookie(token: &Token) -> String {
    let seconds = SESSION_LIFETIME.whole_seconds();
    format!(
        "{COOKIE}={}; Path=/; Max-Age={seconds}; HttpOnly; Secure; SameSite=Strict",
        token.expose()
    )
}

fn signed_out() -> Response {
    let gone = format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Strict");
    (StatusCode::NO_CONTENT, [(SET_COOKIE, gone)]).into_response()
}
