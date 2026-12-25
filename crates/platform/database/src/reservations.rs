/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:11.625378
+ Revised: 	2026/12/25 17:55:33.219286
*/

//! Sign-ups in PostgreSQL. Every change locks the preorder's row first, so changes to one preorder queue up.

use std::collections::{HashMap, HashSet};

use selkar_backend_accounts::{AccountId, AccountKind, StoreError};
use selkar_backend_health::Later;
use selkar_backend_notifications::{Notice, NotificationKind};
use selkar_backend_preorders::{Preorder, PreorderStatus, Sharing};
use selkar_backend_reservations::{
    Door, Grant, Leave, Outcome, Place, Reservation, ReservationError, ReservationStatus, ReservationStore, Settle,
    SignUp, Tally, may_leave, may_share_out, place, shares,
};
use selkar_backend_vendors::Page;
use sqlx::{PgConnection, PgTransaction};
use time::OffsetDateTime;

use crate::notifications::notify;
use crate::preorders::locked;
use crate::{Database, store_error};

const LIVE: &str = "status IN ('requested', 'granted', 'refused', 'collected')";

#[derive(sqlx::FromRow)]
struct ReservationRow {
    id: i64,
    number: i64,
    preorder_id: i64,
    buyer_account_id: i64,
    requested_quantity: i32,
    granted_quantity: Option<i32>,
    had_priority: bool,
    status: String,
    note: Option<String>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

/// A sign-up with its buyer's name.
#[derive(sqlx::FromRow)]
struct Named {
    #[sqlx(flatten)]
    reservation: ReservationRow,
    display_name: String,
}

impl TryFrom<ReservationRow> for Reservation {
    type Error = StoreError;

    fn try_from(row: ReservationRow) -> Result<Self, StoreError> {
        let status = ReservationStatus::parse(&row.status)
            .ok_or_else(|| StoreError::Failed(format!("unknown sign-up status {:?}", row.status)))?;
        Ok(Self {
            id: row.id,
            number: row.number,
            preorder: row.preorder_id,
            buyer: AccountId(row.buyer_account_id),
            requested: row.requested_quantity,
            granted: row.granted_quantity,
            had_priority: row.had_priority,
            status,
            note: row.note,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

fn all(rows: Vec<ReservationRow>) -> Result<Vec<Reservation>, StoreError> {
    rows.into_iter().map(TryInto::try_into).collect()
}

async fn live(
    connection: &mut PgConnection,
    preorder: i64,
    buyer: AccountId,
) -> Result<Option<Reservation>, StoreError> {
    let sql = format!("SELECT * FROM reservation WHERE preorder_id = $1 AND buyer_account_id = $2 AND {LIVE}");
    let query = sqlx::query_as::<_, ReservationRow>(sqlx::AssertSqlSafe(sql))
        .bind(preorder)
        .bind(buyer.0);
    let row = query.fetch_optional(connection).await.map_err(store_error)?;
    row.map(TryInto::try_into).transpose()
}

async fn kind(connection: &mut PgConnection, account: AccountId) -> Result<AccountKind, StoreError> {
    let query = sqlx::query_scalar("SELECT kind = 'priority' FROM account WHERE id = $1").bind(account.0);
    let has_priority = query.fetch_one(connection).await.map_err(store_error)?;
    Ok(if has_priority {
        AccountKind::Priority
    } else {
        AccountKind::Standard
    })
}

async fn write(change: &mut PgConnection, sign_up: SignUp, place: Place) -> Result<Reservation, StoreError> {
    let sql = format!(
        "INSERT INTO reservation (preorder_id, buyer_account_id, requested_quantity, had_priority, status, \
         created_at, updated_at) VALUES ($1, $2, $3, $4, 'requested', $5, $5) \
         ON CONFLICT (preorder_id, buyer_account_id) WHERE {LIVE} DO UPDATE SET \
         requested_quantity = excluded.requested_quantity, had_priority = excluded.had_priority, \
         updated_at = excluded.updated_at RETURNING *"
    );
    let row: ReservationRow = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(sign_up.preorder)
        .bind(sign_up.buyer.0)
        .bind(place.requested)
        .bind(place.had_priority)
        .bind(sign_up.at)
        .fetch_one(change)
        .await
        .map_err(store_error)?;
    row.try_into()
}

async fn grant(
    change: &mut PgConnection,
    grants: &[Grant],
    now: OffsetDateTime,
) -> Result<Vec<Reservation>, StoreError> {
    let (ids, quantities): (Vec<i64>, Vec<i32>) =
        grants.iter().map(|grant| (grant.reservation, grant.quantity)).unzip();
    let sql = "UPDATE reservation SET granted_quantity = new.quantity, updated_at = $3, \
               status = CASE WHEN new.quantity = 0 THEN 'refused' ELSE 'granted' END \
               FROM unnest($1::bigint[], $2::integer[]) AS new (id, quantity) \
               WHERE reservation.id = new.id AND reservation.granted_quantity IS DISTINCT FROM new.quantity \
               RETURNING reservation.*";
    let query = sqlx::query_as(sql).bind(ids).bind(quantities).bind(now);
    all(query.fetch_all(change).await.map_err(store_error)?)
}

/// Ends the sign-ups with those numbers in that status.
async fn end(
    change: &mut PgConnection,
    ids: Vec<i64>,
    (status, note, at): (ReservationStatus, Option<String>, OffsetDateTime),
) -> Result<Vec<Reservation>, StoreError> {
    let sql = "UPDATE reservation SET status = $2, note = $3, updated_at = $4 WHERE id = ANY($1) RETURNING *";
    let query = sqlx::query_as(sql).bind(ids).bind(status.as_str()).bind(note).bind(at);
    all(query.fetch_all(change).await.map_err(store_error)?)
}

/// Every live sign-up for the preorder.
pub(crate) async fn held(change: &mut PgConnection, preorder: i64) -> Result<Vec<Reservation>, StoreError> {
    let sql = format!("SELECT * FROM reservation WHERE preorder_id = $1 AND {LIVE} ORDER BY id");
    let query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(preorder);
    all(query.fetch_all(change).await.map_err(store_error)?)
}

/// Cancels every sign-up of a preorder that won't happen, but the ones already collected.
pub(crate) async fn cancel_all(
    change: &mut PgConnection,
    preorder: i64,
    (note, at): (Option<String>, OffsetDateTime),
) -> Result<(), StoreError> {
    let held = held(change, preorder).await?;
    let ids = held
        .iter()
        .filter(|each| each.status.is_open())
        .map(|each| each.id)
        .collect();
    let cancelled = (ReservationStatus::CancelledByVendor, note, at);
    end(change, ids, cancelled).await.map(|_| ())
}

/// Tells the preorder's vendor.
async fn tell_vendor(
    change: &mut PgConnection,
    preorder: &Preorder,
    (kind, at): (NotificationKind, OffsetDateTime),
) -> Result<(), StoreError> {
    let query = sqlx::query_scalar("SELECT account_id FROM vendor WHERE id = $1").bind(preorder.vendor);
    let account = AccountId(query.fetch_one(&mut *change).await.map_err(store_error)?);
    let notice = Notice {
        account,
        kind,
        preorder: Some(preorder.id),
        quantity: None,
    };
    notify(change, &[notice], at).await
}

/// Tells each buyer what became of their sign-up. `told` are the ones whose buyers knew of a share already: they are
/// told the new number.
async fn tell_buyers(
    change: &mut PgConnection,
    changed: &[Reservation],
    (told, at): (&HashSet<i64>, OffsetDateTime),
) -> Result<(), StoreError> {
    let notice = |each: &Reservation| {
        let is_new_share = told.contains(&each.id) && each.status.is_open();
        let kind = match each.status {
            _ if is_new_share => NotificationKind::ShareChanged,
            ReservationStatus::Granted if each.granted == Some(each.requested) => NotificationKind::Granted,
            ReservationStatus::Granted => NotificationKind::GrantedPartly,
            ReservationStatus::Refused => NotificationKind::Refused,
            ReservationStatus::CancelledByVendor => NotificationKind::SignUpCancelled,
            _ => return None,
        };
        Some(Notice {
            account: each.buyer,
            kind,
            preorder: Some(each.preorder),
            quantity: each.granted.filter(|_| is_new_share),
        })
    };
    let notices: Vec<_> = changed.iter().filter_map(notice).collect();
    notify(change, &notices, at).await
}

/// Works the shares out again after something they follow from changed, and tells whoever's share is another now. Nothing
/// happens before the vendor has shared out the units, or once these have arrived.
pub(crate) async fn share_again(
    change: &mut PgConnection,
    preorder: &Preorder,
    at: OffsetDateTime,
) -> Result<Vec<Reservation>, StoreError> {
    let is_settled = !matches!(preorder.status, PreorderStatus::Closed | PreorderStatus::Ordered);
    let Some(sharing) = preorder.sharing.filter(|_| !is_settled) else {
        return Ok(Vec::new());
    };
    let held = held(change, preorder.id).await?;
    let told = held.iter().filter(|each| each.granted.is_some()).map(|each| each.id);
    let told = told.collect();
    let changed = grant(change, &shares(preorder.terms.total_quantity, sharing, &held), at).await?;
    tell_buyers(change, &changed, (&told, at)).await?;
    Ok(changed)
}

async fn write_sharing(change: &mut PgConnection, id: i64, sharing: Sharing) -> Result<(), StoreError> {
    let query = sqlx::query("UPDATE preorder SET is_shared_out = true, share_limit = $2 WHERE id = $1");
    let query = query.bind(id).bind(sharing.limit);
    query.execute(change).await.map(|_| ()).map_err(store_error)
}

impl Database {
    /// A transaction with the preorder locked, if there is one.
    async fn holding(
        &self,
        preorder: i64,
        now: OffsetDateTime,
    ) -> Result<Option<(PgTransaction<'static>, Preorder)>, StoreError> {
        self.close_due(now).await?;
        let mut change = self.pool.begin().await.map_err(store_error)?;
        let preorder = locked(&mut change, preorder).await?;
        Ok(preorder.map(|preorder| (change, preorder)))
    }

    async fn page_of(&self, sql: &'static str, whose: i64, page: Page) -> Result<Vec<Reservation>, StoreError> {
        let query = sqlx::query_as(sql).bind(whose).bind(page.after).bind(page.limit);
        all(query.fetch_all(&self.pool).await.map_err(store_error)?)
    }
}

impl ReservationStore for Database {
    fn sign_up(&self, sign_up: SignUp) -> Later<'_, Outcome<Reservation>> {
        Box::pin(async move {
            let Some((mut change, preorder)) = self.holding(sign_up.preorder, sign_up.at).await? else {
                return Ok(Err(ReservationError::Missing));
            };
            let kind = kind(&mut change, sign_up.buyer).await?;
            let before = live(&mut change, preorder.id, sign_up.buyer).await?;
            let door = Door {
                status: preorder.status,
                max_per_buyer: preorder.terms.max_per_buyer,
                is_shared_out: preorder.sharing.is_some(),
            };
            let place = match place(door, kind, before.as_ref(), sign_up.quantity) {
                Ok(place) => place,
                Err(error) => return Ok(Err(error)),
            };
            let written = write(&mut change, sign_up, place).await?;
            change.commit().await.map_err(store_error)?;
            Ok(Ok(written))
        })
    }

    fn leave(&self, preorder: i64, buyer: AccountId, how: (Leave, OffsetDateTime)) -> Later<'_, Outcome<Reservation>> {
        Box::pin(async move {
            let (how, at) = how;
            let Some((mut change, preorder)) = self.holding(preorder, at).await? else {
                return Ok(Err(ReservationError::Missing));
            };
            let Some(before) = live(&mut change, preorder.id, buyer).await? else {
                return Ok(Err(ReservationError::Missing));
            };
            if let Err(error) = may_leave(how, preorder.status, before.status) {
                return Ok(Err(error));
            }
            let status = match how {
                Leave::Cancel => ReservationStatus::CancelledByBuyer,
                Leave::Decline => ReservationStatus::DeclinedByBuyer,
            };
            let ended = end(&mut change, vec![before.id], (status, None, at)).await?;
            if how == Leave::Decline {
                tell_vendor(&mut change, &preorder, (NotificationKind::Declined, at)).await?;
                share_again(&mut change, &preorder, at).await?;
            }
            change.commit().await.map_err(store_error)?;
            Ok(ended.into_iter().next().ok_or(ReservationError::Missing))
        })
    }

    fn share_out(&self, preorder: i64, sharing: Sharing, now: OffsetDateTime) -> Later<'_, Outcome<Vec<Reservation>>> {
        Box::pin(async move {
            let Some((mut change, mut preorder)) = self.holding(preorder, now).await? else {
                return Ok(Err(ReservationError::Missing));
            };
            if let Err(error) = may_share_out(preorder.status, sharing) {
                return Ok(Err(error));
            }
            write_sharing(&mut change, preorder.id, sharing).await?;
            preorder.sharing = Some(sharing);
            let changed = share_again(&mut change, &preorder, now).await?;
            change.commit().await.map_err(store_error)?;
            Ok(Ok(changed))
        })
    }

    fn settle(&self, preorder: i64, settle: Settle) -> Later<'_, Outcome<Vec<Reservation>>> {
        Box::pin(async move {
            let Some((mut change, preorder)) = self.holding(preorder, settle.at).await? else {
                return Ok(Err(ReservationError::Missing));
            };
            let sql = "SELECT * FROM reservation WHERE preorder_id = $1 AND number = ANY($2)";
            let query = sqlx::query_as(sql).bind(preorder.id).bind(&settle.reservations);
            let found = all(query.fetch_all(&mut *change).await.map_err(store_error)?)?;
            if !settle
                .reservations
                .iter()
                .all(|number| found.iter().any(|each| each.number == *number))
            {
                return Ok(Err(ReservationError::Missing));
            }
            let mut checks = found.iter().map(|each| settle.check(each.status, preorder.status));
            if let Some(Err(error)) = checks.find(Result::is_err) {
                return Ok(Err(error));
            }
            let how = (settle.status(), settle.note, settle.at);
            let ids = found.iter().map(|each| each.id).collect();
            let ended = end(&mut change, ids, how).await?;
            tell_buyers(&mut change, &ended, (&HashSet::new(), settle.at)).await?;
            if !settle.is_collected {
                share_again(&mut change, &preorder, settle.at).await?;
            }
            change.commit().await.map_err(store_error)?;
            Ok(Ok(ended))
        })
    }

    fn reservation_of(&self, preorder: i64, buyer: AccountId) -> Later<'_, Result<Option<Reservation>, StoreError>> {
        Box::pin(async move {
            let mut connection = self.pool.acquire().await.map_err(store_error)?;
            live(&mut connection, preorder, buyer).await
        })
    }

    fn reservations_by(&self, buyer: AccountId, page: Page) -> Later<'_, Result<Vec<Reservation>, StoreError>> {
        let sql = "SELECT * FROM reservation WHERE buyer_account_id = $1 AND ($2 = 0 OR id < \
                   (SELECT id FROM reservation WHERE number = $2 AND buyer_account_id = $1)) ORDER BY id DESC LIMIT $3";
        Box::pin(self.page_of(sql, buyer.0, page))
    }

    fn reservations_for(&self, preorder: i64, page: Page) -> Later<'_, Result<Vec<(Reservation, String)>, StoreError>> {
        Box::pin(async move {
            let sql = "WITH named AS (SELECT reservation.*, display_name, \
                       lower(display_name COLLATE \"und-x-icu\") COLLATE \"und-x-icu\" AS place \
                       FROM reservation JOIN account ON account.id = buyer_account_id WHERE preorder_id = $1) \
                       SELECT * FROM named WHERE $2 = 0 OR (place, number) > \
                       (SELECT place, number FROM named WHERE number = $2) ORDER BY place, number LIMIT $3";
            let query = sqlx::query_as(sql).bind(preorder).bind(page.after).bind(page.limit);
            let rows: Vec<Named> = query.fetch_all(&self.pool).await.map_err(store_error)?;
            let one = |named: Named| Ok((named.reservation.try_into()?, named.display_name));
            rows.into_iter().map(one).collect()
        })
    }

    fn tallies(&self, preorders: Vec<i64>) -> Later<'_, Result<HashMap<i64, Tally>, StoreError>> {
        Box::pin(async move {
            let sql = format!(
                "SELECT preorder_id, SUM(requested_quantity), \
                 COALESCE(SUM(granted_quantity) FILTER (WHERE status IN ('granted', 'collected')), 0) \
                 FROM reservation WHERE preorder_id = ANY($1) AND {LIVE} GROUP BY preorder_id"
            );
            let query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(preorders);
            let rows: Vec<(i64, i64, i64)> = query.fetch_all(&self.pool).await.map_err(store_error)?;
            let tally = |(preorder, requested, granted)| (preorder, Tally { requested, granted });
            Ok(rows.into_iter().map(tally).collect())
        })
    }
}
