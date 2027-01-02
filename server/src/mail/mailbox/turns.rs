//! Turns for the work nobody is waiting for: the lists kept ready are read a few mailboxes at a time, with a breath in between.
//! All together they'd ask for the whole processor at once, and small rented servers are slowed down when they do.
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{Instant, sleep},
};

/// After each mailbox its turn rests for as long as the mailbox took, within these limits.
const SHORTEST_REST: Duration = Duration::from_millis(100);
const LONGEST_REST: Duration = Duration::from_secs(2);
/// How long a single round of turns may last, and how many rounds a list is waited for at most.
const ROUND_LIMIT: Duration = Duration::from_secs(60);
const MAX_ROUNDS: usize = 10;

/// One for the whole server: two users' lists share the same turns.
#[derive(Clone)]
pub struct Turns {
    at_once: usize,
    free: Arc<Semaphore>,
}
/// Held while a mailbox is being read. Once dropped it goes to the next one, after the rest.
pub(super) struct Turn {
    permit: Option<OwnedSemaphorePermit>,
    from: Instant,
}

impl Turns {
    /// `at_once`: how many mailboxes together; 0: all of them, without turns.
    pub fn new(at_once: usize) -> Self {
        Turns { at_once, free: Arc::new(Semaphore::new(at_once)) }
    }
    /// Few mailboxes don't need turns: for them nothing changes.
    pub(super) fn needed(&self, mailboxes: usize) -> bool {
        self.at_once > 0 && mailboxes > self.at_once
    }
    pub(super) async fn take(&self) -> Turn {
        let permit = self.free.clone().acquire_owned().await.ok();
        Turn { permit, from: Instant::now() }
    }
    /// How long to wait for a list of so many mailboxes before giving up.
    pub(super) fn time_limit(&self, mailboxes: usize) -> Duration {
        let rounds = if self.needed(mailboxes) { mailboxes.div_ceil(self.at_once).min(MAX_ROUNDS) } else { 1 };
        ROUND_LIMIT * rounds as u32
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        let Some(permit) = self.permit.take() else { return };
        let rest = self.from.elapsed().clamp(SHORTEST_REST, LONGEST_REST);
        // Whoever read the mailbox doesn't wait for the rest. While the server stops there's nobody left to rest for.
        if let Ok(now) = tokio::runtime::Handle::try_current() {
            now.spawn(async move {
                sleep(rest).await;
                drop(permit)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    #[test]
    fn few_mailboxes_go_together() {
        let t = Turns::new(4);
        assert!(!t.needed(1) && !t.needed(4) && t.needed(5));
        // 0 turns them off, however many there are.
        assert!(!Turns::new(0).needed(50));
    }
    #[test]
    fn a_long_list_has_more_time() {
        let t = Turns::new(4);
        for (mailboxes, minutes) in [(0, 1), (1, 1), (4, 1), (5, 2), (8, 2), (9, 3), (1000, 10)] {
            assert_eq!(t.time_limit(mailboxes), Duration::from_secs(60 * minutes), "{mailboxes}")
        }
        assert_eq!(Turns::new(0).time_limit(50), Duration::from_secs(60));
    }
    #[tokio::test]
    async fn never_more_than_allowed_and_everyone_gets_a_turn() {
        let (turns, now, most) = (Turns::new(3), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let jobs = (0..9).map(|_| {
            let (turns, now, most) = (turns.clone(), now.clone(), most.clone());
            tokio::spawn(async move {
                let _turn = turns.take().await;
                most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                sleep(Duration::from_millis(5)).await;
                now.fetch_sub(1, SeqCst);
            })
        });
        for r in futures::future::join_all(jobs).await {
            r.unwrap()
        }
        assert_eq!((most.load(SeqCst), now.load(SeqCst)), (3, 0));
    }
    #[tokio::test]
    async fn a_breath_between_one_and_the_next() {
        let turns = Turns::new(1);
        drop(turns.take().await);
        let from = Instant::now();
        let _second = turns.take().await;
        assert!(from.elapsed() >= SHORTEST_REST);
    }
    #[tokio::test]
    async fn a_reading_that_breaks_gives_its_turn_back() {
        let turns = Turns::new(1);
        let broken = turns.clone();
        let r = tokio::spawn(async move {
            let _turn = broken.take().await;
            panic!("prova")
        })
        .await;
        assert!(r.is_err());
        assert!(tokio::time::timeout(Duration::from_secs(5), turns.take()).await.is_ok());
    }
}
