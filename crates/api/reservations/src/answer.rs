/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:07.144969
+ Revised: 	2026/12/24 14:47:07.976245
*/

//! A sign-up in an answer, with its preorder or its buyer whole when they were asked for.

use std::collections::HashMap;

use selkar_backend_accounts::AccountId;
use selkar_backend_api_shared::{ApiError, AppState, Expand, PreorderShown, preorders_shown};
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

/// What a vendor is told about a buyer: not the email.
#[derive(Serialize)]
struct Buyer {
    id: AccountId,
    display_name: String,
}

#[derive(Serialize)]
pub(crate) struct Shown {
    id: i64,
    preorder: Link<PreorderShown>,
    buyer_account: Link<Buyer>,
    requested_quantity: i32,
    granted_quantity: Option<i32>,
    had_priority: bool,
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
            id: reservation.id,
            preorder: Link::Id(reservation.preorder),
            buyer_account: Link::Id(reservation.buyer.0),
            requested_quantity: reservation.requested,
            granted_quantity: reservation.granted,
            had_priority: reservation.had_priority,
            status: reservation.status,
            note: reservation.note,
            created_at: reservation.created_at,
            updated_at: reservation.updated_at,
        }
    }
}

/// The buyer's sign-ups, with their preorders as others see them.
pub(crate) async fn with_preorders(
    state: &AppState,
    reservations: Vec<Reservation>,
    expand: &Expand,
) -> Result<Vec<Shown>, ApiError> {
    let mut preorders: HashMap<i64, PreorderShown> = HashMap::new();
    if expand.wants("preorder") {
        let ids = reservations.iter().map(|each| each.preorder).collect();
        let found = state.preorders.preorders_numbered(ids, state.clock.now()).await?;
        let shown = preorders_shown(state, found, None, expand).await?;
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

/// The preorder's sign-ups, with their buyers' names.
pub(crate) async fn with_buyers(
    state: &AppState,
    reservations: Vec<Reservation>,
    expand: &Expand,
) -> Result<Vec<Shown>, ApiError> {
    let mut names = HashMap::new();
    if expand.wants("buyer_account") {
        let ids = reservations.iter().map(|each| each.buyer).collect();
        let found = state.accounts.accounts(ids).await?;
        names.extend(found.into_iter().map(|account| (account.id, account.display_name)));
    }
    let shown = reservations.into_iter().map(|each| {
        let id = each.buyer;
        let mut shown = Shown::from(each);
        if let Some(display_name) = names.get(&id).cloned() {
            shown.buyer_account = Link::Whole(Box::new(Buyer { id, display_name }));
        }
        shown
    });
    Ok(shown.collect())
}
