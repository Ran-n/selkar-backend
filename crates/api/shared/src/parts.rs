/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.669520
+ Revised: 	2026/12/24 14:17:56.907276
*/

//! Values in the address, whose mistakes are answered like every other error.

use axum::extract::FromRequestParts;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::http::StatusCode;

use selkar_backend_vendors::Page;
use serde::Deserialize;

use crate::ApiError;

const LIMIT_MAX: i64 = 100;

/// What follows the `?`.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(ApiError))]
pub struct Query<T>(pub T);

/// The variable parts of the path. One that isn't a number names nothing: 404.
#[derive(FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(ApiError))]
pub struct Path<T>(pub T);

impl From<QueryRejection> for ApiError {
    fn from(_: QueryRejection) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "The address isn't what this route expects.",
        )
    }
}

impl From<PathRejection> for ApiError {
    fn from(_: PathRejection) -> Self {
        Self::not_found()
    }
}

/// `?after=` and `?limit=`: which part of a list.
#[derive(Deserialize)]
pub struct Paging {
    #[serde(default)]
    after: i64,
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    20
}

impl Paging {
    /// The page, or 422 when it is too big or empty.
    pub fn page(&self) -> Result<Page, ApiError> {
        if !(1..=LIMIT_MAX).contains(&self.limit) {
            return Err(ApiError::invalid("invalid_limit", "A page has 1 to 100 entries."));
        }
        Ok(Page {
            after: self.after,
            limit: self.limit,
        })
    }
}

/// `?expand=a,b`: what to answer whole instead of as a number.
#[derive(Deserialize)]
pub struct Expand {
    #[serde(default)]
    expand: String,
}

impl Expand {
    /// Whether that field was asked for.
    #[must_use]
    pub fn wants(&self, field: &str) -> bool {
        self.expand.split(',').any(|wanted| wanted == field)
    }
}
