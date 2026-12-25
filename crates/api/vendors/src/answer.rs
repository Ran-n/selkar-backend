/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.884215
+ Revised: 	2026/12/25 17:55:32.336154
*/

//! A vendor as its owner and the admins see it.

use std::collections::HashMap;

use selkar_backend_accounts::{Account, AccountId};
use selkar_backend_api_shared::{ApiError, AppState, Expand, WholeAccount};
use selkar_backend_vendors::{Vendor, VendorStatus};
use serde::Serialize;
use time::OffsetDateTime;

/// The owner: a number, or the whole account when it was asked for.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Owner {
    Id(AccountId),
    ForAdmin(Box<WholeAccount>),
    ForItself(Box<Account>),
}

impl Owner {
    pub(crate) fn for_admin(account: Account) -> Self {
        Self::ForAdmin(Box::new(account.into()))
    }

    pub(crate) fn for_itself(account: Account) -> Self {
        Self::ForItself(Box::new(account))
    }
}

/// Everything, with where the application stands.
#[derive(Serialize)]
pub(crate) struct OwnVendor {
    id: i64,
    account: Owner,
    name: String,
    description: String,
    status: VendorStatus,
    status_note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

impl From<Vendor> for OwnVendor {
    fn from(vendor: Vendor) -> Self {
        Self {
            id: vendor.id,
            account: Owner::Id(vendor.account),
            name: vendor.name,
            description: vendor.description,
            status: vendor.status,
            status_note: vendor.status_note,
            created_at: vendor.created_at,
        }
    }
}

/// The vendors, with their accounts in one more query when they were asked for, told as `owner` does.
pub(crate) async fn shown(
    state: &AppState,
    (vendors, owner): (Vec<Vendor>, fn(Account) -> Owner),
    expand: &Expand,
) -> Result<Vec<OwnVendor>, ApiError> {
    let mut accounts = HashMap::new();
    if expand.wants("account") {
        let found = state
            .accounts
            .accounts(vendors.iter().map(|vendor| vendor.account).collect())
            .await?;
        accounts.extend(found.into_iter().map(|account| (account.id, account)));
    }
    let shown = vendors.into_iter().map(|vendor| {
        let whole = accounts.remove(&vendor.account);
        let shown = OwnVendor::from(vendor);
        match whole {
            Some(account) => OwnVendor {
                account: owner(account),
                ..shown
            },
            None => shown,
        }
    });
    Ok(shown.collect())
}
