/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.506743
+ Revised: 	2026/12/24 13:02:59.757471
*/

//! JSON bodies whose mistakes are answered like every other error.

use axum::extract::{FromRequest, Request};
use axum::http::StatusCode;
use serde::de::DeserializeOwned;

use crate::ApiError;

/// A JSON body of `T`: 413 `too_large`, 415 `not_json`, or 400 `bad_request` for any other mismatch.
/// Asking for `application/json` also keeps other sites' forms from using the sign-in cookie.
pub struct Json<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Json<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let rejection = match axum::Json::<T>::from_request(request, state).await {
            Ok(axum::Json(value)) => return Ok(Self(value)),
            Err(rejection) => rejection,
        };
        Err(match rejection.status() {
            status @ StatusCode::PAYLOAD_TOO_LARGE => ApiError::new(status, "too_large", "The body is too large."),
            status @ StatusCode::UNSUPPORTED_MEDIA_TYPE => {
                ApiError::new(status, "not_json", "Send the body as application/json.")
            }
            _ => ApiError::new(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "The body isn't what this route expects.",
            ),
        })
    }
}
