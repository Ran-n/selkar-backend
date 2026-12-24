/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.426362
+ Revised: 	2026/12/24 14:47:08.339349
*/

//! An error answer: a status, a stable code for programs and a sentence for people.

use std::borrow::Cow;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use selkar_backend_accounts::{CryptoError, InvalidIdentity, InvalidPassword, StoreError};
use selkar_backend_preorders::InvalidTerms;
use selkar_backend_reservations::ReservationError;
use selkar_backend_vendors::InvalidProfile;
use serde_json::json;

/// An error answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: Cow<'static, str>,
}

impl ApiError {
    /// An error with its own code and message.
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    /// 401 without a valid sign-in.
    pub fn signed_out() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "signed_out", "Sign in first.")
    }

    /// 403 for something that is someone else's.
    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden", "You can't do that.")
    }

    /// 404 for an unknown path or thing.
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "There is nothing here.")
    }

    /// 405 for a known path asked with the wrong method.
    pub fn method_not_allowed() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "That method isn't allowed here.",
        )
    }

    /// 409 for something that can't happen as things are now.
    pub fn conflict(code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    /// 409 for a status that can't follow the present one; the message names those that can.
    pub fn not_allowed(what: &str, now: &str, next: impl Iterator<Item = &'static str>) -> Self {
        let next = next.collect::<Vec<_>>().join(", ");
        let next = if next.is_empty() {
            "nothing else".to_owned()
        } else {
            next
        };
        Self::conflict(
            "status_not_allowed",
            format!("This {what} is {now}; it can become: {next}."),
        )
    }

    /// 422 for a value that can't be kept.
    pub fn invalid(code: &'static str, message: impl Into<Cow<'static, str>>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, message)
    }

    /// 429 after too many tries.
    pub fn too_many_attempts() -> Self {
        let message = "Too many tries. Try again in 15 minutes.";
        Self::new(StatusCode::TOO_MANY_REQUESTS, "too_many_attempts", message)
    }

    /// 503 while something the service needs doesn't answer.
    pub fn unavailable() -> Self {
        let message = "Selkar can't answer right now. Try again in a moment.";
        Self::new(StatusCode::SERVICE_UNAVAILABLE, "unavailable", message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = json!({ "error": { "code": self.code, "message": self.message } });
        (self.status, Json(body)).into_response()
    }
}

/// A route that can hit [`StoreError::Taken`] handles it first; here it is as unexpected as a failure.
impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        tracing::error!(target: "selkar_backend::store", %error, "the store failed");
        Self::unavailable()
    }
}

impl From<CryptoError> for ApiError {
    fn from(error: CryptoError) -> Self {
        tracing::error!(target: "selkar_backend::passwords", %error, "a password or token wasn't made");
        Self::unavailable()
    }
}

impl From<InvalidIdentity> for ApiError {
    fn from(error: InvalidIdentity) -> Self {
        let code = match error {
            InvalidIdentity::Email => "invalid_email",
            InvalidIdentity::DisplayName => "invalid_display_name",
        };
        Self::invalid(code, error.to_string())
    }
}

impl From<InvalidPassword> for ApiError {
    fn from(error: InvalidPassword) -> Self {
        Self::invalid("invalid_password", error.to_string())
    }
}

impl From<InvalidProfile> for ApiError {
    fn from(error: InvalidProfile) -> Self {
        let code = match error {
            InvalidProfile::Name => "invalid_name",
            InvalidProfile::Description => "invalid_description",
            InvalidProfile::Note => "invalid_note",
        };
        Self::invalid(code, error.to_string())
    }
}

impl From<InvalidTerms> for ApiError {
    fn from(error: InvalidTerms) -> Self {
        let code = match error {
            InvalidTerms::Title => "invalid_title",
            InvalidTerms::Description => "invalid_description",
            InvalidTerms::Price => "invalid_price",
            InvalidTerms::Quantity => "invalid_quantity",
            InvalidTerms::Date => "invalid_date",
        };
        Self::invalid(code, error.to_string())
    }
}

impl From<ReservationError> for ApiError {
    fn from(error: ReservationError) -> Self {
        let code = match error {
            ReservationError::Missing => return Self::not_found(),
            ReservationError::Quantity { .. } => return Self::invalid("invalid_quantity", error.to_string()),
            ReservationError::SignUpsClosed => "sign_ups_closed",
            ReservationError::OnlyWhile(_) | ReservationError::Over => "wrong_preorder_status",
            ReservationError::Settled(_) => "reservation_settled",
            ReservationError::PriorityInFull => "priority_in_full",
            ReservationError::OverStock(_) => "over_stock",
        };
        Self::conflict(code, error.to_string())
    }
}
