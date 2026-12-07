//! The title's presents on one clock, for tools in other crates (the stall
//! sampler of `larp-loader`): a count and the time of the latest.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

static START: OnceLock<std::time::Instant> = OnceLock::new();
static COUNT: AtomicU64 = AtomicU64::new(0);
static LAST_US: AtomicU64 = AtomicU64::new(0);

/// Microseconds on the shared clock (from its first use).
pub fn now_us() -> u64 {
    START.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64
}

/// The title presented a frame now.
pub fn presented() {
    LAST_US.store(now_us(), Ordering::Release);
    COUNT.fetch_add(1, Ordering::AcqRel);
}

/// The presents so far and the time of the latest ([`now_us`]).
pub fn latest() -> (u64, u64) {
    let count = COUNT.load(Ordering::Acquire);
    (count, LAST_US.load(Ordering::Acquire))
}
