/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:10.734158
+ Revised: 	2026/12/24 14:36:10.734158
*/

//! What a buyer may do: sign up, change it, and leave.

use selkar_backend_accounts::{AccountId, AccountKind};
use selkar_backend_preorders::PreorderStatus;
use time::OffsetDateTime;

use crate::{Leave, Reservation, ReservationError, ReservationStatus};

/// A buyer's wish.
#[derive(Clone, Copy, Debug)]
pub struct SignUp {
    /// For what.
    pub preorder: i64,
    /// Whose.
    pub buyer: AccountId,
    /// How many units.
    pub quantity: i32,
    /// When.
    pub at: OffsetDateTime,
}

/// The sign-up as it is to be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// How many units are asked for.
    pub requested: i32,
    /// All of them at once for priority after sign-ups closed; else nothing yet.
    pub granted: Option<i32>,
    /// Whether it counts as a priority sign-up.
    pub had_priority: bool,
}

/// Where a request for `quantity` units goes, with the sign-up there was. While sign-ups are open it waits for the
/// vendor. After that only priority accounts can sign up, are granted everything at once, and can only ask for more,
/// because the vendor may have ordered the units already.
pub fn place(
    (status, max_per_buyer): (PreorderStatus, i32),
    kind: AccountKind,
    before: Option<&Reservation>,
    quantity: i32,
) -> Result<Place, ReservationError> {
    use PreorderStatus::{Arrived, Closed, Open, Ordered};
    let has_priority = kind == AccountKind::Priority;
    let is_late = has_priority && matches!(status, Closed | Ordered | Arrived);
    if status != Open && !is_late {
        return Err(ReservationError::SignUpsClosed);
    }
    if let Some(before) = before.filter(|before| before.status == ReservationStatus::Collected) {
        return Err(ReservationError::Settled(before.status));
    }
    let least = before.and_then(|before| before.granted).unwrap_or(1).max(1);
    let most = max_per_buyer.max(least);
    if !(least..=most).contains(&quantity) {
        return Err(ReservationError::Quantity { least, most });
    }
    Ok(Place {
        requested: quantity,
        granted: is_late.then_some(quantity),
        had_priority: is_late || before.map_or(has_priority, |before| before.had_priority),
    })
}

/// Whether the buyer can leave this way now.
pub fn may_leave(how: Leave, status: PreorderStatus, now: ReservationStatus) -> Result<(), ReservationError> {
    let (needed, from) = match how {
        Leave::Cancel => (PreorderStatus::Open, ReservationStatus::Requested),
        Leave::Decline => (PreorderStatus::Closed, ReservationStatus::Granted),
    };
    if status != needed {
        Err(ReservationError::OnlyWhile(needed))
    } else if now != from {
        Err(ReservationError::Settled(now))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AccountKind::{Priority, Standard};

    fn before(status: ReservationStatus, granted: Option<i32>) -> Reservation {
        Reservation {
            id: 1,
            preorder: 1,
            buyer: AccountId(1),
            requested: 3,
            granted,
            had_priority: false,
            status,
            note: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn unit_only_priority_signs_up_late_and_never_after_the_end() {
        use PreorderStatus::{Arrived, Closed, Open, Ordered};
        for status in PreorderStatus::ALL {
            let standard = place((status, 4), Standard, None, 2);
            assert_eq!(standard.is_ok(), status == Open, "{status:?}");
            let priority = place((status, 4), Priority, None, 2);
            let is_late = matches!(status, Closed | Ordered | Arrived);
            assert_eq!(priority.is_ok(), status == Open || is_late, "{status:?}");
            if let Ok(placed) = priority {
                assert_eq!((placed.granted, placed.had_priority), (is_late.then_some(2), true));
            }
        }
    }

    #[test]
    fn unit_the_type_at_the_first_sign_up_counts_until_a_late_one() {
        let requested = before(ReservationStatus::Requested, None);
        let changed = place((PreorderStatus::Open, 4), Priority, Some(&requested), 4).unwrap();
        assert_eq!((changed.requested, changed.had_priority), (4, false));
        let refused = before(ReservationStatus::Refused, Some(0));
        let late = place((PreorderStatus::Closed, 4), Priority, Some(&refused), 1).unwrap();
        assert_eq!((late.granted, late.had_priority), (Some(1), true));
    }

    #[test]
    fn unit_quantities_stay_in_their_limits() {
        let ask = |quantity| place((PreorderStatus::Open, 4), Standard, None, quantity);
        let limits = Err(ReservationError::Quantity { least: 1, most: 4 });
        assert_eq!((ask(0), ask(5)), (limits, limits));
        assert!(ask(1).is_ok() && ask(4).is_ok());
        let granted = before(ReservationStatus::Granted, Some(3));
        let late = |quantity| place((PreorderStatus::Ordered, 4), Priority, Some(&granted), quantity);
        assert_eq!(late(2), Err(ReservationError::Quantity { least: 3, most: 4 }));
        assert!(late(4).is_ok());
        let collected = before(ReservationStatus::Collected, Some(3));
        let again = place((PreorderStatus::Arrived, 4), Priority, Some(&collected), 4);
        assert_eq!(again, Err(ReservationError::Settled(ReservationStatus::Collected)));
    }

    #[test]
    fn unit_buyers_cancel_while_open_and_decline_while_closed() {
        for status in PreorderStatus::ALL {
            for now in ReservationStatus::ALL {
                let cancels = may_leave(Leave::Cancel, status, now).is_ok();
                let can_cancel = status == PreorderStatus::Open && now == ReservationStatus::Requested;
                assert_eq!(cancels, can_cancel, "{status:?} {now:?}");
                let declines = may_leave(Leave::Decline, status, now).is_ok();
                let can_decline = status == PreorderStatus::Closed && now == ReservationStatus::Granted;
                assert_eq!(declines, can_decline, "{status:?} {now:?}");
            }
        }
    }
}
