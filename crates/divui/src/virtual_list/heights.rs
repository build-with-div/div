//! How high the rows of a list are: measured once they had a layout, and the
//! app's estimate before.

use std::collections::BTreeMap;

/// Rows whose differences from the estimate have a sum of their own.
const BLOCK: usize = 256;

pub(super) struct Heights<K> {
    estimate: f64,
    count: usize,
    measured: BTreeMap<usize, (K, f64)>,
    /// How much higher than estimated each block of rows is.
    extra: Vec<f64>,
}

impl<K: PartialEq + Clone> Heights<K> {
    pub(super) fn new(estimate: f64) -> Self {
        Self {
            estimate,
            count: 0,
            measured: BTreeMap::new(),
            extra: Vec::new(),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn height(&self, row: usize) -> f64 {
        self.measured
            .get(&row)
            .map_or(self.estimate, |(_, height)| *height)
    }

    /// Where a row starts, from the start of the list.
    pub(super) fn start(&self, row: usize) -> f64 {
        let block = row / BLOCK;
        let blocks: f64 = self.extra.iter().take(block).sum();
        let rows = self.measured.range(block * BLOCK..row);
        let rows: f64 = rows.map(|(_, (_, height))| height - self.estimate).sum();
        row as f64 * self.estimate + blocks + rows
    }

    pub(super) fn total(&self) -> f64 {
        self.start(self.count)
    }

    /// The row at `place`, the last one for a place behind the list.
    pub(super) fn row_at(&self, place: f64) -> usize {
        let whole = BLOCK as f64 * self.estimate;
        let (mut block, mut start) = (0, 0.0);
        while (block + 1) * BLOCK < self.count {
            let end = start + whole + self.extra.get(block).copied().unwrap_or(0.0);
            if end > place {
                break;
            }
            (block, start) = (block + 1, end);
        }
        let mut row = block * BLOCK;
        while row + 1 < self.count {
            let end = start + self.height(row);
            if end > place {
                break;
            }
            (row, start) = (row + 1, end);
        }
        row
    }

    /// Note the measured height of a row. Whether it is news.
    pub(super) fn measure(&mut self, row: usize, key: K, height: f64) -> bool {
        let before = self.height(row);
        // A layout unit is 1/64 of a device pixel.
        let news = (before - height).abs() > 1.0 / 256.0;
        if news {
            let block = row / BLOCK;
            if self.extra.len() <= block {
                self.extra.resize(block + 1, 0.0);
            }
            self.extra[block] += height - before;
        }
        let height = if news { height } else { before };
        self.measured.insert(row, (key, height));
        news
    }

    /// The list has `count` rows now. Rows that moved keep their heights,
    /// found by their keys.
    pub(super) fn change(&mut self, count: usize, key_at: impl Fn(usize) -> K) {
        let moved = count as isize - self.count as isize;
        self.count = count;
        let at = |row: usize, shift: isize| {
            let row = row.checked_add_signed(shift)?;
            (row < count).then_some(row)
        };
        let still =
            |row: usize, key: &K, shift: isize| at(row, shift).filter(|row| key_at(*row) == *key);
        // Rows come and go at one end mostly, and then two rows tell.
        let ends = [
            self.measured.iter().next(),
            self.measured.iter().next_back(),
        ];
        let shift = [0, moved].into_iter().find(|shift| {
            let mut ends = ends.iter().flatten();
            ends.all(|(row, (key, _))| still(**row, key, *shift).is_some())
        });
        if shift == Some(0) {
            return;
        }
        let measured = std::mem::take(&mut self.measured);
        self.extra.clear();
        for (row, (key, height)) in measured {
            let now = match shift {
                Some(shift) => at(row, shift),
                None => still(row, &key, 0).or_else(|| still(row, &key, moved)),
            };
            if let Some(now) = now {
                self.measure(now, key, height);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(count: usize) -> Heights<usize> {
        let mut heights = Heights::new(10.0);
        heights.change(count, |row| row);
        heights
    }

    #[test]
    fn places_follow_the_measured_heights() {
        let mut heights = list(1_000_000);
        for (row, height) in [(0, 25.0), (3, 4.5), (300, 110.0), (999_999, 12.0)] {
            assert!(heights.measure(row, row, height));
            assert!(!heights.measure(row, row, height));
        }
        assert_eq!(heights.start(1), 25.0);
        assert_eq!(heights.start(4), 49.5);
        assert_eq!(heights.start(301), 3010.0 + 15.0 - 5.5 + 100.0);
        assert_eq!(heights.total(), 1e7 + 15.0 - 5.5 + 100.0 + 2.0);
        for row in [0, 1, 3, 4, 255, 256, 300, 301, 5_000, 999_999] {
            assert_eq!(heights.row_at(heights.start(row)), row);
            let end = heights.start(row) + heights.height(row);
            assert_eq!(heights.row_at(end - 0.25), row);
        }
        assert_eq!(heights.row_at(-5.0), 0);
        assert_eq!(heights.row_at(1e9), 999_999);
    }

    #[test]
    fn rows_that_move_keep_their_heights() {
        let mut heights = list(500);
        for row in [10, 11, 400] {
            heights.measure(row, row, row as f64);
        }
        // Twenty rows in front, as when older messages load.
        heights.change(520, |row| row.wrapping_sub(20));
        assert_eq!(heights.height(420), 400.0);
        assert_eq!(heights.start(32), 320.0 + 0.0 + 1.0);
        assert_eq!(heights.height(10), 10.0);
        // Rows behind them move nothing.
        heights.change(600, |row| row.wrapping_sub(20));
        assert_eq!(heights.height(420), 400.0);
        // The row 11 goes, from the middle.
        heights.change(599, |row| row.wrapping_sub(20 - usize::from(row >= 31)));
        assert_eq!(heights.height(419), 400.0);
        assert_eq!(heights.height(30), 10.0);
        assert_eq!(heights.start(599), 5990.0 + 390.0);
        // Another list altogether.
        heights.change(5, |row| row + 1000);
        assert_eq!(heights.total(), 50.0);
    }
}
