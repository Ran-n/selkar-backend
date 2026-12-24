/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:53.471983
+ Revised: 	2026/12/24 12:21:53.471983
*/

//! The service end to end: the real router on a real PostgreSQL, one scratch database per test
//! (`#[sqlx::test]` creates and drops it on the server `DATABASE_URL` names).

mod boundaries;
mod health;
mod serving;
