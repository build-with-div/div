//! Optional measurements for fresh-process startup probes.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

static INDEX_BYTES: AtomicUsize = AtomicUsize::new(0);
static INDEX_READS: AtomicUsize = AtomicUsize::new(0);
static INDEX_NS: AtomicUsize = AtomicUsize::new(0);
static TABLE_BYTES: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn table(bytes: usize) {
    TABLE_BYTES.fetch_add(bytes, Relaxed);
}

pub(crate) fn copied(bytes: usize) {
    INDEX_BYTES.fetch_add(bytes, Relaxed);
}

pub(crate) fn read(elapsed: Duration) {
    INDEX_NS.fetch_add(elapsed.as_nanos() as usize, Relaxed);
    INDEX_READS.fetch_add(1, Relaxed);
}

/// Process totals since startup, plus current Skia strike cache usage.
pub fn report() {
    println!("font_data index_reads={} index_bytes={} index_us={} table_bytes={} strikes={} strike_bytes={}",
        INDEX_READS.load(Relaxed), INDEX_BYTES.load(Relaxed), INDEX_NS.load(Relaxed) / 1000,
        TABLE_BYTES.load(Relaxed), skia_safe::graphics::font_cache_count_used(),
        skia_safe::graphics::font_cache_used());
}
