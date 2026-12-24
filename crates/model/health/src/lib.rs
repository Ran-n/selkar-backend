/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:54.433335
+ Revised: 	2026/12/24 12:21:54.433335
*/

//! Whether the service can do its work. The database crate answers; the health route asks.

use std::future::Future;
use std::pin::Pin;

/// An answer that arrives later, from behind a trait object.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Why the service can't work.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the store doesn't answer: {0}")]
pub struct Unavailable(pub String);

/// Something the service can't work without.
pub trait HealthCheck: Send + Sync {
    /// Succeeds when it answers now.
    fn check(&self) -> Later<'_, Result<(), Unavailable>>;
}
