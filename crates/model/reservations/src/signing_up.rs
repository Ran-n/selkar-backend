/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:10.734158
+ Revised: 	2026/12/25 17:55:33.022139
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
    /// Whether it counts as a priority sign-up.
    pub had_priority: bool,
}

/// What a preorder lets in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    /// Where the preorder stands.
    pub status: PreorderStatus,
    /// The most one buyer can ask for.
    pub max_per_buyer: i32,
    /// Whether the vendor has shared out units.
    pub is_shared_out: bool,
}

/// Where a request for `quantity` units goes, with the sign-up there was. It waits for the vendor. Once sign-ups have
/// closed only priority accounts can sign up, and only until the units are shared out.
pub fn place(
    door: Door,
    kind: AccountKind,
    before: Option<&Reservation>,
    quantity: i32,
) -> Result<Place, ReservationError> {
    let has_priority = kind == AccountKind::Priority;
    let is_late = has_priority && door.status == PreorderStatus::Closed && !door.is_shared_out;
    if door.status != PreorderStatus::Open && !is_late {
        return Err(ReservationError::SignUpsClosed);
    }
    let (least, most) = (1, door.max_per_buyer);
    if !(least..=most).contains(&quantity) {
        return Err(ReservationError::Quantity { least, most });
    }
    Ok(Place {
        requested: quantity,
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

    fn door(status: PreorderStatus) -> Door {
        Door {
            status,
            max_per_buyer: 4,
            is_shared_out: false,
        }
    }

    fn requested() -> Reservation {
        Reservation {
            id: 1,
            number: 1,
            preorder: 1,
            buyer: AccountId(1),
            requested: 3,
            granted: None,
            had_priority: false,
            status: ReservationStatus::Requested,
            note: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn unit_only_priority_signs_up_late_and_only_until_units_are_shared_out() {
        for status in PreorderStatus::ALL {
            for is_shared_out in [false, true] {
                let ask = |kind| {
                    place(
                        Door {
                            is_shared_out,
                            ..door(status)
                        },
                        kind,
                        None,
                        2,
                    )
                };
                let is_open = status == PreorderStatus::Open;
                let is_late = status == PreorderStatus::Closed && !is_shared_out;
                assert_eq!(ask(Standard).is_ok(), is_open, "{status:?}");
                assert_eq!(ask(Priority).is_ok(), is_open || is_late, "{status:?}");
                assert!(ask(Priority).is_ok_and(|placed| placed.had_priority) || !(is_open || is_late));
            }
        }
    }

    #[test]
    fn unit_the_type_at_the_first_sign_up_counts_until_a_late_one() {
        let requested = requested();
        let change = |status, quantity| place(door(status), Priority, Some(&requested), quantity).unwrap();
        let changed = change(PreorderStatus::Open, 4);
        assert_eq!((changed.requested, changed.had_priority), (4, false));
        let late = change(PreorderStatus::Closed, 1);
        assert_eq!((late.requested, late.had_priority), (1, true));
    }

    #[test]
    fn unit_quantities_stay_in_their_limits() {
        for (status, kind) in [(PreorderStatus::Open, Standard), (PreorderStatus::Closed, Priority)] {
            let ask = |quantity| place(door(status), kind, None, quantity);
            let limits = Err(ReservationError::Quantity { least: 1, most: 4 });
            assert_eq!((ask(0), ask(5)), (limits, limits));
            assert!(ask(1).is_ok() && ask(4).is_ok());
        }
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
