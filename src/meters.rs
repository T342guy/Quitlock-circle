//! What the server counts and times, for the Server page. Names are fixed
//! text, never made from a person or a phone.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

pub static SYNCS: Counter = Counter::new("Syncs answered");
pub static SYNC_TIME: Timer = Timer::new("Time to answer a sync");
pub static PHONE_REFUSED: Counter = Counter::new("Messages from phones refused");
pub static BAD_SIGNATURES: Counter =
    Counter::new("Messages or approvals with a signature that did not verify");
pub static SIGN_INS: Counter = Counter::new("Sign-ins that worked");
pub static SIGN_INS_FAILED: Counter = Counter::new("Sign-ins with a wrong name or password");
pub static APPROVALS: Counter = Counter::new("Changes signed by leaders");
pub static FAILURES: Counter = Counter::new("Requests that ended in an error");

pub struct Counter {
    what: &'static str,
    count: AtomicU64,
}

impl Counter {
    const fn new(what: &'static str) -> Counter {
        Counter {
            what,
            count: AtomicU64::new(0),
        }
    }

    pub fn add(&self) {
        self.count.fetch_add(1, Relaxed);
    }
}

pub struct Timer {
    what: &'static str,
    count: AtomicU64,
    total_us: AtomicU64,
    longest_us: AtomicU64,
}

impl Timer {
    const fn new(what: &'static str) -> Timer {
        Timer {
            what,
            count: AtomicU64::new(0),
            total_us: AtomicU64::new(0),
            longest_us: AtomicU64::new(0),
        }
    }

    pub fn time<T>(&self, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = work();
        let took = start.elapsed().as_micros() as u64;
        self.count.fetch_add(1, Relaxed);
        self.total_us.fetch_add(took, Relaxed);
        self.longest_us.fetch_max(took, Relaxed);
        result
    }
}

/// What has been counted since the server started, a line each.
pub fn snapshot() -> Vec<String> {
    let counters = [
        &SYNCS,
        &PHONE_REFUSED,
        &BAD_SIGNATURES,
        &SIGN_INS,
        &SIGN_INS_FAILED,
        &APPROVALS,
        &FAILURES,
    ];
    let mut lines: Vec<String> = counters
        .iter()
        .map(|counter| (counter.what, counter.count.load(Relaxed)))
        .filter(|(_, count)| *count > 0)
        .map(|(what, count)| format!("{what}: {count}"))
        .collect();
    let total = SYNC_TIME.total_us.load(Relaxed);
    if let Some(average) = total.checked_div(SYNC_TIME.count.load(Relaxed)) {
        let ms = |us: u64| us as f64 / 1000.0;
        let average = ms(average);
        let longest = ms(SYNC_TIME.longest_us.load(Relaxed));
        lines.push(format!(
            "{}: {average:.1} ms on average, {longest:.1} ms at most",
            SYNC_TIME.what
        ));
    }
    lines
}
