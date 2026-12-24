/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:14.241884
+ Revised: 	2026/12/24 15:27:14.241884
*/

//! What happens without anybody asking: preorders close at their deadline, and pushes go out. It sleeps until the next
//! thing is due (`selkar_backend_notifications::wait`), and PostgreSQL wakes it when a change brings something new.

use std::sync::Arc;
use std::time::Duration;

use selkar_backend_accounts::{Clock, StoreError};
use selkar_backend_database::Database;
use selkar_backend_notifications::{Push, PushError, PushSender, PushStore, Pushes, wait};
use tokio::task::JoinSet;

const LOG: &str = "selkar_backend::worker";
/// Pushes sent at the same time.
const AT_ONCE: usize = 8;
/// After the database failed.
const PAUSE: Duration = Duration::from_secs(10);

/// The worker. Without a sender, pushes are left alone and end by their age.
#[derive(Clone)]
pub struct Worker {
    /// The database.
    pub database: Database,
    /// Sends the pushes, if there is one.
    pub sender: Option<Arc<dyn PushSender>>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

impl Worker {
    /// Works until it is dropped.
    pub async fn run(self) {
        loop {
            if let Err(error) = self.work().await {
                tracing::error!(target: LOG, %error, "the worker stopped for a moment");
                tokio::time::sleep(PAUSE).await;
            }
        }
    }

    async fn work(&self) -> Result<(), StoreError> {
        let mut wakes = self.database.wakes().await?;
        loop {
            self.round().await?;
            let now = self.clock.now();
            let pushes = if self.sender.is_some() { Pushes::On } else { Pushes::Off };
            let sleep = wait(self.database.next_due(now, pushes).await?, now);
            tokio::select! {
                woken = wakes.next() => woken?,
                () = tokio::time::sleep(sleep.unsigned_abs()) => {}
            }
        }
    }

    /// Does everything that is due now.
    pub async fn round(&self) -> Result<(), StoreError> {
        self.database.close_ended(self.clock.now()).await?;
        let Some(sender) = &self.sender else { return Ok(()) };
        loop {
            let due = self.database.due_pushes(self.clock.now()).await?;
            if due.is_empty() {
                return Ok(());
            }
            for (push, sent) in send_all(sender, due).await {
                match &sent {
                    Ok(()) => tracing::info!(target: LOG, push = push.id, kind = push.kind.as_str(), "push sent"),
                    Err(error) => tracing::warn!(target: LOG, push = push.id, %error, "push not sent"),
                }
                self.database.push_done(&push, sent, self.clock.now()).await?;
            }
        }
    }
}

/// Sends them, a few at a time, and says what came of each.
async fn send_all(sender: &Arc<dyn PushSender>, due: Vec<Push>) -> Vec<(Push, Result<(), PushError>)> {
    let (mut sending, mut done) = (JoinSet::new(), Vec::with_capacity(due.len()));
    for push in due {
        if sending.len() >= AT_ONCE {
            done.extend(sending.join_next().await.and_then(Result::ok));
        }
        let sender = sender.clone();
        sending.spawn(async move {
            let sent = sender.send(&push).await;
            (push, sent)
        });
    }
    done.extend(sending.join_all().await);
    done
}
