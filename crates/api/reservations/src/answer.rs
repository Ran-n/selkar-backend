/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:07.144969
+ Revised: 	2026/12/25 17:55:31.284657
*/

//! A sign-up in an answer: whole for its buyer, and for its vendor without anything that tells when it was made.

use std::collections::HashMap;

use selkar_backend_accounts::AccountId;
use selkar_backend_api_shared::{ApiError, AppState, Asker, Expand, PreorderShown, preorders_shown};
use selkar_backend_reservations::{Reservation, ReservationStatus};
use serde::Serialize;
use time::OffsetDateTime;

/// A number, or the whole thing.
#[derive(Serialize)]
#[serde(untagged)]
enum Link<T> {
    Id(i64),
    Whole(Box<T>),
}

/// What its buyer is told.
#[derive(Serialize)]
pub(crate) struct Shown {
    id: i64,
    preorder: Link<PreorderShown>,
    requested_quantity: i32,
    granted_quantity: Option<i32>,
    status: ReservationStatus,
    note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl From<Reservation> for Shown {
    fn from(reservation: Reservation) -> Self {
        Self {
            id: reservation.number,
            preorder: Link::Id(reservation.preorder),
            requested_quantity: reservation.requested,
            granted_quantity: reservation.granted,
            status: reservation.status,
            note: reservation.note,
            created_at: reservation.created_at,
            updated_at: reservation.updated_at,
        }
    }
}

/// What a vendor is told: who, and how many. No time, no account number and no email.
#[derive(Serialize)]
pub(crate) struct ForVendor {
    id: i64,
    preorder: i64,
    buyer_name: String,
    requested_quantity: i32,
    granted_quantity: Option<i32>,
    status: ReservationStatus,
    note: Option<String>,
}

impl From<(Reservation, String)> for ForVendor {
    fn from((reservation, buyer_name): (Reservation, String)) -> Self {
        Self {
            id: reservation.number,
            preorder: reservation.preorder,
            buyer_name,
            requested_quantity: reservation.requested,
            granted_quantity: reservation.granted,
            status: reservation.status,
            note: reservation.note,
        }
    }
}

/// The buyer's sign-ups, with their preorders as others see them.
pub(crate) async fn with_preorders(
    state: &AppState,
    (buyer, reservations): (AccountId, Vec<Reservation>),
    expand: &Expand,
) -> Result<Vec<Shown>, ApiError> {
    let mut preorders: HashMap<i64, PreorderShown> = HashMap::new();
    if expand.wants("preorder") {
        let ids = reservations.iter().map(|each| each.preorder).collect();
        let found = state.preorders.preorders_numbered(ids, state.clock.now()).await?;
        let shown = preorders_shown(state, found, Asker::of(state, Some(buyer)).await?, expand).await?;
        preorders.extend(shown.into_iter().map(|preorder| (preorder.id(), preorder)));
    }
    let shown = reservations.into_iter().map(|each| {
        let whole = preorders.get(&each.preorder).cloned();
        let mut shown = Shown::from(each);
        if let Some(preorder) = whole {
            shown.preorder = Link::Whole(Box::new(preorder));
        }
        shown
    });
    Ok(shown.collect())
}
