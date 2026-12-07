//! Committed host buffers kept to be used again (`LARP_RESOURCE_POOL`, off by default).
//!
//! A buffer object's copy in the card's memory (`crate::shadow`'s uploaded copies) was a
//! committed buffer made when the object was first used and released when its copy was let
//! go: some 150–400 a half minute in the spawn house, 2–5 ms each on the title's threads
//! (the churn line, `crate::made::churn_line`). NVIDIA's driver is slow at making and
//! destroying committed objects (RPCS3 gained 10–37 % there by keeping render targets).
//! With the switch on, such a buffer let go waits here by its exact length, and a later
//! copy of the same length takes it instead of having one made.
//!
//! - Used again only once every submission running when it was let go has finished (the
//!   rule of `crate::host::retire`), whatever else may have still named it.
//! - The same length: the first upload of the new copy writes all of `[0, len)`, and the
//!   tail to 64 KiB was never written by either, so it is zero as a new buffer's.
//!   Buffers decay to the common state when their lists finish, as a new one starts.
//! - At most [`MOST`] bytes wait; one waiting [`IDLE`] unused is released; all are
//!   released once the switch is off.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

/// Taken from the pool [0], made because the pool had none [1], waiting in it [2], their
/// bytes [3].
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

const IDLE: Duration = Duration::from_secs(5);
const MOST: u64 = 64 << 20;

struct Waiting {
    buffer: ID3D12Resource,
    /// Submissions started when it was let go: usable once as many have finished.
    started: u64,
    since: Instant,
}

/// By length: oldest first.
static POOL: Mutex<Option<HashMap<u64, Vec<Waiting>>>> = Mutex::new(None);

/// Taken and made since the last call, and waiting now.
pub(crate) fn counts() -> [u64; 3] {
    [COUNTS[0].swap(0, Relaxed), COUNTS[1].swap(0, Relaxed), COUNTS[2].load(Relaxed)]
}

fn on() -> bool {
    crate::live::RESOURCE_POOL.on()
}

/// A card buffer made for a copy of exactly `len` bytes (its size `len` on 64 KiB), let go
/// after its submissions, or `None` (counted as made: the caller makes one).
pub(crate) fn take(len: u64) -> Option<ID3D12Resource> {
    if !on() {
        drain();
        return None;
    }
    let (_, finished) = crate::host::submissions();
    let mut gone = Vec::new();
    let taken = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        let pool = pool.get_or_insert_with(HashMap::new);
        let taken = pool.get_mut(&len).and_then(|list| {
            let i = list.iter().position(|w| w.started <= finished)?;
            Some(list.remove(i).buffer)
        });
        if taken.is_some() {
            COUNTS[2].fetch_sub(1, Relaxed);
            COUNTS[3].fetch_sub(bytes(len), Relaxed);
        }
        trim(pool, &mut gone);
        taken
    };
    // Released with the lock let go (a driver call each).
    drop(gone);
    COUNTS[if taken.is_some() { 0 } else { 1 }].fetch_add(1, Relaxed);
    taken
}

/// `buffer`, made for a copy of exactly `len` bytes, whose copy was let go: kept to be taken again if the switch is on
/// and there is room, else released here.
pub(crate) fn give(len: u64, buffer: ID3D12Resource) {
    if !on() {
        drain();
        return;
    }
    let mut gone = Vec::new();
    let refused = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        let pool = pool.get_or_insert_with(HashMap::new);
        trim(pool, &mut gone);
        if COUNTS[3].load(Relaxed) + bytes(len) > MOST {
            Some(buffer)
        } else {
            let (started, _) = crate::host::submissions();
            pool.entry(len).or_default().push(Waiting { buffer, started, since: Instant::now() });
            COUNTS[2].fetch_add(1, Relaxed);
            COUNTS[3].fetch_add(bytes(len), Relaxed);
            None
        }
    };
    drop(refused);
    drop(gone);
}

/// Takes out of `pool` into `gone` what has waited [`IDLE`].
fn trim(pool: &mut HashMap<u64, Vec<Waiting>>, gone: &mut Vec<ID3D12Resource>) {
    let now = Instant::now();
    for (&len, list) in pool.iter_mut() {
        while list.first().is_some_and(|w| now - w.since >= IDLE) {
            gone.push(list.remove(0).buffer);
            COUNTS[2].fetch_sub(1, Relaxed);
            COUNTS[3].fetch_sub(bytes(len), Relaxed);
        }
    }
    pool.retain(|_, list| !list.is_empty());
}

/// A buffer's bytes for a copy of `len`.
fn bytes(len: u64) -> u64 {
    len.next_multiple_of(1 << 16)
}

/// Releases all that waits (the switch is off).
fn drain() {
    if COUNTS[2].load(Relaxed) == 0 {
        return;
    }
    let all = POOL.lock().unwrap_or_else(|e| e.into_inner()).take();
    COUNTS[2].store(0, Relaxed);
    COUNTS[3].store(0, Relaxed);
    drop(all);
}
