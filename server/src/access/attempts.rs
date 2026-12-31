//! Limits on attempts: how many times something may be tried, and blocks that last longer every time.
use crate::error::{AppError, Outcome};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Counts failed attempts per key within a time window. On sign-in keys every block lasts longer than the one before.
#[derive(Default)]
pub struct Limits(Mutex<HashMap<String, Tally>>);
struct Tally {
    attempts: u32,
    from: Instant,
    stopped_until: Option<Instant>,
    blocks: usize,
}
/// Refused: how long is left, and whether the block starts with this very attempt.
#[derive(Debug, PartialEq)]
pub struct Stopped {
    pub wait: Duration,
    pub new: bool,
}

const WINDOW: Duration = Duration::from_secs(15 * 60);
const HOUR: Duration = Duration::from_secs(3600);
/// How long the first, second, third and every later block lasts.
const BLOCKS: [Duration; 4] = [WINDOW, HOUR, Duration::from_secs(6 * 3600), Duration::from_secs(24 * 3600)];
/// After this long without reaching the limit again, blocks start over from the shortest.
const MEMORY: Duration = Duration::from_secs(48 * 3600);

/// `None`: the key only limits how often something is done, so it never gets longer blocks.
fn block_duration(key: &str, already_had: usize) -> Option<Duration> {
    let d = BLOCKS[already_had.min(BLOCKS.len() - 1)];
    match key.split(':').next()? {
        // Tied to the attacker's address: it can last.
        "ip" | "ui" => Some(d),
        // Tied to the account alone: anyone can trigger it, so it must not keep the owner out for a day.
        "u" | "codice" | "pw" => Some(d.min(HOUR)),
        _ => None,
    }
}
pub fn waiting_text(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60).max(2);
    if minutes <= 120 {
        tr!("Troppi tentativi falliti. Riprova fra {0} minuti.", minutes)
    } else {
        tr!("Troppi tentativi falliti. Riprova fra {0} ore.", minutes.div_ceil(60))
    }
}

impl Limits {
    /// Counts the attempt BEFORE verifying it: a thousand simultaneous requests must not all get through
    /// while the first is still computing. If a key is at its maximum nothing is counted.
    pub fn attempt(&self, keys: &[(&str, u32)]) -> Outcome<()> {
        self.count(keys, Instant::now()).map_err(|f| AppError::Code(429, waiting_text(f.wait)))
    }

    pub fn count(&self, keys: &[(&str, u32)], now: Instant) -> Result<(), Stopped> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 20_000 {
            m.retain(|_, v| {
                v.stopped_until.is_some_and(|f| f > now) || now - v.from < if v.blocks > 0 { MEMORY } else { WINDOW }
            })
        }
        let mut stopped: Option<Stopped> = None;
        for (k, max) in keys {
            let Some(v) = m.get_mut(*k) else { continue };
            if v.stopped_until.is_none_or(|f| f <= now) {
                if now - v.from >= MEMORY {
                    v.blocks = 0
                }
                if v.stopped_until.take().is_some() || now - v.from >= WINDOW {
                    (v.attempts, v.from) = (0, now)
                }
                if v.attempts < *max {
                    continue;
                }
            }
            let new = v.stopped_until.is_none();
            let until = *v.stopped_until.get_or_insert_with(|| match block_duration(k, v.blocks) {
                Some(d) => {
                    v.blocks += 1;
                    now + d
                }
                None => v.from + WINDOW,
            });
            let wait = until - now;
            stopped = Some(match stopped {
                Some(f) => Stopped { wait: f.wait.max(wait), new: f.new || new },
                None => Stopped { wait, new },
            });
        }
        if let Some(f) = stopped {
            return Err(f);
        }
        for (k, _) in keys {
            m.entry(k.to_string())
                .or_insert(Tally { attempts: 0, from: now, stopped_until: None, blocks: 0 })
                .attempts += 1
        }
        Ok(())
    }
    pub fn failed(&self, k: &str) -> u32 {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(k).map_or(0, |v| v.attempts)
    }
    /// The attempt was right: it doesn't count.
    pub fn give_back(&self, keys: &[(&str, u32)]) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for (k, _) in keys {
            if let Some(v) = m.get_mut(*k) {
                v.attempts = v.attempts.saturating_sub(1);
                if v.attempts == 0 && v.blocks == 0 {
                    m.remove(*k);
                }
            }
        }
    }
    /// The right person got in: their earlier mistakes from this address are forgotten.
    pub fn forget(&self, key: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ever_longer_blocks() {
        let (l, start) = (Limits::default(), Instant::now());
        let minutes = |n: u64| start + Duration::from_secs(n * 60);
        let gets_wrong = |k: &str, when: u64| {
            for _ in 0..10 {
                l.count(&[(k, 10)], minutes(when)).unwrap()
            }
            l.count(&[(k, 10)], minutes(when)).unwrap_err()
        };
        // 15 minutes, 1 hour, 6 hours, then a day each time.
        let mut when = 0;
        for expected in [15, 60, 360, 1440, 1440] {
            assert_eq!(gets_wrong("ui:a", when), Stopped { wait: Duration::from_secs(expected * 60), new: true });
            // Insisting during the block neither gets through nor makes it longer, and doesn't alert again.
            assert_eq!(
                l.count(&[("ui:a", 10)], minutes(when + expected - 1)).unwrap_err(),
                Stopped { wait: Duration::from_secs(60), new: false }
            );
            when += expected;
        }
        // After two quiet days it starts over.
        assert_eq!(gets_wrong("ui:a", when + 48 * 60).wait, WINDOW);
        // What anyone can trigger against an account stops at an hour; plain rate limits never get longer.
        for (k, last) in [("u:a", 60), ("codice:a", 60), ("mcp:a", 15)] {
            let mut q = 0;
            for _ in 0..4 {
                q += gets_wrong(k, q).wait.as_secs() / 60
            }
            assert_eq!(gets_wrong(k, q).wait.as_secs() / 60, last, "{k}");
        }
    }
    #[test]
    fn who_signs_in_is_not_kept_marked() {
        let l = Limits::default();
        for _ in 0..9 {
            l.attempt(&[("ui:a", 10)]).unwrap()
        }
        l.forget("ui:a");
        for _ in 0..10 {
            l.attempt(&[("ui:a", 10)]).unwrap()
        }
        assert!(l.attempt(&[("ui:a", 10)]).unwrap_err().to_string().contains("15 minuti"));
        // A right attempt gives its place back, even as the tenth.
        for _ in 0..30 {
            l.attempt(&[("ui:b", 1)]).unwrap();
            l.give_back(&[("ui:b", 1)])
        }
        assert!(waiting_text(Duration::from_secs(5 * 3600 + 60)).contains("6 ore"));
    }
}
