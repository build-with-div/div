//! The same five resampled cells differ on Windows and Linux ARM64.
//! Counts and maximum channel deltas at all four scales, 29 December 2026.

use super::{Gap, CORNER, IMAGE, SCALED, TURNED};

pub const SAMPLES: &[Gap] = &[
    (
        "box",
        9,
        [(3150, 1), (4872, 1), (7035, 1), (12460, 1)],
        IMAGE,
    ),
    (
        "more",
        1,
        [(4, 34), (351, 159), (428, 221), (745, 27)],
        CORNER,
    ),
    (
        "more",
        2,
        [(6056, 79), (9479, 66), (13496, 75), (23799, 63)],
        TURNED,
    ),
    (
        "more",
        3,
        [(2141, 60), (2297, 61), (1782, 65), (2322, 66)],
        SCALED,
    ),
    (
        "more",
        9,
        [(3170, 1), (4863, 1), (7016, 1), (12458, 16)],
        IMAGE,
    ),
];
