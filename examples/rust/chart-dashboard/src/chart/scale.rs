//! Numbers to positions: round axis steps, and which labels have room.

/// Evenly spaced round values that cover `low` to `high` in about `count`
/// steps of 1, 2, 2.5 or 5 times a power of ten.
pub fn ticks(low: f64, high: f64, count: usize) -> Vec<f64> {
    if high <= low {
        return vec![low, low + 1.0];
    }
    let raw = (high - low) / count.max(1) as f64;
    let power = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= raw * (1.0 - 1e-9))
        .unwrap_or(10.0 * power);
    let first = (low / step + 1e-9).floor() as i64;
    let last = (high / step - 1e-9).ceil() as i64;
    (first..=last).map(|index| index as f64 * step).collect()
}

/// Show every nth label, so that labels `widest` wide and `step` apart keep
/// `gap` between them.
pub fn every(widest: f64, gap: f64, step: f64) -> usize {
    if step <= 0.0 {
        return usize::MAX;
    }
    ((widest + gap) / step).ceil().max(1.0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_are_round_and_cover_the_values() {
        assert_eq!(ticks(0.0, 95.0, 4), [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert_eq!(ticks(0.0, 100.0, 4), [0.0, 25.0, 50.0, 75.0, 100.0]);
        assert_eq!(ticks(0.0, 1040.0, 4), [0.0, 500.0, 1000.0, 1500.0]);
        assert_eq!(ticks(-30.0, 80.0, 4), [-50.0, 0.0, 50.0, 100.0]);
        assert_eq!(ticks(0.0, 0.0, 4), [0.0, 1.0]);
    }

    #[test]
    fn labels_keep_their_gap() {
        assert_eq!(every(30.0, 10.0, 50.0), 1);
        assert_eq!(every(30.0, 10.0, 40.0), 1);
        assert_eq!(every(30.0, 10.0, 39.0), 2);
        assert_eq!(every(30.0, 10.0, 7.0), 6);
    }
}
