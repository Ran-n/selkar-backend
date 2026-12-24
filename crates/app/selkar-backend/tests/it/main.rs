/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.598368
+ Revised: 	2026/12/24 14:17:57.792958
*/

//! The service end to end: the real router on a real PostgreSQL, one scratch database per test
//! (`#[sqlx::test]` creates and drops it on the server `DATABASE_URL` names).

mod accounts;
mod boundaries;
mod contract;
mod health;
mod preorders;
mod secrecy;
mod serving;
mod sessions;
mod support;
mod vendors;
