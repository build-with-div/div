//! Count only raster work on this window. Cold setup, recording, presentation
//! and waiting for the next refresh are outside the budget.
use super::BackendPreference;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_millis(250);
const BUDGET: Duration = Duration::from_millis(25);
/// Longer than a dialog or a menu takes to open or close. Changing the
/// renderer draws the whole window again, and its text comes out slightly
/// different: nothing to do for a fade that is over before the next renderer
/// is ready.
const LASTING: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct Cost {
    recent: VecDeque<(Instant, Duration)>,
    /// The first counted frame since the last pause of [`WINDOW`].
    since: Option<Instant>,
    #[cfg(windows)]
    last_light: Option<Instant>,
}

impl Cost {
    pub(super) fn observe(
        &mut self,
        backend: BackendPreference,
        now: Instant,
        first: bool,
        pixels: u64,
        changed: u64,
        raster: Duration,
    ) -> bool {
        match backend {
            BackendPreference::Metal
            | BackendPreference::Vulkan
            | BackendPreference::VulkanHighPerformance => return true,
            BackendPreference::Auto => {}
            _ => return false,
        }
        // A local transient can be interrupted by the scheduler. Avoid
        // charging the delay to a caret or a small control.
        if first
            || pixels == 0
            || changed < pixels.div_ceil(100)
            || raster < Duration::from_millis(1)
        {
            return false;
        }
        // After inexpensive Win32 updates, a jump or two can
        // expose a whole page. Give the new load one sampling window
        // before allocating a device. A busy window cannot extend this.
        #[cfg(windows)]
        let ready = self
            .last_light
            .is_none_or(|last| now.duration_since(last) >= WINDOW);
        #[cfg(not(windows))]
        let ready = true;
        if ready && changed >= pixels.div_ceil(4) && raster > Duration::from_millis(8) {
            return true;
        }
        while self
            .recent
            .front()
            .is_some_and(|(time, _)| now.duration_since(*time) >= WINDOW)
        {
            self.recent.pop_front();
        }
        if self.recent.is_empty() {
            self.since = None;
        }
        let since = *self.since.get_or_insert(now);
        // Win32 can transfer just the changed areas. Preparing Vulkan
        // costs memory and each acquired image still needs full coverage.
        // Allow 30% of one core when less than half the window changes.
        let partial = cfg!(windows) && changed < pixels.div_ceil(2);
        let charge = if partial { raster / 3 } else { raster };
        self.recent.push_back((now, charge));
        if self.recent.len() < 4 {
            return false;
        }
        let over = self.recent.iter().map(|(_, cost)| *cost).sum::<Duration>() >= BUDGET;
        #[cfg(windows)]
        if partial && !over && raster <= Duration::from_millis(8) {
            self.last_light = Some(now);
        }
        ready && over && now.duration_since(since) >= LASTING
    }
}

#[cfg(test)]
mod tests {
    use super::{BackendPreference::*, *};

    #[test]
    fn auto_waits_for_useful_work() {
        let now = Instant::now();
        let mut cost = Cost::default();
        let slow = Duration::from_millis(9);
        assert!(!cost.observe(Auto, now, true, 800_000, 800_000, slow));
        for backend in [Metal, Vulkan, VulkanHighPerformance] {
            assert!(cost.observe(backend, now, true, 0, 0, Duration::ZERO));
        }
        for backend in [Software, OpenGl] {
            assert!(!cost.observe(backend, now, false, 800_000, 800_000, slow));
        }
        assert!(!cost.observe(Auto, now, false, 1_500_001, 1, Duration::ZERO));
        assert!(!cost.observe(Auto, now, false, 800_000, 199_999, slow));
        assert!(!cost.observe(Auto, now, false, 800_000, 200_000, Duration::from_millis(8)));
        assert!(cost.observe(Auto, now, false, 800_000, 200_000, slow));
    }

    #[test]
    fn partial_transfers_still_switch_for_lasting_expensive_work() {
        let start = Instant::now();
        let switch_at = |changed, frame_us, raster_ms| {
            let mut cost = Cost::default();
            (1u64..=90).find(|&i| {
                cost.observe(
                    Auto,
                    start + Duration::from_micros(i * frame_us),
                    false,
                    1000,
                    changed,
                    Duration::from_millis(raster_ms),
                )
            })
        };
        let partial = switch_at(499, 16_667, 2);
        if cfg!(windows) {
            assert_eq!(partial, None);
        } else {
            assert_eq!(partial, Some(25));
        }
        // Exactly half the window pays the full cost. Even a partial
        // transfer can sustain enough load at 60 Hz or 120 Hz.
        assert_eq!(switch_at(500, 16_667, 2), Some(25));
        let delay = if cfg!(windows) { (27, 54) } else { (25, 49) };
        assert_eq!(switch_at(499, 16_667, 6), Some(delay.0));
        assert_eq!(switch_at(499, 8_334, 3), Some(delay.1));
        assert_eq!(switch_at(250, 16_667, 9), Some(1));
    }

    #[cfg(windows)]
    #[test]
    fn a_short_jump_after_partial_transfers_does_not_start_a_device() {
        let mut cost = Cost::default();
        let mut now = Instant::now();
        for _ in 0..40 {
            now += Duration::from_millis(16);
            assert!(!cost.observe(Auto, now, false, 1000, 300, Duration::from_millis(2)));
        }
        // The burst is expensive enough to exceed both the single-frame
        // and rolling limits. Ongoing expensive work cannot renew the delay.
        let jump = |cost: &mut Cost, time| {
            cost.observe(Auto, time, false, 1000, 1000, Duration::from_millis(12))
        };
        for ms in (20..250).step_by(20) {
            assert!(!jump(&mut cost, now + Duration::from_millis(ms)));
        }
        assert!(jump(&mut cost, now + WINDOW));
    }

    #[cfg(windows)]
    #[test]
    fn a_pause_restores_the_immediate_switch_for_a_slow_frame() {
        let mut cost = Cost::default();
        let mut now = Instant::now();
        for _ in 0..40 {
            now += Duration::from_millis(16);
            assert!(!cost.observe(Auto, now, false, 1000, 300, Duration::from_millis(2)));
        }
        let slow = Duration::from_millis(9);
        assert!(cost.observe(Auto, now + LASTING, false, 1000, 250, slow));
    }

    #[test]
    fn measured_rasters_at_sixty_hz() {
        // Microseconds and per mille of the window from DIV_DRAWING_COST.
        for (raster, damage, frame) in [
            // List scroll
            (2292, 941, Some(25)),
            (8491, 839, Some(1)),
            (11032, 908, Some(1)),
            (37007, 783, Some(1)),
            // Long page scroll
            (1809, 945, Some(25)),
            (7190, 856, Some(25)),
            (8288, 895, Some(1)),
            (28687, 769, Some(1)),
            // Board
            (12465, 977, Some(1)),
            (26729, 823, Some(1)),
            (12409, 245, Some(25)),
            (28641, 188, Some(25)),
            // Canvas
            (2805, 1000, Some(25)),
            (10088, 1000, Some(1)),
            (11663, 1000, Some(1)),
            (47654, 1000, Some(1)),
            // Motion
            (846, 162, None),
            (289, 12, None),
            (598, 35, None),
            (377, 2, None),
            // Spinner
            (177, 81, None),
            (206, 20, None),
            (176, 17, None),
            (241, 4, None),
            // Hover
            (47, 6, None),
            (77, 6, None),
            (53, 1, None),
            (90, 1, None),
            // Caret
            (27, 0, None),
            (27, 0, None),
            (29, 0, None),
            (31, 0, None),
            // Progress
            (36, 1, None),
            (55, 1, None),
            (39, 0, None),
            (51, 0, None),
        ] {
            let mut cost = Cost::default();
            let start = Instant::now();
            let actual = (1..=64).find(|i| {
                cost.observe(
                    Auto,
                    start + Duration::from_micros(i * 16667),
                    false,
                    1000,
                    damage,
                    Duration::from_micros(raster),
                )
            });
            assert_eq!(actual, frame, "raster {raster}");
        }
    }

    #[test]
    fn history_expires_and_tiny_frames_do_not_count_at_240hz() {
        let now = Instant::now();
        let mut cost = Cost::default();
        for i in 0..120 {
            assert!(!cost.observe(
                Auto,
                now + Duration::from_millis(i * 4),
                false,
                1000,
                1000,
                Duration::from_micros(846)
            ));
        }
        for _ in 0..10 {
            assert!(!cost.observe(
                Auto,
                now + Duration::from_millis(490),
                false,
                1000,
                9,
                Duration::from_millis(20)
            ));
        }
        for i in 0..10 {
            assert!(!cost.observe(
                Auto,
                now + Duration::from_millis(500 + i * 85),
                false,
                1000,
                1000,
                Duration::from_millis(7)
            ));
        }
    }

    /// A menu, a list or a dialog that opens or closes is over before
    /// another renderer could help. Scrolling and dragging go on.
    #[test]
    fn a_popup_that_fades_does_not_change_the_renderer() {
        let mut cost = Cost::default();
        let start = Instant::now();
        let frame = Duration::from_micros(16667);
        let mut at = start;
        // Open 200 ms, look for 300 ms, close 200 ms, and again.
        for _ in 0..10 {
            for _ in 0..2 {
                for _ in 0..12 {
                    at += frame;
                    let raster = Duration::from_millis(7);
                    assert!(!cost.observe(Auto, at, false, 1000, 1000, raster));
                }
                at += Duration::from_millis(300);
            }
        }
        // The same work without a pause.
        let lasting = (1..=64).find(|_| {
            at += frame;
            cost.observe(Auto, at, false, 1000, 1000, Duration::from_millis(7))
        });
        assert_eq!(lasting, Some(25));
    }

    /// Ready after the scrolling ended, the renderer waits for the next one:
    /// a menu that opens meanwhile keeps the pictures it had.
    #[test]
    fn a_ready_renderer_waits_for_lasting_work() {
        let mut drawing = super::super::Drawing::new(Auto);
        drawing.note(true);
        assert!(drawing.requested);
        drawing.requested = false;
        drawing.waiting = true;
        drawing.note(false);
        assert!(drawing.waiting && !drawing.requested);
        drawing.note(true);
        assert!(!drawing.waiting && !drawing.requested);
    }

    #[test]
    fn suspension_forgets_the_burst_and_cancels_setup() {
        let mut drawing = super::super::Drawing::new(Auto);
        let now = Instant::now() + LASTING;
        for i in (0..=5).rev() {
            drawing.requested = drawing.cost.observe(
                Auto,
                now - LASTING / 5 * i,
                false,
                1000,
                1000,
                Duration::from_millis(7),
            );
        }
        assert!(drawing.requested);
        drawing.suspend(true);
        assert!(!drawing.requested);
        assert!(!drawing
            .cost
            .observe(Auto, now, false, 1000, 1000, Duration::from_millis(5)));
    }
}
