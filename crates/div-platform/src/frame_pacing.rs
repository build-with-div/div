//! Schedule frames on the display clock. A software presenter can finish
//! well before the next refresh. A Windows Vulkan window that submits
//! continuously can instead spend that time waiting for a free image.
//! In both cases the event loop can handle input while it waits.

use std::time::{Duration, Instant};

/// The rate where the system names none, in millihertz.
const DEFAULT_REFRESH: u32 = 60_000;
/// Rates up to this one, 1 Hz, stand for "unknown" rather than a display.
const UNKNOWN_REFRESH: u32 = 1_000;
/// The fastest rate believed, 1000 Hz, so that a wrong one cannot turn the
/// pacing off.
const FASTEST_REFRESH: u32 = 1_000_000;

/// The time between two frames on a display with this refresh rate.
pub(crate) fn frame_interval(millihertz: Option<u32>) -> Duration {
    let rate = millihertz
        .filter(|rate| *rate > UNKNOWN_REFRESH)
        .unwrap_or(DEFAULT_REFRESH)
        .min(FASTEST_REFRESH);
    Duration::from_nanos(1_000_000_000_000 / u64::from(rate))
}

/// When a window may draw its next frame.
#[derive(Debug, Default)]
pub(crate) struct FramePacer {
    next: Option<Instant>,
}

impl FramePacer {
    /// A frame starts now. The next one is due an interval after this one was,
    /// so late timers do not add up; after a pause, or for a frame that came
    /// early, an interval after now.
    pub(crate) fn start(&mut self, now: Instant, interval: Duration) {
        let due = match self.next {
            Some(next) if next <= now && now - next < interval => next,
            _ => now,
        };
        self.next = Some(due + interval);
    }

    /// A full FIFO can hold the window thread until the next frame is
    /// already due. Leave one millisecond for queued messages in that
    /// case. A prompt present keeps the original display deadline.
    #[cfg(any(test, all(windows, feature = "vulkan")))]
    pub(crate) fn after_vulkan_present(&mut self, now: Instant) {
        if let Some(next) = &mut self.next {
            *next = (*next).max(now + Duration::from_millis(1));
        }
    }

    /// When the next frame is due, or none if it is already.
    pub(crate) fn wait(&self, now: Instant) -> Option<Instant> {
        self.next.filter(|next| *next > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// The frames an endless animation draws in a second when a frame takes
    /// 1 ms and the loop wakes `late` after the time it asked for.
    fn frames_in_a_second(interval: Duration, late: Duration) -> u32 {
        let start = Instant::now();
        let mut now = start;
        let mut pacer = FramePacer::default();
        let mut frames = 0;
        while now < start + Duration::from_secs(1) {
            if let Some(due) = pacer.wait(now) {
                now = due + late;
                continue;
            }
            pacer.start(now, interval);
            frames += 1;
            now += MS;
        }
        frames
    }

    #[test]
    fn an_animation_draws_at_the_displays_rate() {
        for (rate, frames) in [(60_000, 60), (144_000, 144), (30_000, 30)] {
            let interval = frame_interval(Some(rate));
            // The interval is rounded down to a nanosecond, so one more frame
            // may start within the second.
            for late in [Duration::ZERO, 2 * MS] {
                let drawn = frames_in_a_second(interval, late);
                assert!((frames..=frames + 1).contains(&drawn), "{rate}: {drawn}");
            }
        }
    }

    #[test]
    fn a_prompt_present_keeps_the_refresh_deadline() {
        let start = Instant::now();
        for rate in [60_000, 144_000, 240_000] {
            let mut pacer = FramePacer::default();
            let interval = frame_interval(Some(rate));
            pacer.start(start, interval);
            let finish = start + 2 * MS;
            pacer.after_vulkan_present(finish);
            assert_eq!(pacer.wait(finish), Some(start + interval));
        }
    }

    #[test]
    fn a_blocking_present_leaves_time_for_input_then_resumes_pacing() {
        let start = Instant::now();
        let mut pacer = FramePacer::default();
        let interval = frame_interval(Some(60_000));
        pacer.start(start, interval);
        let finish = start + interval + MS;
        pacer.after_vulkan_present(finish);
        let next = finish + MS;
        assert_eq!(pacer.wait(finish), Some(next));
        assert_eq!(pacer.wait(next), None);
        pacer.start(next, interval);
        pacer.after_vulkan_present(next + MS);
        assert_eq!(pacer.wait(next + MS), Some(next + interval));
    }

    #[test]
    fn a_frame_after_a_pause_is_due_at_once() {
        let interval = frame_interval(None);
        let start = Instant::now();
        let mut pacer = FramePacer::default();
        assert_eq!(pacer.wait(start), None);
        pacer.start(start, interval);
        assert_eq!(pacer.wait(start), Some(start + interval));
        assert_eq!(pacer.wait(start + interval), None);
        let later = start + 100 * interval;
        assert_eq!(pacer.wait(later), None);
        pacer.start(later, interval);
        assert_eq!(pacer.wait(later), Some(later + interval));
    }

    #[test]
    fn frames_the_system_asks_for_do_not_push_the_next_one_away() {
        let interval = frame_interval(None);
        let start = Instant::now();
        let mut pacer = FramePacer::default();
        for step in 0..100 {
            pacer.start(start + step * MS / 10, interval);
        }
        let last = start + 99 * MS / 10;
        assert_eq!(pacer.wait(last), Some(last + interval));
    }

    #[test]
    fn a_rate_that_is_no_displays_is_not_believed() {
        let default = frame_interval(None);
        assert_eq!(default, Duration::from_nanos(16_666_666));
        assert_eq!(frame_interval(Some(0)), default);
        assert_eq!(frame_interval(Some(UNKNOWN_REFRESH)), default);
        assert!(frame_interval(Some(UNKNOWN_REFRESH + 1)) > default);
        assert_eq!(frame_interval(Some(FASTEST_REFRESH)), MS);
        assert_eq!(frame_interval(Some(u32::MAX)), MS);
        assert!(frame_interval(Some(FASTEST_REFRESH - 1_000)) > MS);
    }
}
