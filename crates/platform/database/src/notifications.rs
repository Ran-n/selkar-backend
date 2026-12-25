/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.348526
+ Revised: 	2026/12/25 17:55:33.127356
*/

//! What people are told, in PostgreSQL. [`notify`] runs inside the change it tells about, so both happen or neither.

use selkar_backend_accounts::{AccountId, PHONE_LIFETIME, StoreError};
use selkar_backend_health::Later;
use selkar_backend_notifications::{
    MAX_AGE, MAX_ATTEMPTS, Notice, Notification, NotificationKind, NotificationStore, Push, PushError, PushStore,
    Pushes, Read, retry_after,
};
use selkar_backend_vendors::Page;
use sqlx::PgConnection;
use sqlx::postgres::PgListener;
use time::{Duration, OffsetDateTime};

use crate::{Database, store_error};

/// Where PostgreSQL says that there is something new for the worker.
const CHANNEL: &str = "selkar_work";
/// So few that they are all tried before the claim ends.
const BATCH: i64 = 40;
/// A push taken by a server that then stopped is due again after this.
const CLAIM: Duration = Duration::minutes(5);

fn kind(name: &str) -> Result<NotificationKind, StoreError> {
    NotificationKind::parse(name).ok_or_else(|| StoreError::Failed(format!("unknown notification {name:?}")))
}

/// Tells each account, and queues a push to each of its phones that wants one.
pub(crate) async fn notify(
    change: &mut PgConnection,
    notices: &[Notice],
    now: OffsetDateTime,
) -> Result<(), StoreError> {
    if notices.is_empty() {
        return Ok(());
    }
    let accounts: Vec<i64> = notices.iter().map(|notice| notice.account.0).collect();
    let kinds: Vec<&str> = notices.iter().map(|notice| notice.kind.as_str()).collect();
    let preorders: Vec<Option<i64>> = notices.iter().map(|notice| notice.preorder).collect();
    let quantities: Vec<Option<i32>> = notices.iter().map(|notice| notice.quantity).collect();
    let sql = "WITH told AS (INSERT INTO notification (account_id, kind, preorder_id, quantity, created_at) \
               SELECT account, kind, preorder, quantity, $4 \
               FROM unnest($1::bigint[], $2::text[], $3::bigint[], $6::integer[]) \
               AS new (account, kind, preorder, quantity) RETURNING id, account_id, kind) \
               INSERT INTO push_delivery (notification_id, push_device_id, next_attempt_at) \
               SELECT told.id, push_device.id, $4 FROM told \
               JOIN session ON session.account_id = told.account_id AND session.last_used_at > $5 \
               JOIN push_device ON push_device.session_id = session.id \
               WHERE NOT EXISTS (SELECT 1 FROM push_opt_out \
               WHERE push_opt_out.account_id = told.account_id AND push_opt_out.kind = told.kind) \
               FOR KEY SHARE OF push_device"; // a phone signing out meanwhile must not fail the change
    let query = sqlx::query(sql).bind(accounts).bind(kinds).bind(preorders).bind(now);
    let query = query.bind(now - PHONE_LIFETIME).bind(quantities);
    query.execute(&mut *change).await.map_err(store_error)?;
    wake(change).await
}

/// Wakes the worker once the change is committed.
pub(crate) async fn wake(change: &mut PgConnection) -> Result<(), StoreError> {
    let query = sqlx::query("SELECT pg_notify($1, '')").bind(CHANNEL);
    query.execute(change).await.map(|_| ()).map_err(store_error)
}

/// Hears when there is something new for the worker.
pub struct Wakes(PgListener);

impl Wakes {
    /// Returns when something is new, or when the connection broke, because it may have been missed.
    pub async fn next(&mut self) -> Result<(), StoreError> {
        self.0.try_recv().await.map(|_| ()).map_err(store_error)
    }
}

impl Database {
    /// Starts listening.
    pub async fn wakes(&self) -> Result<Wakes, StoreError> {
        let mut listener = PgListener::connect_with(&self.pool).await.map_err(store_error)?;
        listener.listen(CHANNEL).await.map_err(store_error)?;
        Ok(Wakes(listener))
    }
}

type Entry = (
    i64,
    String,
    Option<i64>,
    Option<i32>,
    OffsetDateTime,
    Option<OffsetDateTime>,
);

fn entry((id, name, preorder, quantity, created_at, read_at): Entry) -> Result<Notification, StoreError> {
    Ok(Notification {
        id,
        kind: kind(&name)?,
        preorder,
        quantity,
        created_at,
        read_at,
    })
}

impl NotificationStore for Database {
    fn notifications(&self, account: AccountId, page: Page) -> Later<'_, Result<Vec<Notification>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT id, kind, preorder_id, quantity, created_at, read_at FROM notification \
                       WHERE account_id = $1 AND ($2 = 0 OR id < $2) ORDER BY id DESC LIMIT $3";
            let query = sqlx::query_as(sql).bind(account.0).bind(page.after).bind(page.limit);
            let rows: Vec<Entry> = query.fetch_all(&self.pool).await.map_err(store_error)?;
            rows.into_iter().map(entry).collect()
        })
    }

    fn unread(&self, account: AccountId) -> Later<'_, Result<i64, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT count(*) FROM notification WHERE account_id = $1 AND read_at IS NULL";
            let query = sqlx::query_scalar(sql).bind(account.0);
            query.fetch_one(&self.pool).await.map_err(store_error)
        })
    }

    fn mark_read(&self, account: AccountId, read: Read, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let (ids, through) = match read {
                Read::Some(ids) => (ids, 0),
                Read::Through(id) => (Vec::new(), id),
            };
            let sql = "UPDATE notification SET read_at = $4 \
                       WHERE account_id = $1 AND read_at IS NULL AND (id = ANY($2) OR id <= $3)";
            let query = sqlx::query(sql).bind(account.0).bind(ids).bind(through).bind(now);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn set_device(&self, session: i64, token: String) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let mut change = self.pool.begin().await.map_err(store_error)?;
            // the phone may have been someone else's, and the session may have had another token
            let sql = "DELETE FROM push_device WHERE (token = $1) <> (session_id = $2)";
            let query = sqlx::query(sql).bind(&token).bind(session);
            query.execute(&mut *change).await.map_err(store_error)?;
            let sql = "INSERT INTO push_device (session_id, token) VALUES ($2, $1) ON CONFLICT DO NOTHING";
            let query = sqlx::query(sql).bind(&token).bind(session);
            query.execute(&mut *change).await.map_err(store_error)?;
            change.commit().await.map_err(store_error)
        })
    }

    fn muted(&self, account: AccountId) -> Later<'_, Result<Vec<NotificationKind>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT kind FROM push_opt_out WHERE account_id = $1 ORDER BY kind";
            let query = sqlx::query_scalar(sql).bind(account.0);
            let names: Vec<String> = query.fetch_all(&self.pool).await.map_err(store_error)?;
            names.iter().map(|name| kind(name)).collect()
        })
    }

    fn mute(&self, account: AccountId, kinds: Vec<NotificationKind>) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let names: Vec<&str> = kinds.iter().map(|kind| kind.as_str()).collect();
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let sql = "DELETE FROM push_opt_out WHERE account_id = $1 AND kind <> ALL($2)";
            let query = sqlx::query(sql).bind(account.0).bind(&names);
            query.execute(&mut *change).await.map_err(store_error)?;
            let sql =
                "INSERT INTO push_opt_out (account_id, kind) SELECT $1, unnest($2::text[]) ON CONFLICT DO NOTHING";
            let query = sqlx::query(sql).bind(account.0).bind(&names);
            query.execute(&mut *change).await.map_err(store_error)?;
            change.commit().await.map_err(store_error)
        })
    }
}

#[derive(sqlx::FromRow)]
struct Due {
    id: i64,
    notification_id: i64,
    token: String,
    account_id: i64,
    kind: String,
    preorder_id: Option<i64>,
    title: Option<String>,
    quantity: Option<i32>,
    attempts: i32,
}

fn push(due: Due) -> Result<Push, StoreError> {
    Ok(Push {
        id: due.id,
        notification: due.notification_id,
        token: due.token,
        account: AccountId(due.account_id),
        kind: kind(&due.kind)?,
        preorder: due.preorder_id.zip(due.title),
        quantity: due.quantity,
        attempts: due.attempts,
    })
}

impl PushStore for Database {
    fn close_ended(&self, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>> {
        Box::pin(self.close_due(now))
    }

    fn due_pushes(&self, now: OffsetDateTime) -> Later<'_, Result<Vec<Push>, StoreError>> {
        Box::pin(async move {
            // taken in the same statement, so two servers never send the same one
            let sql = "WITH due AS (SELECT push_delivery.id FROM push_delivery \
                       JOIN notification ON notification.id = notification_id \
                       WHERE sent_at IS NULL AND attempts < $1 AND next_attempt_at <= $2 \
                       AND notification.created_at > $3 ORDER BY push_delivery.id LIMIT $4 \
                       FOR UPDATE OF push_delivery SKIP LOCKED), \
                       taken AS (UPDATE push_delivery SET next_attempt_at = $5 FROM due \
                       WHERE push_delivery.id = due.id \
                       RETURNING push_delivery.id, notification_id, push_device_id, attempts) \
                       SELECT taken.id, notification_id, token, account_id, notification.kind, preorder_id, \
                       preorder.title, quantity, attempts \
                       FROM taken JOIN push_device ON push_device.id = push_device_id \
                       JOIN notification ON notification.id = notification_id \
                       LEFT JOIN preorder ON preorder.id = preorder_id ORDER BY taken.id";
            let query = sqlx::query_as(sql)
                .bind(MAX_ATTEMPTS)
                .bind(now)
                .bind(now - MAX_AGE)
                .bind(BATCH)
                .bind(now + CLAIM);
            let rows: Vec<Due> = query.fetch_all(&self.pool).await.map_err(store_error)?;
            rows.into_iter().map(push).collect()
        })
    }

    fn push_done(
        &self,
        push: &Push,
        sent: Result<(), PushError>,
        now: OffsetDateTime,
    ) -> Later<'_, Result<(), StoreError>> {
        let (id, attempts, token) = (push.id, push.attempts + 1, push.token.clone());
        Box::pin(async move {
            let query = match sent {
                Ok(()) => sqlx::query("UPDATE push_delivery SET sent_at = $2, attempts = $3 WHERE id = $1")
                    .bind(id)
                    .bind(now)
                    .bind(attempts),
                Err(PushError::Gone) => sqlx::query("DELETE FROM push_device WHERE token = $1").bind(token),
                Err(PushError::Failed(_)) => {
                    sqlx::query("UPDATE push_delivery SET next_attempt_at = $2, attempts = $3 WHERE id = $1")
                        .bind(id)
                        .bind(now + retry_after(attempts))
                        .bind(attempts)
                }
            };
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn next_due(&self, now: OffsetDateTime, pushes: Pushes) -> Later<'_, Result<Option<OffsetDateTime>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT LEAST((SELECT min(closes_at) FROM preorder WHERE status = 'open'), \
                       (SELECT min(next_attempt_at) FROM push_delivery \
                       JOIN notification ON notification.id = notification_id \
                       WHERE $3 AND sent_at IS NULL AND attempts < $1 AND created_at > $2))";
            let query = sqlx::query_scalar(sql)
                .bind(MAX_ATTEMPTS)
                .bind(now - MAX_AGE)
                .bind(pushes == Pushes::On);
            query.fetch_one(&self.pool).await.map_err(store_error)
        })
    }
}
