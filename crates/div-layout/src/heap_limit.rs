//! Ends a test process whose layout runs away.
//!
//! A layout that never ends usually takes some gigabytes of memory a second,
//! so it has to end long before a clock can tell it from a slow machine. This
//! counts the bytes that are on the heap of the process instead, which are the
//! same on a busy machine. Only a loop that keeps nothing needs the clock.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

/// How often to look at the heap.
pub(crate) const EVERY: Duration = Duration::from_millis(10);

struct Counting;

#[global_allocator]
static HEAP: Counting = Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

fn add(bytes: usize) {
    let live = LIVE.fetch_add(bytes, Relaxed) + bytes;
    if live > MOST.load(Relaxed) {
        MOST.fetch_max(live, Relaxed);
    }
}

// SAFETY: every call goes to `System` as it came; the counters do not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        add(layout.size());
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        add(layout.size());
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        add(size);
        LIVE.fetch_sub(layout.size(), Relaxed);
        System.realloc(pointer, layout, size)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        System.dealloc(pointer, layout)
    }
}

/// How many bytes are on the heap now.
pub(crate) fn live() -> usize {
    LIVE.load(Relaxed)
}

/// The most bytes that were on the heap at once.
pub(crate) fn most() -> usize {
    MOST.load(Relaxed)
}

/// Says why and ends the process. The test harness keeps what a test prints
/// until the test is over, so this writes past it.
pub(crate) fn end(reason: &str) -> ! {
    let _ = writeln!(std::io::stderr(), "{reason}");
    std::process::abort();
}
