//! Counts the work done on long texts, so that a test can compare two
//! lengths without a clock. Outside of tests the counter does nothing.

#[cfg(test)]
thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Record that a loop looked at `count` glyphs, characters or runs.
#[inline(always)]
pub(crate) fn add(count: usize) {
    #[cfg(test)]
    STEPS.with(|steps| steps.set(steps.get() + count as u64));
    #[cfg(not(test))]
    let _ = count;
}

/// The steps `work` takes on this thread.
#[cfg(test)]
pub(crate) fn of<R>(work: impl FnOnce() -> R) -> u64 {
    let before = STEPS.with(|steps| steps.get());
    work();
    STEPS.with(|steps| steps.get()) - before
}
