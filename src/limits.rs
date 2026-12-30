//! Slowing down guesses and floods. Kept in memory: a restart forgets them,
//! which costs little.

use std::collections::HashMap;

use parking_lot::Mutex;

use crate::store::{Clock, HOUR};

/// How many callers are remembered, so that strangers cannot fill the memory.
const MOST: usize = 10_000;

/// A map that forgets what was used longest ago.
struct Recent<V> {
    entries: HashMap<String, (V, u64)>,
    /// Counts up with each use.
    uses: u64,
}

impl<V> Recent<V> {
    fn new() -> Recent<V> {
        Recent {
            entries: HashMap::new(),
            uses: 0,
        }
    }

    fn get(&mut self, key: &str) -> Option<&mut V> {
        self.uses += 1;
        let (value, used) = self.entries.get_mut(key)?;
        *used = self.uses;
        Some(value)
    }

    fn put(&mut self, key: &str, value: V) {
        self.uses += 1;
        self.entries.insert(key.to_string(), (value, self.uses));
        if self.entries.len() > MOST {
            // A tenth at a time, so that a flood does not look through all of
            // them for each caller.
            let mut used: Vec<u64> = self.entries.values().map(|(_, used)| *used).collect();
            let (_, oldest_kept, _) = used.select_nth_unstable(MOST / 10);
            let oldest_kept = *oldest_kept;
            self.entries.retain(|_, (_, used)| *used >= oldest_kept);
        }
    }

    fn remove(&mut self, key: &str) {
        self.entries.remove(key);
    }
}

/// Wrong guesses wait as they do for a phone PIN: five are free, then 30
/// seconds, doubling, up to an hour.
pub struct Guesses {
    now: Clock,
    wrong: Mutex<Recent<Wrong>>,
}

struct Wrong {
    count: u32,
    until: i64,
}

impl Guesses {
    pub fn new(now: Clock) -> Guesses {
        Guesses {
            now,
            wrong: Mutex::new(Recent::new()),
        }
    }

    /// How long `key` must wait before the next try, or 0.
    pub fn wait(&self, key: &str) -> i64 {
        let until = self.wrong.lock().get(key).map_or(0, |wrong| wrong.until);
        (until - (self.now)()).max(0)
    }

    pub fn failed(&self, key: &str) {
        let mut wrong = self.wrong.lock();
        let count = wrong.get(key).map_or(0, |wrong| wrong.count) + 1;
        let until = (self.now)() + wait_after(count);
        wrong.put(key, Wrong { count, until });
    }

    pub fn worked(&self, key: &str) {
        self.wrong.lock().remove(key);
    }
}

fn wait_after(wrong: u32) -> i64 {
    match wrong {
        0..5 => 0,
        5..12 => (30_000 << (wrong - 5)).min(HOUR),
        _ => HOUR,
    }
}

/// At most so many in each stretch of time.
pub struct Rate {
    most: u32,
    per: i64,
    now: Clock,
    windows: Mutex<Recent<Window>>,
}

struct Window {
    start: i64,
    count: u32,
}

impl Rate {
    pub fn new(most: u32, per: i64, now: Clock) -> Rate {
        Rate {
            most,
            per,
            now,
            windows: Mutex::new(Recent::new()),
        }
    }

    pub fn allows(&self, key: &str) -> bool {
        let now = (self.now)();
        let mut windows = self.windows.lock();
        if let Some(window) = windows.get(key)
            && now - window.start < self.per
        {
            window.count = window.count.saturating_add(1);
            return window.count <= self.most;
        }
        windows.put(
            key,
            Window {
                start: now,
                count: 1,
            },
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;

    fn clock() -> (Arc<AtomicI64>, Clock) {
        let time = Arc::new(AtomicI64::new(1_000_000));
        let read = time.clone();
        (time, Arc::new(move || read.load(Ordering::Relaxed)))
    }

    #[test]
    fn guesses_wait_longer_and_longer() {
        let (time, now) = clock();
        let guesses = Guesses::new(now);
        for _ in 0..4 {
            guesses.failed("a");
            assert_eq!(guesses.wait("a"), 0);
        }
        guesses.failed("a");
        assert_eq!(guesses.wait("a"), 30_000);
        assert_eq!(guesses.wait("b"), 0);
        time.fetch_add(30_000, Ordering::Relaxed);
        assert_eq!(guesses.wait("a"), 0);
        guesses.failed("a");
        assert_eq!(guesses.wait("a"), 60_000);
        for _ in 0..20 {
            guesses.failed("a");
        }
        assert_eq!(guesses.wait("a"), HOUR);
        guesses.worked("a");
        assert_eq!(guesses.wait("a"), 0);
    }

    #[test]
    fn a_rate_starts_over_when_its_time_is_up() {
        let (time, now) = clock();
        let rate = Rate::new(2, 1000, now);
        assert_eq!([(); 3].map(|()| rate.allows("a")), [true, true, false]);
        assert!(rate.allows("b"));
        time.fetch_add(1000, Ordering::Relaxed);
        assert!(rate.allows("a"));
    }

    #[test]
    fn strangers_cannot_fill_the_memory() {
        let mut recent = Recent::new();
        recent.put("known", 0);
        for i in 0..3 * MOST {
            recent.put(&i.to_string(), i);
            recent.get("known");
        }
        assert!(recent.entries.len() <= MOST);
        assert!(recent.get("known").is_some(), "what is used stays");
    }
}
