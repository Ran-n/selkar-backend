/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.332890
+ Revised: 	2026/12/25 17:55:32.221975
*/

//! A preorder as its vendor sees it, and as others do.

use std::collections::HashMap;

use selkar_backend_accounts::{AccountId, AccountKind};
use selkar_backend_preorders::{Preorder, PreorderStatus, Sharing, Terms};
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
    /// How the units are shared out, once they are.
    sharing: Option<Sharing>,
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
    /// Whether whoever asks could sign up now.
    can_sign_up: bool,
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

/// Whoever asks about preorders.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asker {
    /// The number of their shop.
    shop: Option<i64>,
    has_priority: bool,
}

impl Asker {
    /// What there is to know about `viewer`.
    pub async fn of(state: &AppState, viewer: Option<AccountId>) -> Result<Self, ApiError> {
        let Some(account) = viewer else {
            return Ok(Self::default());
        };
        let shop = state.vendors.vendor_of(account).await?;
        let found = state.accounts.accounts(vec![account]).await?;
        Ok(Self {
            shop: shop.map(|shop| shop.id),
            has_priority: found.iter().any(|found| found.kind == AccountKind::Priority),
        })
    }

    /// Whether they could sign up for `preorder` now. Nobody is told why.
    fn can_sign_up(self, preorder: &Preorder) -> bool {
        let is_late = self.has_priority && preorder.status == PreorderStatus::Closed && preorder.sharing.is_none();
        self.shop != Some(preorder.vendor) && (preorder.status == PreorderStatus::Open || is_late)
    }
}

/// `preorder` as `asker` sees it.
fn one(preorder: Preorder, asker: Asker, tally: Tally) -> PreorderShown {
    let can_sign_up = asker.can_sign_up(&preorder);
    let for_owner = (asker.shop == Some(preorder.vendor)).then(|| ForOwner {
        sharing: preorder.sharing,
        next_statuses: preorder.status.next(),
    });
    PreorderShown {
        id: preorder.id,
        vendor: Seller::Id(preorder.vendor),
        terms: preorder.terms,
        status: preorder.status,
        requested_quantity: tally.requested,
        granted_quantity: tally.granted,
        can_sign_up,
        for_owner,
        created_at: preorder.created_at,
        updated_at: preorder.updated_at,
    }
}

/// The preorders, with their vendors in one more query when they were asked for.
pub async fn preorders_shown(
    state: &AppState,
    preorders: Vec<Preorder>,
    asker: Asker,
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
        let shown = one(preorder, asker, tally);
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
    let asker = Asker {
        shop: Some(preorder.vendor),
        ..Asker::default()
    };
    Ok(one(preorder, asker, tally))
}
