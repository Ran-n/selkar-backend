/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:09.108143
+ Revised: 	2026/12/26 00:30:18.543302
*/

//! Sharing out the units: who gets how many follows from the total, the way the vendor chose and the sign-ups, and is
//! worked out again whenever one of them changes. Priority sign-ups are the first to get units and the last to lose them.

use selkar_backend_accounts::AccountKind::{self, Priority, Standard};
use selkar_backend_preorders::{PreorderStatus, Sharing};

use crate::{Reservation, ReservationError};

/// How many units one sign-up gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    /// The sign-up's number.
    pub reservation: i64,
    /// Its units; 0 refuses it.
    pub quantity: i32,
}

/// Whether the vendor can choose this way now: once sign-ups have closed, and until the units arrive.
pub fn may_share_out(status: PreorderStatus, sharing: Sharing) -> Result<(), ReservationError> {
    let (least, most) = (1, Sharing::MOST);
    match status {
        PreorderStatus::Draft | PreorderStatus::Open => Err(ReservationError::OnlyWhile(PreorderStatus::Closed)),
        PreorderStatus::Closed | PreorderStatus::Ordered => match sharing.limit {
            Some(limit) if !(least..=most).contains(&limit) => Err(ReservationError::Quantity { least, most }),
            _ => Ok(()),
        },
        PreorderStatus::Arrived => Err(ReservationError::Arrived),
        PreorderStatus::Fulfilled | PreorderStatus::Cancelled => Err(ReservationError::Over),
    }
}

/// What each sign-up in `held` that isn't settled gets, in the order they signed up, priority before the rest.
///
/// Without a limit everyone gets what they asked for until the units run out. With one everyone gets at most that many,
/// a unit at a time so that as many people as can be have one; what is left then goes to priority, up to what they asked
/// for. Either way each priority sign-up has a unit before any other has a second.
#[must_use]
pub fn shares(total: Option<i32>, sharing: Sharing, held: &[Reservation]) -> Vec<Grant> {
    let (open, settled): (Vec<_>, Vec<_>) = held.iter().partition(|each| each.status.is_open());
    let asked: i64 = open.iter().map(|each| i64::from(each.requested)).sum();
    let taken: i64 = settled.iter().filter_map(|each| each.granted).map(i64::from).sum();
    let mut deal = Deal {
        left: total.map_or(asked, |total| i64::from(total) - taken).max(0),
        hands: open.into_iter().map(Hand::from).collect(),
    };
    deal.hands.sort_by_key(|hand| (hand.kind == Standard, hand.reservation));
    deal.round(Priority, 1);
    if let Some(limit) = sharing.limit {
        deal.round(Priority, limit);
        deal.round(Standard, limit);
        deal.fill(Priority);
    } else {
        deal.fill(Priority);
        deal.fill(Standard);
    }
    deal.hands.iter().map(Grant::from).collect()
}

/// What a sign-up has so far.
struct Hand {
    reservation: i64,
    kind: AccountKind,
    asked: i32,
    has: i32,
}

impl From<&Reservation> for Hand {
    fn from(reservation: &Reservation) -> Self {
        Self {
            reservation: reservation.id,
            kind: if reservation.had_priority { Priority } else { Standard },
            asked: reservation.requested,
            has: 0,
        }
    }
}

impl From<&Hand> for Grant {
    fn from(hand: &Hand) -> Self {
        Self {
            reservation: hand.reservation,
            quantity: hand.has,
        }
    }
}

struct Deal {
    left: i64,
    hands: Vec<Hand>,
}

impl Deal {
    /// All that each of them still wants, one after another.
    fn fill(&mut self, kind: AccountKind) {
        for hand in self.hands.iter_mut().filter(|hand| hand.kind == kind) {
            let more = i32::try_from(self.left).unwrap_or(i32::MAX).min(hand.asked - hand.has);
            hand.has += more;
            self.left -= i64::from(more);
        }
    }

    /// One unit each, again and again, until each of them has `limit`. The turns in which everyone gets one are taken
    /// together, because there can be millions of them.
    fn round(&mut self, kind: AccountKind, limit: i32) {
        let is_theirs = |hand: &&mut Hand| hand.kind == kind;
        let mut waiting: Vec<_> = self.hands.iter_mut().filter(is_theirs).collect();
        loop {
            waiting.retain(|hand| hand.has < hand.asked.min(limit));
            let least = waiting
                .iter()
                .map(|hand| i64::from(hand.asked.min(limit) - hand.has))
                .min();
            let Some(least) = least.filter(|_| self.left > 0) else {
                return;
            };
            let people = i64::try_from(waiting.len()).unwrap_or(i64::MAX);
            let turns = least.min(self.left / people).max(1);
            for hand in &mut waiting {
                let more = turns.min(self.left);
                hand.has += i32::try_from(more).unwrap_or(0);
                self.left -= more;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use selkar_backend_accounts::AccountId;
    use time::OffsetDateTime;

    use super::*;
    use crate::ReservationStatus;

    /// Sign-ups in the order they came, from what they ask for and whether they have priority.
    fn held(asked: &[(i32, bool)]) -> Vec<Reservation> {
        let one = |(id, (requested, had_priority)): (i64, &(i32, bool))| Reservation {
            id,
            number: id,
            preorder: 1,
            buyer: AccountId(id),
            requested: *requested,
            granted: None,
            had_priority: *had_priority,
            status: ReservationStatus::Requested,
            note: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        };
        (1..).zip(asked).map(one).collect()
    }

    /// What each gets, in the order they signed up.
    fn shared(total: impl Into<Option<i32>>, limit: impl Into<Option<i32>>, held: &[Reservation]) -> Vec<i32> {
        let mut grants = shares(total.into(), Sharing { limit: limit.into() }, held);
        grants.sort_by_key(|grant| grant.reservation);
        grants.iter().map(|grant| grant.quantity).collect()
    }

    #[test]
    fn unit_the_way_is_chosen_between_closing_and_arriving() {
        for status in PreorderStatus::ALL {
            let can = matches!(status, PreorderStatus::Closed | PreorderStatus::Ordered);
            assert_eq!(
                may_share_out(status, Sharing { limit: None }).is_ok(),
                can,
                "{status:?}"
            );
            assert_eq!(may_share_out(status, Sharing { limit: Some(1) }).is_ok(), can);
            assert!(may_share_out(status, Sharing { limit: Some(0) }).is_err());
        }
    }

    #[test]
    fn unit_everyone_gets_what_they_asked_for_until_units_run_out() {
        let held = held(&[(4, false), (4, false), (3, true), (1, false)]);
        assert_eq!(shared(None, None, &held), [4, 4, 3, 1]);
        assert_eq!(shared(9, None, &held), [4, 2, 3, 0]);
        assert_eq!(shared(5, None, &held), [2, 0, 3, 0]);
        assert_eq!(shared(2, None, &held), [0, 0, 2, 0]);
    }

    #[test]
    fn unit_a_limit_gives_as_many_people_as_can_be_a_unit() {
        let people = held(&[(4, false), (1, false), (9, false)]);
        assert_eq!(shared(20, 2, &people), [2, 1, 2], "nobody gets more than the limit");
        assert_eq!(shared(4, 2, &people), [2, 1, 1]);
        assert_eq!(shared(2, 2, &people), [1, 1, 0]);
        let with_priority = held(&[(4, false), (3, true)]);
        assert_eq!(shared(3, 2, &with_priority), [1, 2]);
        assert_eq!(shared(9, 2, &with_priority), [2, 3], "what is left goes to priority");
        assert_eq!(shared(None, 2, &with_priority), [2, 3]);
    }

    #[test]
    fn unit_a_billion_units_are_shared_in_a_moment() {
        let people = held(&[(1_000_000, false); 1000]);
        assert_eq!(shared(None, 1_000_000, &people), [1_000_000; 1000]);
        let few = shared(1_000_001, 1_000_000, &people);
        assert_eq!((few[0], few[1], few[999]), (1001, 1000, 1000));
    }

    #[test]
    fn unit_each_priority_has_one_before_another_has_two() {
        let held = held(&[(4, true), (4, true), (1, false)]);
        assert_eq!(shared(5, None, &held), [4, 1, 0]);
        assert_eq!(shared(1, None, &held), [1, 0, 0]);
    }

    #[test]
    fn unit_units_that_were_collected_are_not_shared_again() {
        let mut held = held(&[(2, false), (2, false)]);
        held[0].status = ReservationStatus::Collected;
        held[0].granted = Some(2);
        assert_eq!(shared(3, None, &held), [1]);
    }

    proptest! {
        #[test]
        fn unit_shares_fit_and_priority_gains_first_and_loses_last(
            total in 0..25_i32,
            limit in prop::option::of(1..5_i32),
            asked in prop::collection::vec((1..7_i32, any::<bool>()), 1..8),
        ) {
            let held = held(&asked);
            let (fewer, more) = (shared(total, limit, &held), shared(total + 1, limit, &held));
            prop_assert!(fewer.iter().sum::<i32>() <= total);
            let mut has_loser = false;
            for (place, (requested, had_priority)) in asked.iter().enumerate() {
                prop_assert!((0..=*requested).contains(&fewer[place]));
                prop_assert!(fewer[place] <= more[place], "another unit is never worse for anyone");
                if !had_priority {
                    prop_assert!(limit.is_none_or(|limit| fewer[place] <= limit));
                    has_loser |= fewer[place] > 0;
                }
            }
            for (place, (requested, _)) in asked.iter().enumerate().filter(|(_, (_, had_priority))| *had_priority) {
                let least = (*requested).min(limit.unwrap_or(i32::MAX));
                prop_assert!(!has_loser || fewer[place] >= least, "nobody goes before priority");
            }
            let wanted: i32 = asked.iter().map(|(requested, _)| requested).sum();
            if limit.is_none() {
                prop_assert_eq!(fewer.iter().sum::<i32>(), total.min(wanted));
            }
        }
    }
}
