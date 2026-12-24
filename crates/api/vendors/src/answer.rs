/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.884215
+ Revised: 	2026/12/24 13:03:00.515535
*/

//! A vendor as others see it, and as its owner and the admins do.

use selkar_backend_accounts::AccountId;
use selkar_backend_vendors::{Vendor, VendorStatus};
use serde::Serialize;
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

/// Everything, with where the application stands.
#[derive(Serialize)]
pub(crate) struct OwnVendor {
    id: i64,
    account: AccountId,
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
            account: vendor.account,
            name: vendor.name,
            description: vendor.description,
            status: vendor.status,
            status_note: vendor.status_note,
            created_at: vendor.created_at,
        }
    }
}
