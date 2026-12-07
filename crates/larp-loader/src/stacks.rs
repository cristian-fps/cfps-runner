//! Where every thread is: `LARP_STACKS=<seconds>[,<seconds>...]` prints
//! each thread's unwound stack as `module+rva` that many seconds after
//! [`dump_stacks_on_schedule`], to find what a title waits on.

use std::ffi::c_void;

use windows_sys::Wdk::System::Threading::{
    NtQueryInformationThread, ThreadBasicInformation, ThreadQuerySetWin32StartAddress,
};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::System::Diagnostics::Debug::{
    CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, ReadProcessMemory,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetThreadDescription, OpenThread, ResumeThread,
    SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::{MAX_FRAMES, locate, unwind_copy};

/// The most of a stack copied for a walk ([`frames_of`]), and the zeros after.
const COPY_BYTES: usize = 512 << 10;
const COPY_SLACK: usize = 64 << 10;

thread_local! {
    /// A walking thread's copy of the stack it walks, made before any suspend.
    static COPY: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0; COPY_BYTES + COPY_SLACK]);
}

/// Reads `LARP_STACKS` and, if set, starts a thread that prints every
/// thread's stack at each listed time (seconds from now).
pub fn dump_stacks_on_schedule() {
    let Ok(list) = std::env::var("LARP_STACKS") else {
        return;
    };
    let mut times: Vec<f64> = list
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    times.sort_by(f64::total_cmp);
    let start = std::time::Instant::now();
    std::thread::spawn(move || {
        for t in times {
            let at = std::time::Duration::from_secs_f64(t.max(0.0));
            std::thread::sleep(at.saturating_sub(start.elapsed()));
            dump_stacks();
        }
    });
}

/// `THREAD_BASIC_INFORMATION` (ntddk).
#[repr(C)]
struct BasicInfo {
    exit_status: i32,
    teb: *const usize,
    client_id: [usize; 2],
    affinity: usize,
    priority: i32,
    base_priority: i32,
}

/// `GetThreadContext` wants a 16-byte aligned context.
#[repr(C, align(16))]
struct Aligned(CONTEXT);

/// Prints every other thread's stack to stderr. Each thread is suspended
/// only while its context is read and unwound into a buffer allocated
/// beforehand (it may hold the heap lock).
pub fn dump_stacks() {
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) = unsafe {
        (
            GetCurrentThreadId(),
            GetCurrentProcessId(),
            CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0),
        )
    };
    if snapshot == INVALID_HANDLE_VALUE {
        return;
    }
    let mut ids = Vec::new();
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    eprintln!("larp: stacks of {} threads", ids.len());
    for id in ids {
        // SAFETY: opens a thread of our own process.
        let thread = unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                0,
                id,
            )
        };
        if thread.is_null() {
            continue;
        }
        let (frames, (priority, base)) = frames_of(thread);
        eprintln!(
            "  thread {id} \"{}\" start {} priority {priority} (base {base})",
            name_of(thread),
            locate(start_of(thread))
        );
        for (i, pc) in frames.into_iter().enumerate() {
            eprintln!("    #{i:<2} {}", locate(pc as usize));
        }
        // SAFETY: we opened it.
        unsafe { CloseHandle(thread) };
    }
}

/// The thread's frames and its current and base scheduling priority (0-31).
fn frames_of(thread: HANDLE) -> (Vec<u64>, (i32, i32)) {
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    // The copy's buffer is made now, before the suspend below (a suspended
    // thread may hold the heap's lock).
    COPY.with(|_| ());
    let mut info: BasicInfo = BasicInfo {
        exit_status: 0,
        teb: std::ptr::null(),
        client_id: [0; 2],
        affinity: 0,
        priority: 0,
        base_priority: 0,
    };
    // SAFETY: writes `info`, whose layout and size are the system's.
    let status = unsafe {
        NtQueryInformationThread(
            thread,
            ThreadBasicInformation,
            (&raw mut info).cast(),
            size_of::<BasicInfo>() as u32,
            std::ptr::null_mut(),
        )
    };
    if status != 0 || info.teb.is_null() {
        return (frames, (0, 0));
    }
    let Some((high, low)) = stack_bounds(info.teb) else {
        return (frames, (0, 0));
    };
    // SAFETY: zeroed is a valid CONTEXT.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_FULL_AMD64;
    // The stack is copied while the thread is suspended and unwound after
    // the resume, in the copy (`unwind_copy`): unwinding the live stack can
    // read pages the thread never committed and fault. The read goes through
    // the kernel, which fails where memory is missing instead of faulting;
    // the buffer was made before the suspend.
    COPY.with(|copy| {
        let mut copy = copy.borrow_mut();
        let mut got = None;
        let _suspending = SUSPENDING.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: suspends, reads and resumes a thread that is not this one;
        // nothing between suspend and resume allocates or takes a lock the
        // thread could hold (`SUSPENDING` is taken before the suspend).
        unsafe {
            if SuspendThread(thread) == u32::MAX {
                return;
            }
            if GetThreadContext(thread, &mut context.0) != 0 {
                let rsp = context.0.Rsp as usize;
                let want = high.saturating_sub(rsp).min(COPY_BYTES);
                let mut read = 0usize;
                let ok = rsp >= low
                    && want > 0
                    && ReadProcessMemory(
                        GetCurrentProcess(),
                        rsp as *const c_void,
                        copy.as_mut_ptr().cast(),
                        want,
                        &mut read,
                    ) != 0;
                got = Some(if ok { want } else { read });
            }
            ResumeThread(thread);
        }
        if let Some(len) = got {
            copy[len..].fill(0);
            unwind_copy(context.0, &copy, len, &mut frames);
        }
    });
    (frames, (info.priority, info.base_priority))
}

fn start_of(thread: HANDLE) -> usize {
    let mut start = 0usize;
    // SAFETY: writes one pointer-sized start address.
    unsafe {
        NtQueryInformationThread(
            thread,
            ThreadQuerySetWin32StartAddress,
            (&raw mut start).cast(),
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        )
    };
    start
}

fn name_of(thread: HANDLE) -> String {
    let mut name = std::ptr::null_mut();
    // SAFETY: the system allocates the string; we free it with LocalFree.
    unsafe {
        if GetThreadDescription(thread, &mut name) < 0 || name.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|&i| *name.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, len));
        LocalFree(name.cast::<c_void>());
        text
    }
}

/// The most of a busy thread's stack a sample copies ([`cpu_sample_on_schedule`]).
const SAMPLE_BYTES: usize = 96 << 10;

/// `LARP_CPU_SAMPLE=<start s>,<seconds>[,<interval ms>]`: from `start` seconds on, for
/// `seconds`, every interval (2 ms) each thread whose cycle count moved since the last look is
/// suspended, its stack copied and unwound after the resume. At the end, to stderr: the busy
/// samples by thread, by leaf function (exclusive) and by every function on the stack
/// (inclusive, once a sample), named with dbghelp where the module has symbols.
/// Taken from just before a sampler suspends a thread until just after it resumes it, so that
/// two samplers (CPU, stalls, a dump) never suspend each other while each waits to resume.
static SUSPENDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A thread's stack base and limit, from its TEB's NT_TIB (+8 and +0x10), read through the
/// kernel: the thread may be ending, its TEB gone, and a missing page fails instead of faulting.
fn stack_bounds(teb: *const usize) -> Option<(usize, usize)> {
    let mut bounds = [0usize; 2];
    let mut read = 0usize;
    // SAFETY: the kernel reads the other thread's memory into `bounds`.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            teb.wrapping_add(1).cast(),
            bounds.as_mut_ptr().cast(),
            size_of::<[usize; 2]>(),
            &mut read,
        )
    } != 0;
    (ok && read == size_of::<[usize; 2]>()).then_some((bounds[0], bounds[1]))
}

/// The numbers of a `LARP_*_SAMPLE` variable: finite and not negative (others are dropped, and
/// the default is used in their place).
fn sample_numbers(spec: &str) -> Vec<Option<f64>> {
    spec.split(',').map(|t| t.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)).collect()
}

/// An interval of `ms` milliseconds, at least 0.5 ms.
fn interval_ms(ms: f64) -> std::time::Duration {
    std::time::Duration::from_micros((ms.max(0.5) * 1000.0) as u64)
}

pub fn cpu_sample_on_schedule() {
    let Ok(spec) = std::env::var("LARP_CPU_SAMPLE") else {
        return;
    };
    let v = sample_numbers(&spec);
    let n = |i: usize, default: f64| v.get(i).copied().flatten().unwrap_or(default);
    let (start, seconds) = (n(0, 120.0), n(1, 30.0));
    let every = interval_ms(n(2, 2.0));
    let began = std::time::Instant::now();
    let _ = std::thread::Builder::new().name("larp cpu sampler".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs_f64(start).saturating_sub(began.elapsed()));
        sample_for(std::time::Duration::from_secs_f64(seconds), every);
    });
}

fn thread_ids() -> Vec<u32> {
    // SAFETY: plain queries and a snapshot of this process's threads.
    let (me, process, snapshot) =
        unsafe { (GetCurrentThreadId(), GetCurrentProcessId(), CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)) };
    let mut ids = Vec::new();
    if snapshot == INVALID_HANDLE_VALUE {
        return ids;
    }
    // SAFETY: zeroed is a valid THREADENTRY32; its size is set before use.
    let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<THREADENTRY32>() as u32;
    // SAFETY: `snapshot` is open; `entry` is sized.
    let mut more = unsafe { Thread32First(snapshot, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process && entry.th32ThreadID != me {
            ids.push(entry.th32ThreadID);
        }
        // SAFETY: as above.
        more = unsafe { Thread32Next(snapshot, &mut entry) } != 0;
    }
    // SAFETY: we opened it.
    unsafe { CloseHandle(snapshot) };
    ids
}

/// The function start covering `pc` (its unwind entry), or `pc` where it has none.
fn function_of(pc: u64) -> u64 {
    function_and_image(pc).0
}

/// The function start covering `pc` and its image base (0 without an unwind entry).
fn function_and_image(pc: u64) -> (u64, u64) {
    let mut image = 0u64;
    // SAFETY: looks up the function table entry covering `pc`, if any.
    let entry = unsafe {
        windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry(pc, &mut image, std::ptr::null_mut())
    };
    if entry.is_null() {
        (pc, 0)
    } else {
        // SAFETY: a live runtime function entry.
        (image + u64::from(unsafe { (*entry).BeginAddress }), image)
    }
}

/// The system calls a thread blocks in: a sample stopped in one is not busy.
fn wait_stubs() -> Vec<u64> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    let mut stubs = Vec::new();
    for (dll, names) in [
        (
            &b"ntdll.dll\0"[..],
            &[
                &b"NtWaitForSingleObject\0"[..],
                b"NtWaitForMultipleObjects\0",
                b"NtWaitForAlertByThreadId\0",
                b"NtDelayExecution\0",
                b"NtRemoveIoCompletion\0",
                b"NtRemoveIoCompletionEx\0",
                b"NtWaitForWorkViaWorkerFactory\0",
                b"NtSignalAndWaitForSingleObject\0",
                b"NtYieldExecution\0",
                b"NtWaitForKeyedEvent\0",
                b"NtReplyWaitReceivePort\0",
                b"NtAlpcSendWaitReceivePort\0",
                b"NtWaitLowEventPair\0",
            ][..],
        ),
        (&b"win32u.dll\0"[..], &[&b"NtUserMsgWaitForMultipleObjectsEx\0"[..], b"NtUserGetMessage\0", b"NtUserWaitMessage\0"][..]),
    ] {
        // SAFETY: null-terminated names; a module already loaded or null.
        unsafe {
            let m = GetModuleHandleA(dll.as_ptr());
            if m.is_null() {
                continue;
            }
            for n in names {
                if let Some(f) = GetProcAddress(m, n.as_ptr()) {
                    stubs.push(f as usize as u64);
                }
            }
        }
    }
    stubs
}

fn sample_for(length: std::time::Duration, every: std::time::Duration) {
    use std::collections::HashMap;
    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
    struct T {
        handle: HANDLE,
        cycles: u64,
        name: String,
        busy: u64,
    }
    let mut threads: HashMap<u32, T> = HashMap::new();
    let mut leaf: HashMap<u64, u64> = HashMap::new();
    let mut inclusive: HashMap<u64, u64> = HashMap::new();
    // (leaf function, its nearest caller function in another module than the leaf's): who
    // calls into the driver or the system.
    let mut pairs: HashMap<(u64, u64), u64> = HashMap::new();
    let mut copy = vec![0u8; SAMPLE_BYTES + COPY_SLACK];
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    let mut samples = 0u64;
    let mut waiting = 0u64;
    let mut stacks: Vec<(u32, u32, Vec<u64>)> = Vec::new();
    let stubs = wait_stubs();
    let mut looks = 0u64;
    let began = std::time::Instant::now();
    let mut refreshed = began - std::time::Duration::from_secs(10);
    let since_epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    eprintln!("larp: cpu sampling for {:.0} s from unix time {:.3}", length.as_secs_f64(), since_epoch.as_secs_f64());
    tracing::info!("cpu sampling begins (LARP_CPU_SAMPLE), for {:.0} s", length.as_secs_f64());
    while began.elapsed() < length {
        if refreshed.elapsed().as_secs() >= 1 {
            refreshed = std::time::Instant::now();
            for id in thread_ids() {
                threads.entry(id).or_insert_with(|| {
                    // SAFETY: opens a thread of our own process.
                    let handle = unsafe {
                        OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id)
                    };
                    let mut cycles = 0;
                    // SAFETY: a thread handle or null (the call fails).
                    unsafe { QueryThreadCycleTime(handle, &mut cycles) };
                    T { handle, cycles, name: if handle.is_null() { String::new() } else { name_of(handle) }, busy: 0 }
                });
            }
        }
        looks += 1;
        for (&t_id, t) in threads.iter_mut() {
            if t.handle.is_null() {
                continue;
            }
            let mut cycles = 0;
            // SAFETY: an open thread handle.
            if unsafe { QueryThreadCycleTime(t.handle, &mut cycles) } == 0 || cycles == t.cycles {
                continue;
            }
            t.cycles = cycles;
            let mut info = BasicInfo { exit_status: 0, teb: std::ptr::null(), client_id: [0; 2], affinity: 0, priority: 0, base_priority: 0 };
            // SAFETY: writes `info`, whose layout and size are the system's.
            let status = unsafe {
                NtQueryInformationThread(t.handle, ThreadBasicInformation, (&raw mut info).cast(), size_of::<BasicInfo>() as u32, std::ptr::null_mut())
            };
            if status != 0 || info.teb.is_null() {
                continue;
            }
            let Some((high, low)) = stack_bounds(info.teb) else { continue };
            // SAFETY: zeroed is a valid CONTEXT.
            let mut context = Aligned(unsafe { std::mem::zeroed() });
            context.0.ContextFlags = CONTEXT_FULL_AMD64;
            let mut got = None;
            let suspending = SUSPENDING.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: as `frames_of`: nothing between suspend and resume allocates or locks.
            unsafe {
                if SuspendThread(t.handle) == u32::MAX {
                    continue;
                }
                if GetThreadContext(t.handle, &mut context.0) != 0 {
                    let rsp = context.0.Rsp as usize;
                    let want = high.saturating_sub(rsp).min(SAMPLE_BYTES);
                    let mut read = 0usize;
                    let ok = rsp >= low
                        && want > 0
                        && ReadProcessMemory(GetCurrentProcess(), rsp as *const c_void, copy.as_mut_ptr().cast(), want, &mut read) != 0;
                    got = Some(if ok { want } else { read });
                }
                ResumeThread(t.handle);
            }
            drop(suspending);
            let Some(len) = got else { continue };
            copy[len..].fill(0);
            frames.clear();
            unwind_copy(context.0, &copy, len, &mut frames);
            if frames.is_empty() {
                continue;
            }
            if stubs.iter().any(|&w| frames[0].wrapping_sub(w) < 0x20) {
                waiting += 1;
                // One blocked sample in four kept, its id marked (who waits on what).
                if waiting % 4 == 0 && stacks.len() < 600_000 {
                    stacks.push((t_id | 1 << 31, began.elapsed().as_millis() as u32, frames.iter().map(|&pc| function_of(pc)).collect()));
                }
                continue;
            }
            samples += 1;
            t.busy += 1;
            let fi: Vec<(u64, u64)> = frames.iter().map(|&pc| function_and_image(pc)).collect();
            let functions: Vec<u64> = fi.iter().map(|f| f.0).collect();
            if stacks.len() < 600_000 {
                stacks.push((t_id, began.elapsed().as_millis() as u32, functions.clone()));
            }
            *leaf.entry(functions[0]).or_insert(0) += 1;
            let mut seen = std::collections::HashSet::new();
            for &f in &functions {
                if seen.insert(f) {
                    *inclusive.entry(f).or_insert(0) += 1;
                }
            }
            let leaf_image = fi[0].1;
            if let Some(i) = fi.iter().position(|f| f.1 != leaf_image) {
                *pairs.entry((functions[0], functions[i])).or_insert(0) += 1;
            }
        }
        std::thread::sleep(every);
    }
    // Names, with dbghelp (not thread-safe: this thread only).
    // SAFETY: initialises dbghelp for this process, symbols loaded on demand.
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::{SymInitialize, SymSetOptions, SYMOPT_DEFERRED_LOADS, SYMOPT_UNDNAME};
        SymSetOptions(SYMOPT_DEFERRED_LOADS | SYMOPT_UNDNAME);
        SymInitialize(GetCurrentProcess(), std::ptr::null(), 1);
    }
    let name = |a: u64| -> String {
        use windows_sys::Win32::System::Diagnostics::Debug::{SymFromAddr, SYMBOL_INFO};
        let mut buf = vec![0u64; (size_of::<SYMBOL_INFO>() + 512) / 8 + 1];
        let info = buf.as_mut_ptr().cast::<SYMBOL_INFO>();
        let mut disp = 0u64;
        // SAFETY: a zeroed SYMBOL_INFO with room for a 511-byte name.
        let found = unsafe {
            (*info).SizeOfStruct = size_of::<SYMBOL_INFO>() as u32;
            (*info).MaxNameLen = 511;
            SymFromAddr(GetCurrentProcess(), a, &mut disp, info) != 0
        };
        let at = crate::crash::locate(a as usize);
        if found {
            // SAFETY: dbghelp wrote NameLen bytes of name.
            let n = unsafe { std::slice::from_raw_parts((*info).Name.as_ptr().cast::<u8>(), (*info).NameLen as usize) };
            let mut s = String::from_utf8_lossy(n).into_owned();
            if s.len() > 160 {
                s.truncate(160);
            }
            format!("{s} [{at}]")
        } else {
            at
        }
    };
    // Every busy sample's functions, leaf first, as module+rva: for a look offline.
    {
        let path = std::env::temp_dir().join(format!("larp-cpu-{}.txt", std::process::id()));
        let mut names: HashMap<u64, String> = HashMap::new();
        let mut out = String::new();
        for (id, ms, fs) in &stacks {
            if id >> 31 == 1 {
                out.push('B');
            }
            out.push_str(&(id & 0x7fff_ffff).to_string());
            out.push('@');
            out.push_str(&ms.to_string());
            for f in fs {
                out.push(';');
                let n = names.entry(*f).or_insert_with(|| crate::crash::locate(*f as usize));
                out.push_str(n);
            }
            out.push('\n');
        }
        match std::fs::write(&path, out) {
            Ok(()) => eprintln!("larp: cpu stacks written to {}", path.display()),
            Err(e) => eprintln!("larp: cpu stacks not written ({e})"),
        }
    }
    let pct = |n: u64| 100.0 * n as f64 / samples.max(1) as f64;
    eprintln!(
        "larp: cpu samples {samples} busy ({waiting} blocked, not counted) in {looks} looks over {:.1} s ({:.1} busy threads a look)",
        began.elapsed().as_secs_f64(),
        samples as f64 / looks.max(1) as f64
    );
    let mut ts: Vec<_> = threads.iter().filter(|(_, t)| t.busy > 0).collect();
    ts.sort_by(|a, b| b.1.busy.cmp(&a.1.busy));
    eprintln!("larp: cpu by thread:");
    for (id, t) in ts.iter().take(30) {
        eprintln!("  {:5.1}% ({:.2} of a core) thread {id} \"{}\"", pct(t.busy), t.busy as f64 / looks.max(1) as f64, t.name);
    }
    let top = |m: &HashMap<u64, u64>, n: usize| {
        let mut v: Vec<_> = m.iter().map(|(&a, &c)| (a, c)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(n);
        v
    };
    eprintln!("larp: cpu by leaf function (exclusive):");
    for (a, c) in top(&leaf, 60) {
        eprintln!("  {:5.1}% {}", pct(c), name(a));
    }
    eprintln!("larp: cpu by function on the stack (inclusive):");
    for (a, c) in top(&inclusive, 120) {
        eprintln!("  {:5.1}% {}", pct(c), name(a));
    }
    eprintln!("larp: cpu by leaf and its first caller in another module:");
    let mut pv: Vec<_> = pairs.into_iter().collect();
    pv.sort_by(|a, b| b.1.cmp(&a.1));
    for ((l, c), n) in pv.into_iter().take(40) {
        eprintln!("  {:5.1}% {}  <-  {}", pct(n), name(l), name(c));
    }
    for t in threads.values() {
        if !t.handle.is_null() {
            // SAFETY: we opened it.
            unsafe { CloseHandle(t.handle) };
        }
    }
}

/// Suspends the thread `handle`, copies its stack into `copy` and unwinds it into `frames`
/// after the resume. False if it could not.
fn grab(handle: HANDLE, copy: &mut [u8], frames: &mut Vec<u64>) -> bool {
    let mut info = BasicInfo { exit_status: 0, teb: std::ptr::null(), client_id: [0; 2], affinity: 0, priority: 0, base_priority: 0 };
    // SAFETY: writes `info`, whose layout and size are the system's.
    let status = unsafe {
        NtQueryInformationThread(handle, ThreadBasicInformation, (&raw mut info).cast(), size_of::<BasicInfo>() as u32, std::ptr::null_mut())
    };
    if status != 0 || info.teb.is_null() {
        return false;
    }
    let Some((high, low)) = stack_bounds(info.teb) else { return false };
    // SAFETY: zeroed is a valid CONTEXT.
    let mut context = Aligned(unsafe { std::mem::zeroed() });
    context.0.ContextFlags = CONTEXT_FULL_AMD64;
    let mut got = None;
    let room = copy.len() - COPY_SLACK;
    let _suspending = SUSPENDING.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: as `frames_of`: nothing between suspend and resume allocates or locks.
    unsafe {
        if SuspendThread(handle) == u32::MAX {
            return false;
        }
        if GetThreadContext(handle, &mut context.0) != 0 {
            let rsp = context.0.Rsp as usize;
            let want = high.saturating_sub(rsp).min(room);
            let mut read = 0usize;
            let ok = rsp >= low
                && want > 0
                && ReadProcessMemory(GetCurrentProcess(), rsp as *const c_void, copy.as_mut_ptr().cast(), want, &mut read) != 0;
            got = Some(if ok { want } else { read });
        }
        ResumeThread(handle);
    }
    let Some(len) = got else { return false };
    copy[len..].fill(0);
    frames.clear();
    unwind_copy(context.0, copy, len, frames);
    !frames.is_empty()
}

/// `LARP_STALL_SAMPLE=<ms>[,<interval ms>]`: from 20 s after the start on, every interval
/// (2 ms) every thread's stack is looked at (one that has not run since is not suspended
/// again: its last stack stands), and the last 3 s are kept. When the title presents after
/// `ms` (120) or more since its previous present, every look of that gap goes to
/// `%TEMP%\larp-stalls-<pid>.txt` (at most 40 gaps): `#gap <n> <ms>`, the threads' names,
/// then `<thread>@<µs from the gap's start>;<function>;...` (`B` before a blocked one),
/// leaf first.
pub fn stall_sample_on_schedule() {
    let Ok(spec) = std::env::var("LARP_STALL_SAMPLE") else {
        return;
    };
    let v = sample_numbers(&spec);
    let n = |i: usize, default: f64| v.get(i).copied().flatten().unwrap_or(default);
    let threshold_us = (n(0, 120.0) * 1000.0) as u64;
    let every = interval_ms(n(1, 2.0));
    let _ = std::thread::Builder::new().name("larp stall sampler".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        stall_sampler(threshold_us, every);
    });
}

fn stall_sampler(threshold_us: u64, every: std::time::Duration) {
    use std::collections::{HashMap, VecDeque};
    use std::io::Write;
    use std::sync::Arc;
    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
    struct T {
        handle: HANDLE,
        cycles: u64,
        name: String,
        last: Option<(bool, Arc<Vec<u64>>)>,
    }
    let path = std::env::temp_dir().join(format!("larp-stalls-{}.txt", std::process::id()));
    let mut threads: HashMap<u32, T> = HashMap::new();
    let mut ring: VecDeque<(u64, u32, bool, Arc<Vec<u64>>)> = VecDeque::new();
    let mut copy = vec![0u8; SAMPLE_BYTES + COPY_SLACK];
    let mut frames = Vec::with_capacity(MAX_FRAMES);
    let stubs = wait_stubs();
    let mut names: HashMap<u64, String> = HashMap::new();
    let mut refreshed = std::time::Instant::now() - std::time::Duration::from_secs(10);
    let (mut seen_count, mut seen_at) = larp_core::frames::latest();
    let mut gaps = 0u32;
    tracing::info!("stall sampler (LARP_STALL_SAMPLE): gaps of {} ms or more go to {}", threshold_us / 1000, path.display());
    loop {
        if refreshed.elapsed().as_secs() >= 1 {
            refreshed = std::time::Instant::now();
            let ids = thread_ids();
            threads.retain(|id, t| {
                let keep = ids.contains(id);
                if !keep && !t.handle.is_null() {
                    // SAFETY: we opened it.
                    unsafe { CloseHandle(t.handle) };
                }
                keep
            });
            for id in ids {
                threads.entry(id).or_insert_with(|| {
                    // SAFETY: opens a thread of our own process.
                    let handle = unsafe {
                        OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id)
                    };
                    let name = if handle.is_null() { String::new() } else { name_of(handle) };
                    T { handle, cycles: u64::MAX, name, last: None }
                });
            }
        }
        let now = larp_core::frames::now_us();
        for (&id, t) in threads.iter_mut() {
            if t.handle.is_null() {
                continue;
            }
            let mut cycles = 0;
            // SAFETY: an open thread handle.
            if unsafe { QueryThreadCycleTime(t.handle, &mut cycles) } == 0 {
                continue;
            }
            if cycles != t.cycles || t.last.is_none() {
                t.cycles = cycles;
                if grab(t.handle, &mut copy, &mut frames) {
                    let blocked = stubs.iter().any(|&w| frames[0].wrapping_sub(w) < 0x20);
                    t.last = Some((blocked, Arc::new(frames.iter().map(|&pc| function_of(pc)).collect())));
                    // (the suspend itself moves the count: taken again so a thread that
                    // does not run is not grabbed again)
                    // SAFETY: an open thread handle.
                    unsafe { QueryThreadCycleTime(t.handle, &mut t.cycles) };
                }
            }
            if let Some((blocked, fs)) = &t.last {
                ring.push_back((now, id, *blocked, fs.clone()));
            }
        }
        while ring.front().is_some_and(|r| now.saturating_sub(r.0) > 3_000_000) {
            ring.pop_front();
        }
        let (count, at) = larp_core::frames::latest();
        if count != seen_count {
            if count == seen_count + 1 && at.saturating_sub(seen_at) >= threshold_us && seen_count > 0 && gaps < 40 {
                gaps += 1;
                let mut out = format!("#gap {gaps} {} ms\n", at.saturating_sub(seen_at) / 1000);
                for (id, t) in &threads {
                    if !t.name.is_empty() {
                        out.push_str(&format!("#thread {id} {}\n", t.name));
                    }
                }
                for (us, id, blocked, fs) in ring.iter().filter(|r| r.0 >= seen_at && r.0 <= at) {
                    if *blocked {
                        out.push('B');
                    }
                    out.push_str(&format!("{id}@{}", us - seen_at));
                    for f in fs.iter() {
                        out.push(';');
                        out.push_str(names.entry(*f).or_insert_with(|| crate::crash::locate(*f as usize)));
                    }
                    out.push('\n');
                }
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                    let _ = file.write_all(out.as_bytes());
                }
                tracing::info!("stall sampler: gap {gaps} of {} ms written", at.saturating_sub(seen_at) / 1000);
            }
            seen_count = count;
            seen_at = at;
        }
        std::thread::sleep(every);
    }
}
