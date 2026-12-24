/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.332890
+ Revised: 	2026/12/24 14:47:08.477747
*/

//! A preorder as its vendor sees it, and as others do.

use std::collections::HashMap;

use selkar_backend_preorders::{Preorder, PreorderStatus, Terms};
use selkar_backend_reservations::Tally;
use serde::Serialize;
use time::OffsetDateTime;

use crate::{ApiError, AppState, Expand, PublicVendor};

/// The vendor: a number, or the whole one when it was asked for.
#[derive(Clone, Serialize)]
#[serde(untagged)]
enum Seller {
    Id(i64),
    Whole(PublicVendor),
}

/// What only the vendor is told.
#[derive(Clone, Serialize)]
struct ForOwner {
    /// Units to get beyond the total, because priority accounts always get theirs.
    over_stock_quantity: i64,
    /// Where it can go from here.
    next_statuses: &'static [PreorderStatus],
}

/// A preorder in an answer.
#[derive(Clone, Serialize)]
pub struct PreorderShown {
    id: i64,
    vendor: Seller,
    #[serde(flatten)]
    terms: Terms,
    status: PreorderStatus,
    requested_quantity: i64,
    granted_quantity: i64,
    #[serde(flatten)]
    for_owner: Option<ForOwner>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

impl PreorderShown {
    /// Its number.
    #[must_use]
    pub fn id(&self) -> i64 {
        self.id
    }
}

/// `preorder` as the vendor numbered `own` sees it, or as others do.
fn one(preorder: Preorder, own: Option<i64>, tally: Tally) -> PreorderShown {
    let for_owner = (own == Some(preorder.vendor)).then(|| ForOwner {
        over_stock_quantity: tally.over(preorder.terms.total_quantity),
        next_statuses: preorder.status.next(),
    });
    PreorderShown {
        id: preorder.id,
        vendor: Seller::Id(preorder.vendor),
        terms: preorder.terms,
        status: preorder.status,
        requested_quantity: tally.requested,
        granted_quantity: tally.granted,
        for_owner,
        created_at: preorder.created_at,
        updated_at: preorder.updated_at,
    }
}

/// The preorders, with their vendors in one more query when they were asked for.
pub async fn preorders_shown(
    state: &AppState,
    preorders: Vec<Preorder>,
    own: Option<i64>,
    expand: &Expand,
) -> Result<Vec<PreorderShown>, ApiError> {
    let mut vendors = HashMap::new();
    if expand.wants("vendor") {
        let ids = preorders.iter().map(|preorder| preorder.vendor).collect();
        let found = state.vendors.vendors_numbered(ids).await?;
        vendors.extend(found.into_iter().map(|vendor| (vendor.id, vendor)));
    }
    let tallies = state
        .reservations
        .tallies(preorders.iter().map(|preorder| preorder.id).collect())
        .await?;
    let shown = preorders.into_iter().map(|preorder| {
        let tally = tallies.get(&preorder.id).copied().unwrap_or_default();
        let whole = vendors.get(&preorder.vendor).cloned();
        let shown = one(preorder, own, tally);
        match whole {
            Some(vendor) => PreorderShown {
                vendor: Seller::Whole(vendor.into()),
                ..shown
            },
            None => shown,
        }
    });
    Ok(shown.collect())
}

/// One preorder for its vendor, right after a change.
pub async fn own_preorder(state: &AppState, preorder: Preorder) -> Result<PreorderShown, ApiError> {
    let tallies = state.reservations.tallies(vec![preorder.id]).await?;
    let tally = tallies.get(&preorder.id).copied().unwrap_or_default();
    let own = Some(preorder.vendor);
    Ok(one(preorder, own, tally))
}
