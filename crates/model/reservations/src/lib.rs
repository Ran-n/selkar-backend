/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:09.566131
+ Revised: 	2026/12/24 14:47:10.290103
*/

//! Sign-ups for a preorder: what a buyer may do and when, and how the vendor shares out the units.

mod allocation;
mod signing_up;
mod status;

pub use allocation::{Grant, allocation};
pub use signing_up::{Place, SignUp, may_leave, place};
pub use status::{Leave, ReservationStatus, Settle};

use std::collections::HashMap;

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use selkar_backend_preorders::PreorderStatus;
use selkar_backend_vendors::Page;
use time::OffsetDateTime;

/// One buyer's sign-up for one preorder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservation {
    /// Its number.
    pub id: i64,
    /// For what.
    pub preorder: i64,
    /// Whose.
    pub buyer: AccountId,
    /// How many units the buyer asks for.
    pub requested: i32,
    /// How many they get; `None` until the vendor decides.
    pub granted: Option<i32>,
    /// Whether the account had priority when it signed up. A later change of its type doesn't alter this.
    pub had_priority: bool,
    /// Where it stands.
    pub status: ReservationStatus,
    /// What the vendor said when cancelling it.
    pub note: Option<String>,
    /// When the buyer signed up first.
    pub created_at: OffsetDateTime,
    /// When it changed last.
    pub updated_at: OffsetDateTime,
}

/// Why something can't be done with a sign-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReservationError {
    /// There is no such preorder or sign-up.
    #[error("There is nothing here.")]
    Missing,
    /// Too late, for an account without priority or for everyone.
    #[error("Sign-ups are closed.")]
    SignUpsClosed,
    /// Not a quantity this buyer can have.
    #[error("The quantity must be from {least} to {most}.")]
    Quantity {
        /// The fewest.
        least: i32,
        /// The most.
        most: i32,
    },
    /// The preorder must be in another status for this.
    #[error("This can only be done while the preorder is {}.", .0.as_str())]
    OnlyWhile(PreorderStatus),
    /// The preorder is finished or cancelled.
    #[error("This preorder is over.")]
    Over,
    /// The sign-up's own status doesn't allow it.
    #[error("A sign-up that is {} can't change this way.", .0.as_str())]
    Settled(ReservationStatus),
    /// A priority account always gets all its units.
    #[error("Priority sign-ups are always granted in full.")]
    PriorityInFull,
    /// The grants add up to more than there is.
    #[error("There are only {0} units left.")]
    OverStock(i64),
}

/// How many units a preorder's buyers have asked for and been given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Asked for.
    pub requested: i64,
    /// Given.
    pub granted: i64,
}

impl Tally {
    /// The units to get beyond the total, because priority accounts always get theirs.
    #[must_use]
    pub fn over(self, total: Option<i32>) -> i64 {
        total.map_or(0, |total| (self.granted - i64::from(total)).max(0))
    }
}

/// An answer that can also be a refusal.
pub type Outcome<T> = Result<Result<T, ReservationError>, StoreError>;

/// Keeps sign-ups. Each change locks the preorder, so changes to one preorder happen one after another.
pub trait ReservationStore: Send + Sync {
    /// Signs up, or changes the sign-up there is, with [`place`].
    fn sign_up(&self, sign_up: SignUp) -> Later<'_, Outcome<Reservation>>;
    /// The buyer leaves, if [`may_leave`] says so.
    fn leave(&self, preorder: i64, buyer: AccountId, how: (Leave, OffsetDateTime)) -> Later<'_, Outcome<Reservation>>;
    /// Shares out units with [`allocation`]: all the grants or none. Answers the sign-ups that changed.
    fn allocate(&self, preorder: i64, grants: Vec<Grant>, now: OffsetDateTime) -> Later<'_, Outcome<Vec<Reservation>>>;
    /// The vendor cancels sign-ups or marks them collected: all of them or none.
    fn settle(&self, preorder: i64, settle: Settle) -> Later<'_, Outcome<Vec<Reservation>>>;
    /// The buyer's sign-up for the preorder, if they have a live one.
    fn reservation_of(&self, preorder: i64, buyer: AccountId) -> Later<'_, Result<Option<Reservation>, StoreError>>;
    /// Every sign-up of the buyer, newest first.
    fn reservations_by(&self, buyer: AccountId, page: Page) -> Later<'_, Result<Vec<Reservation>, StoreError>>;
    /// The sign-ups for the preorder, in the order they came.
    fn reservations_for(&self, preorder: i64, page: Page) -> Later<'_, Result<Vec<Reservation>, StoreError>>;
    /// The tallies of those preorders; one without sign-ups may be missing.
    fn tallies(&self, preorders: Vec<i64>) -> Later<'_, Result<HashMap<i64, Tally>, StoreError>>;
}
