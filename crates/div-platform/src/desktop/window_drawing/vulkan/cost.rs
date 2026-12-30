//! Count only raster work on this window. Cold setup, recording, presentation
//! and waiting for the next refresh are outside the budget.
use super::BackendPreference;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_millis(250);
const BUDGET: Duration = Duration::from_millis(25);

#[derive(Default)]
pub(super) struct Cost {
    recent: VecDeque<(Instant, Duration)>,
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
            BackendPreference::Vulkan | BackendPreference::VulkanHighPerformance => return true,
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
        if changed >= pixels.div_ceil(4) && raster > Duration::from_millis(8) {
            return true;
        }
        while self
            .recent
            .front()
            .is_some_and(|(time, _)| now.duration_since(*time) >= WINDOW)
        {
            self.recent.pop_front();
        }
        self.recent.push_back((now, raster));
        self.recent.len() >= 4
            && self.recent.iter().map(|(_, cost)| *cost).sum::<Duration>() >= BUDGET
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
        for backend in [Vulkan, VulkanHighPerformance] {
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
    fn measured_rasters_at_sixty_hz() {
        // Microseconds and per mille of the window from DIV_DRAWING_COST.
        for (raster, damage, frame) in [
            // List scroll
            (2292, 941, Some(11)),
            (8491, 839, Some(1)),
            (11032, 908, Some(1)),
            (37007, 783, Some(1)),
            // Long page scroll
            (1809, 945, Some(14)),
            (7190, 856, Some(4)),
            (8288, 895, Some(1)),
            (28687, 769, Some(1)),
            // Board
            (12465, 977, Some(1)),
            (26729, 823, Some(1)),
            (12409, 245, Some(4)),
            (28641, 188, Some(4)),
            // Canvas
            (2805, 1000, Some(9)),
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
    #[test]
    fn suspension_forgets_the_burst_and_cancels_setup() {
        let mut drawing = super::super::Drawing::new(Auto);
        let now = Instant::now();
        for _ in 0..5 {
            drawing.requested =
                drawing
                    .cost
                    .observe(Auto, now, false, 1000, 1000, Duration::from_millis(5));
        }
        assert!(drawing.requested);
        drawing.suspend(true);
        assert!(!drawing.requested);
        assert!(!drawing
            .cost
            .observe(Auto, now, false, 1000, 1000, Duration::from_millis(5)));
    }
}
