/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.335211
+ Revised: 	2026/12/24 13:02:59.556251
*/

//! Who is asking: the session token from the `Authorization` header or, on the web, the cookie.

use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, COOKIE as COOKIE_HEADER};
use axum::http::request::Parts;
use selkar_backend_accounts::{Session, Token, is_expired, needs_touch};

use crate::{ApiError, AppState};

/// The web's session cookie. `__Host-` makes the browser refuse it unless it is secure and this host's own.
pub const COOKIE: &str = "__Host-selkar";

/// Whoever is signed in; without a live session the answer is 401.
pub struct CurrentAccount(pub Session);

/// An admin who is signed in; anyone else gets 403.
pub struct Admin(pub Session);

impl FromRequestParts<AppState> for CurrentAccount {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = token(parts).ok_or_else(ApiError::signed_out)?;
        let session = state
            .accounts
            .session(token.hash())
            .await?
            .ok_or_else(ApiError::signed_out)?;
        let now = state.clock.now();
        if is_expired(session.last_used_at, now) {
            state.accounts.end_session(session.id).await?;
            return Err(ApiError::signed_out());
        }
        if needs_touch(session.last_used_at, now) {
            state.accounts.touch_session(session.id, now).await?;
        }
        Ok(Self(session))
    }
}

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let CurrentAccount(session) = CurrentAccount::from_request_parts(parts, state).await?;
        if session.account.is_admin {
            Ok(Self(session))
        } else {
            Err(ApiError::forbidden())
        }
    }
}

fn token(parts: &Parts) -> Option<Token> {
    let text = |value: &axum::http::HeaderValue| value.to_str().ok().map(ToOwned::to_owned);
    if let Some(header) = parts.headers.get(AUTHORIZATION).and_then(text) {
        return Token::parse(header.strip_prefix("Bearer ")?.trim()).ok();
    }
    let cookies: Vec<String> = parts.headers.get_all(COOKIE_HEADER).iter().filter_map(text).collect();
    let mut pairs = cookies
        .iter()
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='));
    let (_, value) = pairs.find(|(name, _)| *name == COOKIE)?;
    Token::parse(value).ok()
}
