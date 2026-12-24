/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.332890
+ Revised: 	2026/12/24 14:17:59.332890
*/

//! A preorder as its vendor sees it, and as others do.

use std::collections::HashMap;

use selkar_backend_api_shared::{ApiError, AppState, Expand, PublicVendor};
use selkar_backend_preorders::{Preorder, PreorderStatus, Terms};
use serde::Serialize;
use time::OffsetDateTime;

/// The vendor: a number, or the whole one when it was asked for.
#[derive(Serialize)]
#[serde(untagged)]
enum Seller {
    Id(i64),
    Whole(PublicVendor),
}

/// What only the vendor is told.
#[derive(Serialize)]
struct ForOwner {
    /// Units to get beyond the total, because priority accounts always get theirs.
    over_stock_quantity: i64,
    /// Where it can go from here.
    next_statuses: &'static [PreorderStatus],
}

#[derive(Serialize)]
pub(crate) struct Shown {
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

/// `preorder` as the vendor numbered `own` sees it, or as others do.
fn one(preorder: Preorder, own: Option<i64>) -> Shown {
    let for_owner = (own == Some(preorder.vendor)).then(|| ForOwner {
        over_stock_quantity: 0,
        next_statuses: preorder.status.next(),
    });
    Shown {
        id: preorder.id,
        vendor: Seller::Id(preorder.vendor),
        terms: preorder.terms,
        status: preorder.status,
        requested_quantity: 0,
        granted_quantity: 0,
        for_owner,
        created_at: preorder.created_at,
        updated_at: preorder.updated_at,
    }
}

/// The preorders, with their vendors in one more query when they were asked for.
pub(crate) async fn shown(
    state: &AppState,
    preorders: Vec<Preorder>,
    own: Option<i64>,
    expand: &Expand,
) -> Result<Vec<Shown>, ApiError> {
    let mut vendors = HashMap::new();
    if expand.wants("vendor") {
        let ids = preorders.iter().map(|preorder| preorder.vendor).collect();
        let found = state.vendors.vendors_numbered(ids).await?;
        vendors.extend(found.into_iter().map(|vendor| (vendor.id, vendor)));
    }
    let shown = preorders.into_iter().map(|preorder| {
        let whole = vendors.get(&preorder.vendor).cloned();
        let shown = one(preorder, own);
        match whole {
            Some(vendor) => Shown {
                vendor: Seller::Whole(vendor.into()),
                ..shown
            },
            None => shown,
        }
    });
    Ok(shown.collect())
}

/// One preorder for its vendor, right after a change.
pub(crate) fn for_owner(preorder: Preorder) -> Shown {
    let own = Some(preorder.vendor);
    one(preorder, own)
}
