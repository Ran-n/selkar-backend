/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.257247
+ Revised: 	2026/12/24 14:17:59.257247
*/

//! Who may see and change a preorder.

use selkar_backend_accounts::AccountId;
use selkar_backend_api_shared::{ApiError, AppState};
use selkar_backend_preorders::{Preorder, PreorderStatus};
use selkar_backend_vendors::{Vendor, VendorStatus};

/// The preorder if `viewer` may see it, and whether it is theirs; else 404.
pub(crate) async fn visible(
    state: &AppState,
    id: i64,
    viewer: Option<AccountId>,
) -> Result<(Preorder, Vendor, bool), ApiError> {
    let found = state.preorders.preorder(id, state.clock.now()).await?;
    let preorder = found.ok_or_else(ApiError::not_found)?;
    let vendor = state.vendors.vendor(preorder.vendor).await?;
    let vendor = vendor.ok_or_else(ApiError::not_found)?;
    let is_own = viewer == Some(vendor.account);
    let is_public = vendor.status == VendorStatus::Approved && preorder.status != PreorderStatus::Draft;
    if is_own || is_public {
        Ok((preorder, vendor, is_own))
    } else {
        Err(ApiError::not_found())
    }
}

/// Lets only its vendor go on, and only while approved.
pub(crate) async fn changeable(state: &AppState, id: i64, account: AccountId) -> Result<(), ApiError> {
    let (_, vendor, is_own) = visible(state, id, Some(account)).await?;
    if is_own {
        approved(&vendor)
    } else {
        Err(ApiError::forbidden())
    }
}

/// The account's shop, if it may publish.
pub(crate) async fn publisher(state: &AppState, account: AccountId) -> Result<Vendor, ApiError> {
    let vendor = state.vendors.vendor_of(account).await?.ok_or_else(not_approved)?;
    approved(&vendor).map(|()| vendor)
}

fn approved(vendor: &Vendor) -> Result<(), ApiError> {
    if vendor.status == VendorStatus::Approved {
        Ok(())
    } else {
        Err(not_approved())
    }
}

fn not_approved() -> ApiError {
    let message = "Only an approved shop can publish preorders.";
    ApiError::new(axum::http::StatusCode::FORBIDDEN, "vendor_not_approved", message)
}
