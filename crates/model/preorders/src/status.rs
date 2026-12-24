/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:18:00.038203
+ Revised: 	2026/12/24 14:18:00.038203
*/

//! Where a preorder stands, and the only table of which status can follow which.

use serde::{Deserialize, Serialize};

/// Where a preorder stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreorderStatus {
    /// Only its vendor sees it.
    Draft,
    /// Buyers sign up.
    Open,
    /// Sign-ups are over, and the vendor shares out the units.
    Closed,
    /// The vendor has ordered the units.
    Ordered,
    /// The units are at the vendor's.
    Arrived,
    /// Everyone has theirs.
    Fulfilled,
    /// It won't happen.
    Cancelled,
}

impl PreorderStatus {
    /// Every status, in order.
    pub const ALL: [Self; 7] = [
        Self::Draft,
        Self::Open,
        Self::Closed,
        Self::Ordered,
        Self::Arrived,
        Self::Fulfilled,
        Self::Cancelled,
    ];

    /// Its name in the database and the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Ordered => "ordered",
            Self::Arrived => "arrived",
            Self::Fulfilled => "fulfilled",
            Self::Cancelled => "cancelled",
        }
    }

    /// The status with that name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == name)
    }

    /// Where the vendor may move it from here.
    #[must_use]
    pub fn next(self) -> &'static [Self] {
        match self {
            Self::Draft => &[Self::Open, Self::Cancelled],
            Self::Open => &[Self::Closed, Self::Cancelled],
            Self::Closed => &[Self::Ordered, Self::Cancelled],
            Self::Ordered => &[Self::Arrived, Self::Cancelled],
            Self::Arrived => &[Self::Fulfilled, Self::Cancelled],
            Self::Fulfilled | Self::Cancelled => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn unit_names_round_trip() {
        for status in PreorderStatus::ALL {
            assert_eq!(PreorderStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(PreorderStatus::parse("Open"), None);
    }

    #[test]
    fn unit_only_the_last_two_are_final_and_the_rest_can_be_cancelled() {
        for status in PreorderStatus::ALL {
            let is_final = matches!(status, PreorderStatus::Fulfilled | PreorderStatus::Cancelled);
            assert_eq!(status.next().is_empty(), is_final);
            assert_eq!(status.next().contains(&PreorderStatus::Cancelled), !is_final);
        }
    }

    proptest! {
        #[test]
        fn unit_no_way_leads_back(picks in prop::collection::vec(0_usize..2, 0..12)) {
            let place = |status| PreorderStatus::ALL.iter().position(|each| *each == status);
            let mut now = PreorderStatus::Draft;
            for pick in picks {
                let Some(next) = now.next().get(pick) else { break };
                prop_assert!(place(*next) > place(now));
                now = *next;
            }
        }
    }
}
