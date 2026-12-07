//! Host objects made, counted by who asked: one line beside the frame line,
//! in every build.
//!
//! On Microsoft's runtime a committed buffer, a heap, a command allocator
//! or a command list made on its own is an allocation of the graphics
//! kernel's: mapped into the card's address space when made and taken out
//! when freed, each with paging work on the card, and NVIDIA's driver then
//! has every queue of the device wait on one fence at a later submission
//! (kernel traces of two runs: 230 allocations a second, 580
//! paging operations, each queue told to wait eight times a frame). Under
//! vkd3d-proton they are pieces of larger Vulkan allocations and cost
//! nothing there. So what a frame makes is said by its maker, to be kept
//! and used again instead.

use std::collections::HashMap;
use std::panic::Location;
use std::sync::Mutex;

type Site = (&'static str, &'static Location<'static>);

static MADE: Mutex<Option<HashMap<Site, (u64, u64)>>> = Mutex::new(None);

/// One host object of kind `what`, `bytes` long, was made for the caller of
/// the function this is called in (which is `#[track_caller]`).
#[track_caller]
pub(crate) fn at(what: &'static str, bytes: u64) {
    at_site((what, Location::caller()), bytes);
}

fn at_site(site: Site, bytes: u64) {
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let entry = made.get_or_insert_with(HashMap::new).entry(site).or_default();
    entry.0 += 1;
    entry.1 += bytes;
}

/// What the makings timed by [`timed`] cost since the last line, by site: count, bytes,
/// microseconds on the maker's thread. Said at info every 30 s ([`churn_line`]), in every
/// build: the driver's creations of committed objects are slow on NVIDIA's (RPCS3 gained
/// 10–37 % there by keeping render targets instead of making them again).
static TIMED: Mutex<Option<HashMap<Site, [u64; 3]>>> = Mutex::new(None);
/// Objects let go after their submissions ([`crate::host`]'s `bury`) on the thread that
/// buried them: count, microseconds; and the most microseconds one bury took.
static BURIED: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];
static CHURN_SAID: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// A making of kind `what`, `bytes` long, timed from now to the drop of what this returns,
/// and counted as [`at`].
pub(crate) struct Timed {
    site: Site,
    bytes: u64,
    began: std::time::Instant,
}

#[track_caller]
pub(crate) fn timed(what: &'static str, bytes: u64) -> Timed {
    let site = (what, Location::caller());
    at_site(site, bytes);
    Timed { site, bytes, began: std::time::Instant::now() }
}

impl Drop for Timed {
    fn drop(&mut self) {
        let us = self.began.elapsed().as_micros() as u64;
        let mut timed = TIMED.lock().unwrap_or_else(|e| e.into_inner());
        let entry = timed.get_or_insert_with(HashMap::new).entry(self.site).or_default();
        entry[0] += 1;
        entry[1] += self.bytes;
        entry[2] += us;
    }
}

/// `n` objects let go in one bury, which took `took`.
pub(crate) fn buried(n: usize, took: std::time::Duration) {
    use std::sync::atomic::Ordering::Relaxed;
    let us = took.as_micros() as u64;
    BURIED[0].fetch_add(n as u64, Relaxed);
    BURIED[1].fetch_add(us, Relaxed);
    BURIED[2].fetch_max(us, Relaxed);
}

/// Every 30 s: what the timed makings and the buries cost since the last line.
pub(crate) fn churn_line() {
    use std::sync::atomic::Ordering::Relaxed;
    {
        let mut said = CHURN_SAID.lock().unwrap_or_else(|e| e.into_inner());
        let now = std::time::Instant::now();
        match *said {
            None => {
                *said = Some(now);
                return;
            }
            Some(t) if now - t < std::time::Duration::from_secs(30) => return,
            _ => *said = Some(now),
        }
    }
    let timed = TIMED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    let mut sites: Vec<(Site, [u64; 3])> = timed.into_iter().collect();
    sites.sort_by_key(|&(_, [_, _, us])| std::cmp::Reverse(us));
    let n: u64 = sites.iter().map(|s| s.1[0]).sum();
    let us: u64 = sites.iter().map(|s| s.1[2]).sum();
    let short = |l: &Location| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or("?"), l.line());
    let most: Vec<String> = sites
        .iter()
        .take(8)
        .map(|((what, at), [n, b, us])| {
            format!("{what} at {} {n} in {:.1} ms ({:.0} KiB each)", short(at), *us as f64 / 1e3, *b as f64 / (*n).max(1) as f64 / 1024.0)
        })
        .collect();
    let buried = [0, 1, 2].map(|i| BURIED[i].swap(0, Relaxed));
    let [hits, misses, kept] = crate::respool::counts();
    tracing::info!(
        "host objects made and let go (LARP_RESOURCE_POOL {}), since the last line: made {n} in {:.1} ms; let go after their \
         submissions {} in {:.1} ms (longest bury {:.1} ms); pool: {hits} taken from it, {misses} made, {kept} waiting\n  most time: {}",
        if crate::live::RESOURCE_POOL.on() { "on" } else { "off" },
        us as f64 / 1e3,
        buried[0],
        buried[1] as f64 / 1e3,
        buried[2] as f64 / 1e3,
        if most.is_empty() { "none".to_owned() } else { most.join(", ") },
    );
}

/// Says what was made since the last line, per frame, most made first.
pub(crate) fn log(frames: f64) {
    churn_line();
    let made = MADE.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    let mut sites: Vec<(Site, (u64, u64))> = made.into_iter().collect();
    sites.sort_by_key(|&(_, (n, _))| std::cmp::Reverse(n));
    let all: u64 = sites.iter().map(|s| s.1.0).sum();
    let bytes: u64 = sites.iter().map(|s| s.1.1).sum();
    let short = |l: &Location| {
        let file = l.file().rsplit(['/', '\\']).next().unwrap_or("?").to_owned();
        format!("{file}:{}", l.line())
    };
    let said: Vec<String> = sites
        .iter()
        .take(16)
        .map(|((what, at), (n, b))| {
            format!("{what} at {} {:.2} ({:.0} KiB each)", short(at), *n as f64 / frames, *b as f64 / (*n).max(1) as f64 / 1024.0)
        })
        .collect();
    let [placed, given, lost, heaps, released] = crate::heaps::counts();
    tracing::debug!(
        "host objects made a frame: {:.1} ({:.2} MB) at {} places: {}; buffers placed in heaps of ours since the start: \
         {placed} ({given} given back, {lost} whose piece is lost), in {heaps} heaps ({released} released since the start)",
        all as f64 / frames,
        bytes as f64 / frames / 1e6,
        sites.len(),
        said.join(", ")
    );
}
