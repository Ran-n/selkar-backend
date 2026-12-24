/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.835710
+ Revised: 	2026/12/24 15:30:02.679425
*/

//! Vendor profiles: what is valid, and who may move one between which statuses.

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

const NAME_MAX: usize = 80;
const DESCRIPTION_MAX: usize = 2000;
const NOTE_MAX: usize = 500;

/// Where a vendor's application stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VendorStatus {
    /// Waiting for an admin.
    Pending,
    /// May publish, and others see it.
    Approved,
    /// Refused; editing the profile applies again.
    Rejected,
    /// Was approved, and is hidden for now.
    Suspended,
}

impl VendorStatus {
    /// Every status.
    pub const ALL: [Self; 4] = [Self::Pending, Self::Approved, Self::Rejected, Self::Suspended];

    /// Its name in the database and the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Suspended => "suspended",
        }
    }

    /// The status with that name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == name)
    }

    /// Where an admin may move it from here.
    #[must_use]
    pub fn next(self) -> &'static [Self] {
        match self {
            Self::Pending => &[Self::Approved, Self::Rejected],
            Self::Approved => &[Self::Suspended],
            Self::Rejected | Self::Suspended => &[Self::Approved],
        }
    }

    /// Where the owner's edit leaves it: a rejected vendor applies again.
    #[must_use]
    pub fn after_edit(self) -> Self {
        if self == Self::Rejected { Self::Pending } else { self }
    }
}

/// Something in a profile that can't be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidProfile {
    /// Empty, too long or with control characters.
    #[error("A shop name has 1 to 80 characters.")]
    Name,
    /// Too long.
    #[error("A description has at most 2000 characters.")]
    Description,
    /// Too long.
    #[error("A note has at most 500 characters.")]
    Note,
}

/// What the owner writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    name: String,
    description: String,
}

impl Profile {
    /// Checks both texts, without the spaces around them.
    pub fn new(name: &str, description: &str) -> Result<Self, InvalidProfile> {
        let (name, description) = (name.trim(), description.trim());
        if !(1..=NAME_MAX).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            return Err(InvalidProfile::Name);
        }
        if description.chars().count() > DESCRIPTION_MAX || description.contains('\0') {
            return Err(InvalidProfile::Description);
        }
        Ok(Self {
            name: name.to_owned(),
            description: description.to_owned(),
        })
    }

    /// The shop's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the shop says about itself.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }
}

/// What the owner changes; what is `None` stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    /// The new name.
    pub name: Option<String>,
    /// The new description.
    pub description: Option<String>,
}

impl Changes {
    /// Checks the texts there are, as [`Profile::new`] does.
    pub fn new(name: Option<&str>, description: Option<&str>) -> Result<Self, InvalidProfile> {
        let checked = Profile::new(name.unwrap_or("unchanged"), description.unwrap_or_default())?;
        Ok(Self {
            name: name.map(|_| checked.name),
            description: description.map(|_| checked.description),
        })
    }
}

/// An admin's note: `None` when it is blank.
pub fn note(text: Option<&str>) -> Result<Option<String>, InvalidProfile> {
    let text = text.map(str::trim).filter(|text| !text.is_empty());
    match text {
        Some(text) if text.chars().count() > NOTE_MAX || text.contains('\0') => Err(InvalidProfile::Note),
        text => Ok(text.map(ToOwned::to_owned)),
    }
}

/// A vendor. `account` and `status_note` are only for its owner and the admins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vendor {
    /// Its number.
    pub id: i64,
    /// Whose it is.
    pub account: AccountId,
    /// The shop's name.
    pub name: String,
    /// What the shop says about itself.
    pub description: String,
    /// Where its application stands.
    pub status: VendorStatus,
    /// What the admin said about it.
    pub status_note: Option<String>,
    /// When it applied first.
    pub created_at: OffsetDateTime,
}

/// An admin's decision about a vendor.
#[derive(Clone, Debug)]
pub struct Decision {
    /// Who decides.
    pub admin: AccountId,
    /// The new status.
    pub status: VendorStatus,
    /// Why, for the vendor to read.
    pub note: Option<String>,
    /// When.
    pub at: OffsetDateTime,
}

/// What came of a decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decided {
    /// The vendor as it is now.
    Done(Vendor),
    /// That status can't follow this one.
    NotFrom(VendorStatus),
    /// There is no such vendor.
    Missing,
}

/// Keeps vendors.
pub trait VendorStore: Send + Sync {
    /// Adds the account's vendor, pending; [`StoreError::Taken`] when it has one or the name is used.
    fn add_vendor(
        &self,
        owner: AccountId,
        profile: Profile,
        now: OffsetDateTime,
    ) -> Later<'_, Result<Vendor, StoreError>>;
    /// The vendor with that number.
    fn vendor(&self, id: i64) -> Later<'_, Result<Option<Vendor>, StoreError>>;
    /// The account's vendor.
    fn vendor_of(&self, owner: AccountId) -> Later<'_, Result<Option<Vendor>, StoreError>>;
    /// The vendors with those numbers, in any order.
    fn vendors_numbered(&self, ids: Vec<i64>) -> Later<'_, Result<Vec<Vendor>, StoreError>>;
    /// The vendors in that status, oldest first, after the one numbered `after`.
    fn vendors(&self, status: VendorStatus, page: Page) -> Later<'_, Result<Vec<Vendor>, StoreError>>;
    /// Applies the changes and moves the status with [`VendorStatus::after_edit`].
    fn edit_vendor(&self, id: i64, changes: Changes, now: OffsetDateTime) -> Later<'_, Result<Vendor, StoreError>>;
    /// Applies the decision if the status allows it, and records it.
    fn decide(&self, id: i64, decision: Decision) -> Later<'_, Result<Decided, StoreError>>;
}

/// A part of a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    /// The last number already seen, 0 for the start.
    pub after: i64,
    /// How many at most.
    pub limit: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_names_round_trip() {
        for status in VendorStatus::ALL {
            assert_eq!(VendorStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(VendorStatus::parse("Approved"), None);
    }

    #[test]
    fn unit_only_a_rejected_vendor_applies_again_by_editing() {
        for status in VendorStatus::ALL {
            let expected = if status == VendorStatus::Rejected {
                VendorStatus::Pending
            } else {
                status
            };
            assert_eq!(status.after_edit(), expected);
            assert!(!status.next().contains(&status));
            assert!(!status.next().contains(&VendorStatus::Pending));
        }
    }

    #[test]
    fn unit_profiles_are_trimmed_and_limited() {
        let profile = Profile::new(" A Tenda ", " Cartas \n e xogos ").unwrap();
        assert_eq!(
            (profile.name(), profile.description()),
            ("A Tenda", "Cartas \n e xogos")
        );
        assert_eq!(Profile::new(" ", ""), Err(InvalidProfile::Name));
        assert_eq!(Profile::new(&"a".repeat(81), ""), Err(InvalidProfile::Name));
        assert_eq!(Profile::new("a", &"a".repeat(2001)), Err(InvalidProfile::Description));
        assert_eq!(note(Some("  ")), Ok(None));
        assert_eq!(note(Some(&"a".repeat(501))), Err(InvalidProfile::Note));
    }
}
