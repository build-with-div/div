//! Process counters for the probe only. Rust requests and private pages
//! overlap. The latter also include native allocations, stacks and slack.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn added(bytes: usize) {
    COUNT.fetch_add(1, Relaxed);
    PEAK.fetch_max(LIVE.fetch_add(bytes, Relaxed) + bytes, Relaxed);
}

// SAFETY: The original pointer, layout and size go through to System.
// Counting uses only atomics and a failed allocation changes no counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, size) };
        if !p.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            added(size);
        }
        p
    }
}

#[derive(Default)]
#[repr(C)]
struct Memory {
    size: u32,
    faults: u32,
    peak: usize,
    working: usize,
    pool: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
    private_working: usize,
    shared_commit: u64,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> isize;
    fn GetCurrentThread() -> isize;
    fn QueryThreadCycleTime(thread: isize, cycles: &mut u64) -> i32;
    fn GetProcessTimes(
        handle: isize,
        created: &mut u64,
        exited: &mut u64,
        kernel: &mut u64,
        user: &mut u64,
    ) -> i32;
    fn GetSystemTimePreciseAsFileTime(now: &mut u64);
    fn K32GetProcessMemoryInfo(handle: isize, info: &mut Memory, size: u32) -> i32;
}

pub fn mark(label: &str) {
    let mut info = Memory::default();
    info.size = size_of::<Memory>() as u32;
    let (mut now, mut created, mut exit, mut kernel, mut user, mut cycles) = (0, 0, 0, 0, 0, 0);
    // SAFETY: Current process/thread pseudo-handles stay valid. The output
    // buffers hold FILETIMEs, a cycle count and PROCESS_MEMORY_COUNTERS_EX2.
    unsafe {
        GetSystemTimePreciseAsFileTime(&mut now);
        let handle = GetCurrentProcess();
        assert_ne!(QueryThreadCycleTime(GetCurrentThread(), &mut cycles), 0);
        assert_ne!(
            GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user),
            0
        );
        let size = info.size;
        assert_ne!(K32GetProcessMemoryInfo(handle, &mut info, size), 0);
    }
    println!("{label} us={} cpu_us={} cycles={cycles} private_ws={} commit={} ws={} rust={} peak_rust={} calls={}",
        now.saturating_sub(created)/10, (kernel+user)/10, info.private_working, info.private, info.working,
        LIVE.load(Relaxed), PEAK.load(Relaxed), COUNT.load(Relaxed));
}
