//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
#![allow(non_snake_case)]

use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image().and_then(|base| caller.checked_sub(base)).unwrap_or(0);
    let poll = poll_sleep_us().filter(|_| matches!(ms, 1 | 2));
    larp_gpu::framewaits::title_sleep(place, ms, || match poll {
        // A short poll's sleep (the render thread's wait at a frame's end):
        // a high-resolution sleep of `LARP_POLL_SLEEP_US`, so the title
        // looks again sooner than the 1 ms timer's 2-3 ms. Off by default.
        Some(us) => std::thread::sleep(std::time::Duration::from_micros(us)),
        // SAFETY: plain wait.
        None => unsafe { windows_sys::Win32::System::Threading::Sleep(ms) },
    });
}

/// `LARP_POLL_SLEEP_US`: microseconds a `Sleep(1)` or `Sleep(2)` of the title
/// sleeps instead (50 to 2000); unset, the title's own.
fn poll_sleep_us() -> Option<u64> {
    static US: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *US.get_or_init(|| {
        let us = std::env::var("LARP_POLL_SLEEP_US").ok()?.trim().parse::<u64>().ok()?.clamp(50, 2000);
        tracing::info!(us, "waits: the title's Sleep(1) and Sleep(2) sleep {us} us (LARP_POLL_SLEEP_US)");
        Some(us)
    })
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: vec![hle_export!(Sleep)],
    }
}
