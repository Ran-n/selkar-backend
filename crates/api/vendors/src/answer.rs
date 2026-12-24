/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.884215
+ Revised: 	2026/12/24 14:03:06.185277
*/

//! A vendor as others see it, and as its owner and the admins do.

use std::collections::HashMap;

use selkar_backend_accounts::{Account, AccountId};
use selkar_backend_api_shared::{ApiError, AppState};
use selkar_backend_vendors::{Vendor, VendorStatus};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// What everybody may know.
#[derive(Serialize)]
pub(crate) struct PublicVendor {
    id: i64,
    name: String,
    description: String,
}

impl From<Vendor> for PublicVendor {
    fn from(vendor: Vendor) -> Self {
        Self {
            id: vendor.id,
            name: vendor.name,
            description: vendor.description,
        }
    }
}

/// `?expand=account` in the address.
#[derive(Deserialize)]
pub(crate) struct Expand {
    #[serde(default)]
    expand: String,
}

impl Expand {
    fn wants_account(&self) -> bool {
        self.expand.split(',').any(|field| field == "account")
    }
}

/// The owner: a number, or the whole account when it was asked for.
#[derive(Serialize)]
#[serde(untagged)]
enum Owner {
    Id(AccountId),
    Whole(Box<Account>),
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

/// The vendors, with their accounts in one more query when they were asked for.
pub(crate) async fn shown(state: &AppState, vendors: Vec<Vendor>, expand: &Expand) -> Result<Vec<OwnVendor>, ApiError> {
    let mut accounts = HashMap::new();
    if expand.wants_account() {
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
                account: Owner::Whole(Box::new(account)),
                ..shown
            },
            None => shown,
        }
    });
    Ok(shown.collect())
}
