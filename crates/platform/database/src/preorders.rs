/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:18:00.193326
+ Revised: 	2026/12/25 17:55:33.171317
*/

//! Preorders in PostgreSQL. A change locks the preorder's row, so what it checks still holds when it writes.

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use selkar_backend_notifications::{Notice, NotificationKind};
use selkar_backend_preorders::{
    Changed, Changes, EditError, Filter, Move, MoveError, Preorder, PreorderStatus, PreorderStore, Sharing,
    StatusChange, Terms,
};
use selkar_backend_reservations::{Reservation, ReservationStatus};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};

use crate::notifications::{notify, wake};
use crate::reservations::{cancel_all, held, share_again};
use crate::{Database, store_error};

#[derive(sqlx::FromRow)]
struct PreorderRow {
    id: i64,
    vendor_id: i64,
    title: String,
    description: String,
    unit_price_cents: Option<i64>,
    currency: Option<String>,
    total_quantity: Option<i32>,
    max_per_buyer: i32,
    closes_at: OffsetDateTime,
    expected_on: Option<Date>,
    status: String,
    is_shared_out: bool,
    share_limit: Option<i32>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

fn status(name: &str) -> Result<PreorderStatus, StoreError> {
    PreorderStatus::parse(name).ok_or_else(|| StoreError::Failed(format!("unknown preorder status {name:?}")))
}

impl TryFrom<PreorderRow> for Preorder {
    type Error = StoreError;

    fn try_from(row: PreorderRow) -> Result<Self, StoreError> {
        Ok(Self {
            id: row.id,
            vendor: row.vendor_id,
            status: status(&row.status)?,
            sharing: row.is_shared_out.then_some(Sharing { limit: row.share_limit }),
            terms: Terms {
                title: row.title,
                description: row.description,
                unit_price_cents: row.unit_price_cents,
                currency: row.currency,
                total_quantity: row.total_quantity,
                max_per_buyer: row.max_per_buyer,
                closes_at: row.closes_at,
                expected_on: row.expected_on,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

impl Database {
    /// Closes the open preorders whose sign-ups have ended, as of their own deadline, and tells their vendors. In a
    /// transaction of its own, so no other preorder stays locked by one; in order, so two at once can't wait for each
    /// other.
    pub(crate) async fn close_due(&self, now: OffsetDateTime) -> Result<(), StoreError> {
        // nearly always there are none, and this runs before every question about preorders
        let sql = "SELECT EXISTS (SELECT 1 FROM preorder WHERE status = 'open' AND closes_at <= $1)";
        let is_due: bool = sqlx::query_scalar(sql)
            .bind(now)
            .fetch_one(&self.pool)
            .await
            .map_err(store_error)?;
        if !is_due {
            return Ok(());
        }
        let mut change = self.pool.begin().await.map_err(store_error)?;
        let sql = "WITH due AS (SELECT id FROM preorder WHERE status = 'open' AND closes_at <= $1 \
                   ORDER BY id FOR UPDATE), \
                   closed AS (UPDATE preorder SET status = 'closed', updated_at = closes_at \
                   FROM due WHERE preorder.id = due.id RETURNING preorder.id, vendor_id, closes_at), \
                   recorded AS (INSERT INTO preorder_status_change (preorder_id, status, changed_at) \
                   SELECT id, 'closed', closes_at FROM closed) \
                   SELECT closed.id, account_id FROM closed JOIN vendor ON vendor.id = vendor_id";
        let query = sqlx::query_as(sql).bind(now);
        let closed: Vec<(i64, i64)> = query.fetch_all(&mut *change).await.map_err(store_error)?;
        let notices: Vec<_> = closed
            .into_iter()
            .map(|(preorder, account)| Notice {
                account: AccountId(account),
                kind: NotificationKind::SignUpsClosed,
                preorder: Some(preorder),
                quantity: None,
            })
            .collect();
        notify(&mut change, &notices, now).await?;
        change.commit().await.map_err(store_error)
    }
}

/// Tells the buyers that the preorder moved, when that matters to them.
async fn tell_buyers(change: &mut PgConnection, held: &[Reservation], step: &Move) -> Result<(), StoreError> {
    let (kind, is_told): (_, fn(ReservationStatus) -> bool) = match step.status {
        PreorderStatus::Ordered => (NotificationKind::Ordered, |status| status == ReservationStatus::Granted),
        PreorderStatus::Arrived => (NotificationKind::Arrived, |status| status == ReservationStatus::Granted),
        PreorderStatus::Cancelled => (NotificationKind::PreorderCancelled, ReservationStatus::is_open),
        _ => return Ok(()),
    };
    let told = held.iter().filter(|each| is_told(each.status));
    let notices: Vec<_> = told
        .map(|each| Notice {
            account: each.buyer,
            kind,
            preorder: Some(each.preorder),
            quantity: None,
        })
        .collect();
    notify(change, &notices, step.at).await
}

pub(crate) async fn locked(change: &mut PgConnection, id: i64) -> Result<Option<Preorder>, StoreError> {
    let row: Option<PreorderRow> = sqlx::query_as("SELECT * FROM preorder WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(change)
        .await
        .map_err(store_error)?;
    row.map(TryInto::try_into).transpose()
}

async fn write_terms(
    change: &mut PgConnection,
    id: i64,
    terms: Terms,
    now: OffsetDateTime,
) -> Result<Preorder, StoreError> {
    let sql = "UPDATE preorder SET title = $2, description = $3, unit_price_cents = $4, currency = $5, \
               total_quantity = $6, max_per_buyer = $7, closes_at = $8, expected_on = $9, updated_at = $10 \
               WHERE id = $1 RETURNING *";
    let row: PreorderRow = sqlx::query_as(sql)
        .bind(id)
        .bind(terms.title)
        .bind(terms.description)
        .bind(terms.unit_price_cents)
        .bind(terms.currency)
        .bind(terms.total_quantity)
        .bind(terms.max_per_buyer)
        .bind(terms.closes_at)
        .bind(terms.expected_on)
        .bind(now)
        .fetch_one(change)
        .await
        .map_err(store_error)?;
    row.try_into()
}

async fn write_status(change: &mut PgConnection, id: i64, step: Move) -> Result<Preorder, StoreError> {
    let sql = "INSERT INTO preorder_status_change (preorder_id, status, note, changed_at) VALUES ($1, $2, $3, $4)";
    sqlx::query(sql)
        .bind(id)
        .bind(step.status.as_str())
        .bind(step.note)
        .bind(step.at)
        .execute(&mut *change)
        .await
        .map_err(store_error)?;
    let sql = "UPDATE preorder SET status = $2, updated_at = $3 WHERE id = $1 RETURNING *";
    let row: PreorderRow = sqlx::query_as(sql)
        .bind(id)
        .bind(step.status.as_str())
        .bind(step.at)
        .fetch_one(change)
        .await
        .map_err(store_error)?;
    row.try_into()
}

impl PreorderStore for Database {
    fn add_preorder(&self, vendor: i64, terms: Terms, now: OffsetDateTime) -> Later<'_, Result<Preorder, StoreError>> {
        Box::pin(async move {
            let sql = "INSERT INTO preorder (vendor_id, title, description, unit_price_cents, currency, \
                       total_quantity, max_per_buyer, closes_at, expected_on, created_at, updated_at) \
                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10) RETURNING *";
            let row: PreorderRow = sqlx::query_as(sql)
                .bind(vendor)
                .bind(terms.title)
                .bind(terms.description)
                .bind(terms.unit_price_cents)
                .bind(terms.currency)
                .bind(terms.total_quantity)
                .bind(terms.max_per_buyer)
                .bind(terms.closes_at)
                .bind(terms.expected_on)
                .bind(now)
                .fetch_one(&self.pool)
                .await
                .map_err(store_error)?;
            row.try_into()
        })
    }

    fn preorder(&self, id: i64, now: OffsetDateTime) -> Later<'_, Result<Option<Preorder>, StoreError>> {
        Box::pin(async move {
            self.close_due(now).await?;
            let query = sqlx::query_as::<_, PreorderRow>("SELECT * FROM preorder WHERE id = $1").bind(id);
            let row = query.fetch_optional(&self.pool).await.map_err(store_error)?;
            row.map(TryInto::try_into).transpose()
        })
    }

    fn preorders_numbered(&self, ids: Vec<i64>, now: OffsetDateTime) -> Later<'_, Result<Vec<Preorder>, StoreError>> {
        Box::pin(async move {
            self.close_due(now).await?;
            let query = sqlx::query_as::<_, PreorderRow>("SELECT * FROM preorder WHERE id = ANY($1)").bind(ids);
            let rows = query.fetch_all(&self.pool).await.map_err(store_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        })
    }

    fn preorders(&self, filter: Filter, now: OffsetDateTime) -> Later<'_, Result<Vec<Preorder>, StoreError>> {
        Box::pin(async move {
            self.close_due(now).await?;
            let sql = "SELECT preorder.* FROM preorder JOIN vendor ON vendor.id = preorder.vendor_id \
                       WHERE (vendor.account_id = $1 OR (vendor.status = 'approved' AND EXISTS ( \
                       SELECT 1 FROM preorder_status_change \
                       WHERE preorder_id = preorder.id AND status = 'open'))) \
                       AND ($2::text[] = '{}' OR preorder.status = ANY($2)) \
                       AND (NOT $7 OR preorder.status = 'open' OR (preorder.status = 'closed' AND NOT is_shared_out \
                       AND EXISTS (SELECT 1 FROM account WHERE id = $1 AND kind = 'priority'))) \
                       AND ($3::bigint IS NULL OR preorder.vendor_id = $3) \
                       AND ($4 = 0 OR preorder.id < $4) \
                       AND strpos(lower(concat(preorder.title, chr(10), vendor.name) COLLATE \"und-x-icu\"), \
                       lower($6 COLLATE \"und-x-icu\")) > 0 \
                       ORDER BY preorder.id DESC LIMIT $5";
            let statuses: Vec<_> = filter.statuses.into_iter().map(PreorderStatus::as_str).collect();
            let rows: Vec<PreorderRow> = sqlx::query_as(sql)
                .bind(filter.viewer.map(|account| account.0))
                .bind(statuses)
                .bind(filter.vendor)
                .bind(filter.page.after)
                .bind(filter.page.limit)
                .bind(filter.search)
                .bind(filter.is_joinable)
                .fetch_all(&self.pool)
                .await
                .map_err(store_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        })
    }

    fn edit_preorder(
        &self,
        id: i64,
        changes: Changes,
        now: OffsetDateTime,
    ) -> Later<'_, Result<Changed<EditError>, StoreError>> {
        Box::pin(async move {
            self.close_due(now).await?;
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let Some(preorder) = locked(&mut change, id).await? else {
                return Ok(Changed::Missing);
            };
            let terms = match preorder.terms.edited(changes, preorder.status) {
                Ok(terms) => terms,
                Err(error) => return Ok(Changed::Refused(error)),
            };
            let held = held(&mut change, id).await?;
            let most = held.iter().map(|each| each.requested).max().unwrap_or(0);
            if terms.max_per_buyer < preorder.terms.max_per_buyer.min(most) {
                return Ok(Changed::Refused(EditError::BelowRequests(most)));
            }
            let has_new_total = terms.total_quantity != preorder.terms.total_quantity;
            let edited = write_terms(&mut change, id, terms, now).await?;
            if has_new_total {
                share_again(&mut change, &edited, now).await?;
            }
            change.commit().await.map_err(store_error)?;
            Ok(Changed::Done(edited))
        })
    }

    fn move_preorder(&self, id: i64, step: Move) -> Later<'_, Result<Changed<MoveError>, StoreError>> {
        Box::pin(async move {
            self.close_due(step.at).await?;
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let Some(preorder) = locked(&mut change, id).await? else {
                return Ok(Changed::Missing);
            };
            if let Err(error) = preorder.may(&step) {
                return Ok(Changed::Refused(error));
            }
            let held = held(&mut change, id).await?;
            let is_undecided = held.iter().any(|each| each.status == ReservationStatus::Requested);
            if step.status == PreorderStatus::Ordered && is_undecided {
                return Ok(Changed::Refused(MoveError::Undecided));
            }
            tell_buyers(&mut change, &held, &step).await?;
            if step.status == PreorderStatus::Cancelled {
                cancel_all(&mut change, id, (step.note.clone(), step.at)).await?;
            }
            let moved = write_status(&mut change, id, step).await?;
            // an open one has a deadline the worker may not know of
            wake(&mut change).await?;
            change.commit().await.map_err(store_error)?;
            Ok(Changed::Done(moved))
        })
    }

    fn preorder_history(&self, id: i64, now: OffsetDateTime) -> Later<'_, Result<Vec<StatusChange>, StoreError>> {
        Box::pin(async move {
            self.close_due(now).await?;
            let sql = "SELECT status, note, changed_at FROM preorder_status_change WHERE preorder_id = $1 ORDER BY id";
            let rows: Vec<(String, Option<String>, OffsetDateTime)> = sqlx::query_as(sql)
                .bind(id)
                .fetch_all(&self.pool)
                .await
                .map_err(store_error)?;
            let change = |(name, note, changed_at): (String, _, _)| {
                status(&name).map(|status| StatusChange {
                    status,
                    note,
                    changed_at,
                })
            };
            rows.into_iter().map(change).collect()
        })
    }
}
