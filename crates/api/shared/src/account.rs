/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/25 17:44:04.798482
+ Revised: 	2026/12/25 17:55:33.507814
*/

//! An account as admins see it. Its type is for them alone: not even its owner is told.

use selkar_backend_accounts::{Account, AccountKind};
use serde::Serialize;

/// Everything about an account. Only for answers to admins.
#[derive(Serialize)]
pub struct WholeAccount {
    #[serde(flatten)]
    account: Account,
    kind: AccountKind,
}

impl From<Account> for WholeAccount {
    fn from(account: Account) -> Self {
        Self {
            kind: account.kind,
            account,
        }
    }
}
