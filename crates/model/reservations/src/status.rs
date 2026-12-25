/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:11.016070
+ Revised: 	2026/12/25 17:55:33.080030
*/

//! Where a sign-up stands, and what moves it.

use selkar_backend_preorders::PreorderStatus;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ReservationError;

/// Where a sign-up stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationStatus {
    /// The vendor hasn't decided.
    Requested,
    /// The buyer gets some or all of the units.
    Granted,
    /// The buyer gets none, for now.
    Refused,
    /// The buyer didn't want the units granted.
    DeclinedByBuyer,
    /// The buyer left before sign-ups closed.
    CancelledByBuyer,
    /// The vendor cancelled it, or the whole preorder.
    CancelledByVendor,
    /// The buyer has the units.
    Collected,
}

impl ReservationStatus {
    /// Every status.
    pub const ALL: [Self; 7] = [
        Self::Requested,
        Self::Granted,
        Self::Refused,
        Self::DeclinedByBuyer,
        Self::CancelledByBuyer,
        Self::CancelledByVendor,
        Self::Collected,
    ];

    /// Its name in the database and the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Granted => "granted",
            Self::Refused => "refused",
            Self::DeclinedByBuyer => "declined_by_buyer",
            Self::CancelledByBuyer => "cancelled_by_buyer",
            Self::CancelledByVendor => "cancelled_by_vendor",
            Self::Collected => "collected",
        }
    }

    /// The status with that name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == name)
    }

    /// Whether the vendor can still decide about it.
    #[must_use]
    pub fn is_open(self) -> bool {
        matches!(self, Self::Requested | Self::Granted | Self::Refused)
    }
}

/// How a buyer leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Takes the request back while sign-ups are open.
    Cancel,
    /// Doesn't want what was granted.
    Decline,
}

/// What the vendor does with sign-ups one by one or many at once.
#[derive(Clone, Debug)]
pub struct Settle {
    /// Which ones, by their random numbers.
    pub reservations: Vec<i64>,
    /// Collected, or cancelled by the vendor.
    pub is_collected: bool,
    /// Why, for the buyer to read.
    pub note: Option<String>,
    /// When.
    pub at: OffsetDateTime,
}

impl Settle {
    /// The status it leaves.
    #[must_use]
    pub fn status(&self) -> ReservationStatus {
        if self.is_collected {
            ReservationStatus::Collected
        } else {
            ReservationStatus::CancelledByVendor
        }
    }

    /// Whether it can be done to a sign-up that stands at `now`, while the preorder is `preorder`.
    pub fn check(&self, now: ReservationStatus, preorder: PreorderStatus) -> Result<(), ReservationError> {
        if self.is_collected && preorder != PreorderStatus::Arrived {
            return Err(ReservationError::OnlyWhile(PreorderStatus::Arrived));
        }
        if preorder.next().is_empty() {
            return Err(ReservationError::Over);
        }
        let is_possible = if self.is_collected {
            now == ReservationStatus::Granted
        } else {
            now.is_open()
        };
        if is_possible {
            Ok(())
        } else {
            Err(ReservationError::Settled(now))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_names_round_trip() {
        for status in ReservationStatus::ALL {
            assert_eq!(ReservationStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(ReservationStatus::parse("Granted"), None);
    }

    #[test]
    fn unit_only_granted_units_that_arrived_are_collected() {
        let settle = |is_collected| Settle {
            reservations: vec![1],
            is_collected,
            note: None,
            at: OffsetDateTime::UNIX_EPOCH,
        };
        for now in ReservationStatus::ALL {
            let collected = settle(true).check(now, PreorderStatus::Arrived);
            assert_eq!(collected.is_ok(), now == ReservationStatus::Granted, "{now:?}");
            let cancelled = settle(false).check(now, PreorderStatus::Ordered);
            assert_eq!(cancelled.is_ok(), now.is_open(), "{now:?}");
        }
        for preorder in [PreorderStatus::Fulfilled, PreorderStatus::Cancelled] {
            let late = settle(false).check(ReservationStatus::Granted, preorder);
            assert_eq!(late, Err(ReservationError::Over));
        }
        let early = settle(true).check(ReservationStatus::Granted, PreorderStatus::Ordered);
        assert_eq!(early, Err(ReservationError::OnlyWhile(PreorderStatus::Arrived)));
    }
}
