/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.257247
+ Revised: 	2026/12/24 15:30:01.969837
*/

//! Who may see and change a preorder.

use selkar_backend_accounts::AccountId;
use selkar_backend_preorders::{Preorder, PreorderStatus};
use selkar_backend_vendors::{Vendor, VendorStatus};

use crate::{ApiError, AppState};

/// The preorder if `viewer` may see it, and whether it is theirs; else 404.
pub async fn visible(
    state: &AppState,
    id: i64,
    viewer: Option<AccountId>,
) -> Result<(Preorder, Vendor, bool), ApiError> {
    let found = state.preorders.preorder(id, state.clock.now()).await?;
    let preorder = found.ok_or_else(ApiError::not_found)?;
    let vendor = state.vendors.vendor(preorder.vendor).await?;
    let vendor = vendor.ok_or_else(ApiError::not_found)?;
    let is_own = viewer == Some(vendor.account);
    let is_public = vendor.status == VendorStatus::Approved && was_opened(state, &preorder).await?;
    if is_own || is_public || has_signed_up(state, id, viewer).await? {
        Ok((preorder, vendor, is_own))
    } else {
        Err(ApiError::not_found())
    }
}

/// Whoever signed up keeps seeing it when the shop is suspended, or they couldn't leave.
async fn has_signed_up(state: &AppState, id: i64, viewer: Option<AccountId>) -> Result<bool, ApiError> {
    let Some(buyer) = viewer else { return Ok(false) };
    Ok(state.reservations.reservation_of(id, buyer).await?.is_some())
}

/// Whether buyers have ever seen it. A draft that was cancelled is still nobody else's business.
async fn was_opened(state: &AppState, preorder: &Preorder) -> Result<bool, ApiError> {
    match preorder.status {
        PreorderStatus::Draft => Ok(false),
        PreorderStatus::Cancelled => {
            let history = state.preorders.preorder_history(preorder.id, state.clock.now()).await?;
            Ok(history.iter().any(|change| change.status == PreorderStatus::Open))
        }
        _ => Ok(true),
    }
}

/// Lets only its vendor go on, and only while approved.
pub async fn changeable(state: &AppState, id: i64, account: AccountId) -> Result<(), ApiError> {
    let (_, vendor, is_own) = visible(state, id, Some(account)).await?;
    if is_own {
        approved(&vendor)
    } else {
        Err(ApiError::forbidden())
    }
}

/// The account's shop, if it may publish.
pub async fn publisher(state: &AppState, account: AccountId) -> Result<Vendor, ApiError> {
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
