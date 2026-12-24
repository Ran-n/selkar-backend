/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:14.767475
+ Revised: 	2026/12/24 15:27:14.767475
*/

//! The things people are told about.

use serde::{Deserialize, Serialize};

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    /// A buyer gets all the units asked for.
    Granted,
    /// A buyer gets some of them.
    GrantedPartly,
    /// A buyer gets none.
    Refused,
    /// The vendor cancelled a buyer's sign-up.
    SignUpCancelled,
    /// A preorder with units for the buyer was ordered.
    Ordered,
    /// It arrived.
    Arrived,
    /// A preorder the buyer signed up for won't happen.
    PreorderCancelled,
    /// A vendor's preorder closed itself.
    SignUpsClosed,
    /// A buyer declined their units.
    Declined,
    /// A priority account signed up after closing.
    LatePriority,
    /// Priority went over a vendor's total.
    OverStock,
    /// A vendor may publish.
    ShopApproved,
    /// An application was refused.
    ShopRejected,
    /// A shop was hidden.
    ShopSuspended,
    /// A shop waits for an admin.
    NewApplication,
}

impl NotificationKind {
    /// Every kind.
    pub const ALL: [Self; 15] = [
        Self::Granted,
        Self::GrantedPartly,
        Self::Refused,
        Self::SignUpCancelled,
        Self::Ordered,
        Self::Arrived,
        Self::PreorderCancelled,
        Self::SignUpsClosed,
        Self::Declined,
        Self::LatePriority,
        Self::OverStock,
        Self::ShopApproved,
        Self::ShopRejected,
        Self::ShopSuspended,
        Self::NewApplication,
    ];

    /// Its name in the database, the API and the pushes.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Granted => "granted",
            Self::GrantedPartly => "granted_partly",
            Self::Refused => "refused",
            Self::SignUpCancelled => "sign_up_cancelled",
            Self::Ordered => "ordered",
            Self::Arrived => "arrived",
            Self::PreorderCancelled => "preorder_cancelled",
            Self::SignUpsClosed => "sign_ups_closed",
            Self::Declined => "declined",
            Self::LatePriority => "late_priority",
            Self::OverStock => "over_stock",
            Self::ShopApproved => "shop_approved",
            Self::ShopRejected => "shop_rejected",
            Self::ShopSuspended => "shop_suspended",
            Self::NewApplication => "new_application",
        }
    }

    /// The kind with that name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_names_round_trip() {
        for kind in NotificationKind::ALL {
            assert_eq!(NotificationKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(NotificationKind::parse("Granted"), None);
    }
}
