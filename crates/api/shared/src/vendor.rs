/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.545914
+ Revised: 	2026/12/24 14:47:08.711064
*/

//! A vendor as everybody may see it.

use selkar_backend_vendors::Vendor;
use serde::Serialize;

/// What everybody may know.
#[derive(Clone, Serialize)]
pub struct PublicVendor {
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
