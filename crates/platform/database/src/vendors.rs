/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:55.848061
+ Revised: 	2026/12/25 17:55:33.274772
*/

//! Vendors in PostgreSQL. A decision locks the vendor's row, so two admins can't decide at once.

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use selkar_backend_notifications::{Notice, NotificationKind};
use selkar_backend_vendors::{Changes, Decided, Decision, Page, Profile, Vendor, VendorStatus, VendorStore};
use sqlx::PgConnection;
use time::OffsetDateTime;

use crate::notifications::notify;
use crate::{Database, store_error};

#[derive(sqlx::FromRow)]
struct VendorRow {
    id: i64,
    account_id: i64,
    name: String,
    description: String,
    status: String,
    status_note: Option<String>,
    created_at: OffsetDateTime,
}

impl TryFrom<VendorRow> for Vendor {
    type Error = StoreError;

    fn try_from(row: VendorRow) -> Result<Self, StoreError> {
        let status = VendorStatus::parse(&row.status)
            .ok_or_else(|| StoreError::Failed(format!("unknown vendor status {:?}", row.status)))?;
        Ok(Self {
            id: row.id,
            account: AccountId(row.account_id),
            name: row.name,
            description: row.description,
            status,
            status_note: row.status_note,
            created_at: row.created_at,
        })
    }
}

async fn locked(change: &mut PgConnection, id: i64) -> Result<Option<Vendor>, StoreError> {
    let row: Option<VendorRow> = sqlx::query_as("SELECT * FROM vendor WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(change)
        .await
        .map_err(store_error)?;
    row.map(TryInto::try_into).transpose()
}

async fn record(change: &mut PgConnection, target: AccountId, decision: &Decision) -> Result<(), StoreError> {
    sqlx::query(
        "INSERT INTO admin_action (admin_account_id, action, target_account_id, note, created_at) \
         VALUES ($1, 'vendor_' || $2, $3, $4, $5)",
    )
    .bind(decision.admin.0)
    .bind(decision.status.as_str())
    .bind(target.0)
    .bind(decision.note.as_deref())
    .bind(decision.at)
    .execute(change)
    .await
    .map(|_| ())
    .map_err(store_error)
}

/// Tells every admin that a shop waits for them.
async fn tell_admins(change: &mut PgConnection, now: OffsetDateTime) -> Result<(), StoreError> {
    let query = sqlx::query_scalar("SELECT id FROM account WHERE is_admin");
    let admins: Vec<i64> = query.fetch_all(&mut *change).await.map_err(store_error)?;
    let kind = NotificationKind::NewApplication;
    let notices: Vec<_> = admins
        .into_iter()
        .map(|admin| Notice {
            account: AccountId(admin),
            kind,
            preorder: None,
            quantity: None,
        })
        .collect();
    notify(change, &notices, now).await
}

/// Tells the owner what was decided.
async fn tell_owner(change: &mut PgConnection, owner: AccountId, decision: &Decision) -> Result<(), StoreError> {
    let kind = match decision.status {
        VendorStatus::Approved => NotificationKind::ShopApproved,
        VendorStatus::Rejected => NotificationKind::ShopRejected,
        VendorStatus::Suspended => NotificationKind::ShopSuspended,
        VendorStatus::Pending => return Ok(()),
    };
    let notice = Notice {
        account: owner,
        kind,
        preorder: None,
        quantity: None,
    };
    notify(change, &[notice], decision.at).await
}

impl VendorStore for Database {
    fn add_vendor(
        &self,
        owner: AccountId,
        profile: Profile,
        now: OffsetDateTime,
    ) -> Later<'_, Result<Vendor, StoreError>> {
        Box::pin(async move {
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let sql = "INSERT INTO vendor (account_id, name, description, created_at) VALUES ($1, $2, $3, $4) \
                       RETURNING *";
            let row: VendorRow = sqlx::query_as(sql)
                .bind(owner.0)
                .bind(profile.name())
                .bind(profile.description())
                .bind(now)
                .fetch_one(&mut *change)
                .await
                .map_err(store_error)?;
            tell_admins(&mut change, now).await?;
            change.commit().await.map_err(store_error)?;
            row.try_into()
        })
    }

    fn vendor(&self, id: i64) -> Later<'_, Result<Option<Vendor>, StoreError>> {
        Box::pin(async move {
            let query = sqlx::query_as::<_, VendorRow>("SELECT * FROM vendor WHERE id = $1").bind(id);
            let row = query.fetch_optional(&self.pool).await.map_err(store_error)?;
            row.map(TryInto::try_into).transpose()
        })
    }

    fn vendor_of(&self, owner: AccountId) -> Later<'_, Result<Option<Vendor>, StoreError>> {
        Box::pin(async move {
            let query = sqlx::query_as::<_, VendorRow>("SELECT * FROM vendor WHERE account_id = $1").bind(owner.0);
            let row = query.fetch_optional(&self.pool).await.map_err(store_error)?;
            row.map(TryInto::try_into).transpose()
        })
    }

    fn vendors_numbered(&self, ids: Vec<i64>) -> Later<'_, Result<Vec<Vendor>, StoreError>> {
        Box::pin(async move {
            let query = sqlx::query_as::<_, VendorRow>("SELECT * FROM vendor WHERE id = ANY($1)").bind(ids);
            let rows = query.fetch_all(&self.pool).await.map_err(store_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        })
    }

    fn vendors(&self, status: VendorStatus, page: Page) -> Later<'_, Result<Vec<Vendor>, StoreError>> {
        Box::pin(async move {
            let sql = "SELECT * FROM vendor WHERE status = $1 AND id > $2 ORDER BY id LIMIT $3";
            let rows: Vec<VendorRow> = sqlx::query_as(sql)
                .bind(status.as_str())
                .bind(page.after)
                .bind(page.limit)
                .fetch_all(&self.pool)
                .await
                .map_err(store_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        })
    }

    fn edit_vendor(&self, id: i64, changes: Changes, now: OffsetDateTime) -> Later<'_, Result<Vendor, StoreError>> {
        Box::pin(async move {
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let vendor = locked(&mut change, id).await?;
            let vendor = vendor.ok_or_else(|| StoreError::Failed(format!("vendor {id} is gone")))?;
            let sql = "UPDATE vendor SET name = COALESCE($2, name), description = COALESCE($3, description), status = $4 \
                       WHERE id = $1 RETURNING *";
            let row: VendorRow = sqlx::query_as(sql)
                .bind(id)
                .bind(changes.name)
                .bind(changes.description)
                .bind(vendor.status.after_edit().as_str())
                .fetch_one(&mut *change)
                .await
                .map_err(store_error)?;
            if vendor.status != vendor.status.after_edit() {
                tell_admins(&mut change, now).await?;
            }
            change.commit().await.map_err(store_error)?;
            row.try_into()
        })
    }

    fn decide(&self, id: i64, decision: Decision) -> Later<'_, Result<Decided, StoreError>> {
        Box::pin(async move {
            let mut change = self.pool.begin().await.map_err(store_error)?;
            let Some(vendor) = locked(&mut change, id).await? else {
                return Ok(Decided::Missing);
            };
            if !vendor.status.next().contains(&decision.status) {
                return Ok(Decided::NotFrom(vendor.status));
            }
            let sql = "UPDATE vendor SET status = $2, status_note = $3 WHERE id = $1 RETURNING *";
            let row: VendorRow = sqlx::query_as(sql)
                .bind(id)
                .bind(decision.status.as_str())
                .bind(decision.note.as_deref())
                .fetch_one(&mut *change)
                .await
                .map_err(store_error)?;
            record(&mut change, vendor.account, &decision).await?;
            tell_owner(&mut change, vendor.account, &decision).await?;
            change.commit().await.map_err(store_error)?;
            row.try_into().map(Decided::Done)
        })
    }
}
