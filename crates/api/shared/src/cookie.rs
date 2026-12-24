/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:03:07.315090
+ Revised: 	2026/12/24 14:03:07.315090
*/

//! The web's session cookie. Each answer to a request that brought one sends it again, so it ends 30 days after the last
//! use, as the session does, and not 30 days after signing in.

use axum::extract::Request;
use axum::http::header::{COOKIE as COOKIE_HEADER, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use selkar_backend_accounts::{SESSION_LIFETIME, Token};

/// `__Host-` makes the browser refuse it unless it is secure and this host's own.
const NAME: &str = "__Host-selkar";
const RULES: &str = "Path=/; HttpOnly; Secure; SameSite=Strict";

/// The cookie that keeps `token`.
#[must_use]
pub fn session_cookie(token: &Token) -> String {
    format!(
        "{NAME}={}; Max-Age={}; {RULES}",
        token.expose(),
        SESSION_LIFETIME.whole_seconds()
    )
}

/// The cookie that ends the session in the browser.
#[must_use]
pub fn ended_cookie() -> String {
    format!("{NAME}=; Max-Age=0; {RULES}")
}

/// The token in the request's cookie.
pub(crate) fn token(headers: &HeaderMap) -> Option<Token> {
    let lines = headers
        .get_all(COOKIE_HEADER)
        .iter()
        .filter_map(|value| value.to_str().ok());
    let mut pairs = lines
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='));
    let (_, value) = pairs.find(|(name, _)| *name == NAME)?;
    Token::parse(value).ok()
}

/// Sends the cookie again with every good answer that doesn't set one itself.
pub async fn renew_cookie(request: Request, next: Next) -> Response {
    let token = token(request.headers());
    let mut answer = next.run(request).await;
    let is_wanted = answer.status().is_success() && !answer.headers().contains_key(SET_COOKIE);
    if let Some(token) = token.filter(|_| is_wanted) {
        match HeaderValue::try_from(session_cookie(&token)) {
            Ok(cookie) => _ = answer.headers_mut().insert(SET_COOKIE, cookie),
            Err(error) => tracing::error!(target: "selkar_backend", %error, "the cookie wasn't renewed"),
        }
    }
    answer
}
