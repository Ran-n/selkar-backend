/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:09.108143
+ Revised: 	2026/12/24 14:36:09.108143
*/

//! Sharing out the units. Priority sign-ups get all theirs first; the vendor decides about the rest.

use std::collections::HashMap;

use serde::Deserialize;

use crate::{Reservation, ReservationError};

/// How many units one sign-up gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Grant {
    /// The sign-up's number.
    pub reservation: i64,
    /// Its units; 0 refuses it.
    pub quantity: i32,
}

/// The grants to write: the vendor's, and every priority sign-up in full. `held` are the preorder's sign-ups that hold
/// or may get units.
///
/// A grant already made can only go up. The standard grants must fit in what priority leaves of the total; when priority
/// alone goes over it, nobody loses a grant, but no standard grant can go up either.
pub fn allocation(total: Option<i32>, held: &[Reservation], wanted: &[Grant]) -> Result<Vec<Grant>, ReservationError> {
    let known: HashMap<i64, &Reservation> = held.iter().map(|each| (each.id, each)).collect();
    let mut grants = HashMap::new();
    for grant in wanted {
        let reservation = known.get(&grant.reservation).ok_or(ReservationError::Missing)?;
        check(reservation, grant.quantity)?;
        grants.insert(grant.reservation, grant.quantity);
    }
    let priority = held.iter().filter(|each| each.had_priority && each.status.is_open());
    grants.extend(priority.map(|each| (each.id, each.requested)));
    let units = |is_priority: bool, grants: &HashMap<i64, i32>| -> i64 {
        let some = held.iter().filter(|each| each.had_priority == is_priority);
        some.map(|each| i64::from(grants.get(&each.id).copied().or(each.granted).unwrap_or(0)))
            .sum()
    };
    let (before, after) = (units(false, &HashMap::new()), units(false, &grants));
    let for_standard = total.map(|total| i64::from(total) - units(true, &grants));
    if let Some(most) = for_standard.filter(|most| after > *most && after > before) {
        return Err(ReservationError::OverStock((most - before).max(0)));
    }
    let mut grants: Vec<Grant> = grants
        .into_iter()
        .map(|(reservation, quantity)| Grant { reservation, quantity })
        .collect();
    grants.sort_by_key(|grant| grant.reservation);
    Ok(grants)
}

fn check(reservation: &Reservation, quantity: i32) -> Result<(), ReservationError> {
    if !reservation.status.is_open() {
        return Err(ReservationError::Settled(reservation.status));
    }
    if reservation.had_priority && quantity != reservation.requested {
        return Err(ReservationError::PriorityInFull);
    }
    let (least, most) = (reservation.granted.unwrap_or(0), reservation.requested);
    if (least..=most).contains(&quantity) {
        Ok(())
    } else {
        Err(ReservationError::Quantity { least, most })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use selkar_backend_accounts::AccountKind::{Priority, Standard};
    use selkar_backend_accounts::{AccountId, AccountKind};
    use time::OffsetDateTime;

    use super::*;
    use crate::ReservationStatus;

    fn request(id: i64, requested: i32, kind: AccountKind) -> Reservation {
        Reservation {
            id,
            preorder: 1,
            buyer: AccountId(id),
            requested,
            granted: None,
            had_priority: kind == Priority,
            status: ReservationStatus::Requested,
            note: None,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn granted(id: i64, (requested, granted): (i32, i32)) -> Reservation {
        Reservation {
            granted: Some(granted),
            status: ReservationStatus::Granted,
            ..request(id, requested, Standard)
        }
    }

    fn grant(reservation: i64, quantity: i32) -> Grant {
        Grant { reservation, quantity }
    }

    #[test]
    fn unit_priority_goes_first_even_when_nobody_names_it() {
        let held = [request(1, 4, Standard), request(2, 3, Priority)];
        assert_eq!(
            allocation(Some(5), &held, &[grant(1, 2)]),
            Ok(vec![grant(1, 2), grant(2, 3)])
        );
        assert_eq!(
            allocation(Some(5), &held, &[grant(1, 3)]),
            Err(ReservationError::OverStock(2))
        );
        assert_eq!(
            allocation(Some(5), &held, &[grant(2, 2)]),
            Err(ReservationError::PriorityInFull)
        );
        assert_eq!(allocation(None, &held, &[grant(1, 4)]).unwrap().len(), 2);
    }

    #[test]
    fn unit_a_grant_only_goes_up_and_never_past_the_request() {
        let held = [granted(1, (4, 2))];
        let limits = Err(ReservationError::Quantity { least: 2, most: 4 });
        assert_eq!(allocation(None, &held, &[grant(1, 1)]), limits);
        assert_eq!(allocation(None, &held, &[grant(1, 5)]), limits);
        assert!(allocation(None, &held, &[grant(1, 3)]).is_ok());
        assert_eq!(allocation(None, &held, &[grant(9, 1)]), Err(ReservationError::Missing));
    }

    #[test]
    fn unit_priority_over_the_stock_takes_from_nobody() {
        let held = [granted(1, (4, 2)), request(2, 3, Priority)];
        assert_eq!(allocation(Some(2), &held, &[]), Ok(vec![grant(2, 3)]));
        assert_eq!(
            allocation(Some(2), &held, &[grant(1, 3)]),
            Err(ReservationError::OverStock(0))
        );
    }

    proptest! {
        #[test]
        fn unit_only_priority_can_go_over_the_stock(
            total in 1..30_i32,
            asked in prop::collection::vec((1..9_i32, prop::sample::select(vec![Standard, Priority]), 0..9_i32), 1..8),
        ) {
            let held: Vec<_> = (1..).zip(&asked).map(|(id, (units, kind, _))| request(id, *units, *kind)).collect();
            let wanted: Vec<_> = held.iter().zip(&asked).filter(|(each, _)| !each.had_priority)
                .map(|(each, (_, _, wish))| grant(each.id, (*wish).min(each.requested))).collect();
            let priority: i32 = held.iter().filter(|each| each.had_priority).map(|each| each.requested).sum();
            let wishes: i32 = wanted.iter().map(|each| each.quantity).sum();
            match allocation(Some(total), &held, &wanted) {
                Ok(grants) => {
                    let given: i32 = grants.iter().map(|each| each.quantity).sum();
                    prop_assert_eq!(given, priority + wishes);
                    prop_assert!(given <= total || wishes == 0);
                }
                Err(error) => {
                    prop_assert_eq!(error, ReservationError::OverStock(i64::from((total - priority).max(0))));
                    prop_assert!(wishes + priority > total);
                }
            }
        }
    }
}
