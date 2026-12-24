/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:55.591126
+ Revised: 	2026/12/24 16:39:05.519579
*/

//! Accounts and sessions in PostgreSQL.

use selkar_backend_accounts::{
    Account, AccountId, AccountKind, AccountStore, Email, NewAccount, PHONE_LIFETIME, SESSION_LIFETIME, Session,
    StoreError, TokenHash,
};
use selkar_backend_health::Later;
use time::OffsetDateTime;

use crate::{Database, store_error};

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: i64,
    email: String,
    display_name: String,
    kind: String,
    is_admin: bool,
    created_at: OffsetDateTime,
}

impl TryFrom<AccountRow> for Account {
    type Error = StoreError;

    fn try_from(row: AccountRow) -> Result<Self, StoreError> {
        let kind = AccountKind::parse(&row.kind)
            .ok_or_else(|| StoreError::Failed(format!("unknown account kind {:?}", row.kind)))?;
        Ok(Self {
            id: AccountId(row.id),
            email: row.email,
            display_name: row.display_name,
            kind,
            is_admin: row.is_admin,
            created_at: row.created_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct SessionRow {
    session_id: i64,
    last_used_at: OffsetDateTime,
    has_phone: bool,
    #[sqlx(flatten)]
    account: AccountRow,
}

impl AccountStore for Database {
    fn add_account(&self, new: NewAccount, now: OffsetDateTime) -> Later<'_, Result<Account, StoreError>> {
        Box::pin(async move {
            let sql = "INSERT INTO account (email, display_name, password_hash, created_at) VALUES ($1, $2, $3, $4) \
                       RETURNING id, email, display_name, kind, is_admin, created_at";
            let row: AccountRow = sqlx::query_as(sql)
                .bind(new.email.as_str())
                .bind(new.display_name.as_str())
                .bind(new.password_hash)
                .bind(now)
                .fetch_one(&self.pool)
                .await
                .map_err(store_error)?;
            row.try_into()
        })
    }

    fn account_by_email(&self, email: Email) -> Later<'_, Result<Option<Account>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT id, email, display_name, kind, is_admin, created_at FROM account WHERE email = $1";
            let row: Option<AccountRow> = sqlx::query_as(sql)
                .bind(email.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(store_error)?;
            row.map(TryInto::try_into).transpose()
        })
    }

    fn accounts(&self, ids: Vec<AccountId>) -> Later<'_, Result<Vec<Account>, StoreError>> {
        Box::pin(async move {
            let ids: Vec<i64> = ids.into_iter().map(|id| id.0).collect();
            let sql = "SELECT id, email, display_name, kind, is_admin, created_at FROM account WHERE id = ANY($1)";
            let rows: Vec<AccountRow> = sqlx::query_as(sql)
                .bind(ids)
                .fetch_all(&self.pool)
                .await
                .map_err(store_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        })
    }

    fn password_hash(&self, email: Email) -> Later<'_, Result<Option<(AccountId, String)>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT id, password_hash FROM account WHERE email = $1";
            let row: Option<(i64, String)> = sqlx::query_as(sql)
                .bind(email.as_str())
                .fetch_optional(&self.pool)
                .await
                .map_err(store_error)?;
            Ok(row.map(|(id, hash)| (AccountId(id), hash)))
        })
    }

    fn set_password_hash(&self, account: AccountId, hash: String) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let query = sqlx::query("UPDATE account SET password_hash = $2 WHERE id = $1")
                .bind(account.0)
                .bind(hash);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn add_session(
        &self,
        account: AccountId,
        token: TokenHash,
        now: OffsetDateTime,
    ) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let sql = "INSERT INTO session (account_id, token_hash, created_at, last_used_at) VALUES ($1, $2, $3, $3)";
            let query = sqlx::query(sql).bind(account.0).bind(token.to_vec()).bind(now);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn session(&self, token: TokenHash) -> Later<'_, Result<Option<Session>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT s.id AS session_id, s.last_used_at, \
                       EXISTS (SELECT 1 FROM push_device WHERE session_id = s.id) AS has_phone, \
                       a.id, a.email, a.display_name, a.kind, a.is_admin, a.created_at \
                       FROM session s JOIN account a ON a.id = s.account_id WHERE s.token_hash = $1";
            let row: Option<SessionRow> = sqlx::query_as(sql)
                .bind(token.to_vec())
                .fetch_optional(&self.pool)
                .await
                .map_err(store_error)?;
            let Some(row) = row else { return Ok(None) };
            let account = row.account.try_into()?;
            Ok(Some(Session {
                id: row.session_id,
                account,
                last_used_at: row.last_used_at,
                lifetime: if row.has_phone {
                    PHONE_LIFETIME
                } else {
                    SESSION_LIFETIME
                },
            }))
        })
    }

    fn touch_session(&self, session: i64, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let query = sqlx::query("UPDATE session SET last_used_at = $2 WHERE id = $1")
                .bind(session)
                .bind(now);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn end_session(&self, session: i64) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let query = sqlx::query("DELETE FROM session WHERE id = $1").bind(session);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn end_sessions(&self, account: AccountId) -> Later<'_, Result<(), StoreError>> {
        Box::pin(async move {
            let query = sqlx::query("DELETE FROM session WHERE account_id = $1").bind(account.0);
            query.execute(&self.pool).await.map(|_| ()).map_err(store_error)
        })
    }

    fn purge_sessions(&self, now: OffsetDateTime) -> Later<'_, Result<u64, StoreError>> {
        Box::pin(async move {
            let sql = "DELETE FROM session WHERE last_used_at <= $1 AND (last_used_at <= $2 \
                       OR NOT EXISTS (SELECT 1 FROM push_device WHERE session_id = session.id))";
            let query = sqlx::query(sql).bind(now - SESSION_LIFETIME).bind(now - PHONE_LIFETIME);
            query
                .execute(&self.pool)
                .await
                .map(|done| done.rows_affected())
                .map_err(store_error)
        })
    }

    fn set_kind(
        &self,
        admin: AccountId,
        target: AccountId,
        (kind, now): (AccountKind, OffsetDateTime),
    ) -> Later<'_, Result<Option<Account>, StoreError>> {
        Box::pin(async move {
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let sql = "UPDATE account SET kind = $2 WHERE id = $1 \
                       RETURNING id, email, display_name, kind, is_admin, created_at";
            let row: Option<AccountRow> = sqlx::query_as(sql)
                .bind(target.0)
                .bind(kind.as_str())
                .fetch_optional(&mut *change)
                .await
                .map_err(store_error)?;
            let Some(row) = row else { return Ok(None) };
            sqlx::query(
                "INSERT INTO admin_action (admin_account_id, action, target_account_id, created_at) \
                 VALUES ($1, 'account_' || $2, $3, $4)",
            )
            .bind(admin.0)
            .bind(kind.as_str())
            .bind(target.0)
            .bind(now)
            .execute(&mut *change)
            .await
            .map_err(store_error)?;
            change.commit().await.map_err(store_error)?;
            row.try_into().map(Some)
        })
    }

    fn grant_admin(&self, email: Email, now: OffsetDateTime) -> Later<'_, Result<bool, StoreError>> {
        Box::pin(async move {
            let sql = "WITH granted AS (UPDATE account SET is_admin = true WHERE email = $1 RETURNING id) \
                       INSERT INTO admin_action (action, target_account_id, created_at) \
                       SELECT 'grant_admin', id, $2 FROM granted";
            let query = sqlx::query(sql).bind(email.as_str()).bind(now);
            query
                .execute(&self.pool)
                .await
                .map(|done| done.rows_affected() == 1)
                .map_err(store_error)
        })
    }
}
