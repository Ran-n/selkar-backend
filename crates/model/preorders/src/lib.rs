/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.956619
+ Revised: 	2026/12/25 17:55:32.848984
*/

//! Preorders: what a vendor announces, how it moves on, and who sees it.

mod status;
mod terms;

pub use status::PreorderStatus;
pub use terms::{Changes, EditError, InvalidTerms, Terms};

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use selkar_backend_vendors::Page;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// A preorder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preorder {
    /// Its number.
    pub id: i64,
    /// Whose it is.
    pub vendor: i64,
    /// What the vendor wrote.
    pub terms: Terms,
    /// Where it stands.
    pub status: PreorderStatus,
    /// How its units are shared out; `None` until the vendor says so.
    pub sharing: Option<Sharing>,
    /// When it was written.
    pub created_at: OffsetDateTime,
    /// When its terms or its status changed last.
    pub updated_at: OffsetDateTime,
}

/// How a vendor shares out the units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sharing {
    /// As many as each person gets before what is left is shared; `None` is as many as they asked for.
    pub limit: Option<i32>,
}

impl Sharing {
    /// The highest limit.
    pub const MOST: i32 = 1_000_000;
}

/// A move to another status.
#[derive(Clone, Debug)]
pub struct Move {
    /// The new status.
    pub status: PreorderStatus,
    /// Why, for the buyers to read.
    pub note: Option<String>,
    /// When.
    pub at: OffsetDateTime,
}

/// One past change of status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StatusChange {
    /// What it became.
    pub status: PreorderStatus,
    /// What the vendor said.
    pub note: Option<String>,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    pub changed_at: OffsetDateTime,
}

/// What came of a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changed<E> {
    /// The preorder as it is now.
    Done(Preorder),
    /// Why it can't be.
    Refused(E),
    /// There is no such preorder.
    Missing,
}

/// Why a preorder can't move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    /// That status can't follow this one.
    NotFrom(PreorderStatus),
    /// It can't open, because its sign-ups would have ended.
    DeadlinePassed,
    /// It can't be ordered, because the units aren't shared out.
    Undecided,
}

impl Preorder {
    /// Whether the move can be done.
    pub fn may(&self, step: &Move) -> Result<(), MoveError> {
        if !self.status.next().contains(&step.status) {
            return Err(MoveError::NotFrom(self.status));
        }
        if step.status == PreorderStatus::Open && self.terms.closes_at <= step.at {
            return Err(MoveError::DeadlinePassed);
        }
        Ok(())
    }
}

/// Which preorders a list has. A draft and anything of a vendor who isn't approved are only for the owner.
#[derive(Clone, Debug)]
pub struct Filter {
    /// Who asks.
    pub viewer: Option<AccountId>,
    /// Only those that stand at one of these; empty for all.
    pub statuses: Vec<PreorderStatus>,
    /// Only those the viewer can sign up for.
    pub is_joinable: bool,
    /// Only this vendor's.
    pub vendor: Option<i64>,
    /// Only those with this in their title or their vendor's name; empty for all.
    pub search: String,
    /// Which part of the list, newest first.
    pub page: Page,
}

/// Keeps preorders. Every method first closes the open ones whose sign-ups have ended by `now`, so none is ever seen
/// open past its deadline.
pub trait PreorderStore: Send + Sync {
    /// Adds a draft.
    fn add_preorder(&self, vendor: i64, terms: Terms, now: OffsetDateTime) -> Later<'_, Result<Preorder, StoreError>>;
    /// The preorder with that number.
    fn preorder(&self, id: i64, now: OffsetDateTime) -> Later<'_, Result<Option<Preorder>, StoreError>>;
    /// The preorders with those numbers, in any order.
    fn preorders_numbered(&self, ids: Vec<i64>, now: OffsetDateTime) -> Later<'_, Result<Vec<Preorder>, StoreError>>;
    /// The preorders that match, newest first.
    fn preorders(&self, filter: Filter, now: OffsetDateTime) -> Later<'_, Result<Vec<Preorder>, StoreError>>;
    /// Changes the terms with [`Terms::edited`]. With another total, shared units are shared again.
    fn edit_preorder(
        &self,
        id: i64,
        changes: Changes,
        now: OffsetDateTime,
    ) -> Later<'_, Result<Changed<EditError>, StoreError>>;
    /// Moves it if [`Preorder::may`] says so, and records it.
    fn move_preorder(&self, id: i64, step: Move) -> Later<'_, Result<Changed<MoveError>, StoreError>>;
    /// Its changes of status, oldest first.
    fn preorder_history(&self, id: i64, now: OffsetDateTime) -> Later<'_, Result<Vec<StatusChange>, StoreError>>;
}
