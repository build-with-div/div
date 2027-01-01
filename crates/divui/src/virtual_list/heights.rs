//! How high the rows of a list are: measured once they had a layout, and the
//! app's estimate before.

use std::collections::BTreeMap;

/// Rows whose differences from the estimate have a sum of their own.
const BLOCK: usize = 256;

/// Keep isolated measurements in the original row map. Once several
/// rows in the same block are known, store them together. A block
/// belongs to one map at a time.
struct Measurements<K> {
    separate: BTreeMap<usize, (K, f64)>,
    together: BTreeMap<usize, Group<K>>,
    recent: usize,
    added: usize,
}

/// The offsets and keys have the same length. Uniform rows use no
/// height buffer. Otherwise it has one entry per key as well.
struct Group<K> {
    offsets: Vec<u8>,
    keys: Vec<K>,
    heights: Vec<f64>,
}
const _: () = assert!(BLOCK == u8::MAX as usize + 1);

impl<K> Group<K> {
    fn store(&mut self, offset: u8, key: K, height: f64, estimate: f64) {
        let different = height.to_bits() != estimate.to_bits();
        if different && self.heights.is_empty() {
            self.heights.resize(self.keys.len(), estimate);
        }
        match self.offsets.binary_search(&offset) {
            Ok(i) => {
                self.keys[i] = key;
                if let Some(value) = self.heights.get_mut(i) {
                    *value = height;
                }
            }
            Err(i) => {
                self.offsets.insert(i, offset);
                self.keys.insert(i, key);
                if different || !self.heights.is_empty() {
                    self.heights.insert(i, height);
                }
            }
        }
    }

    fn height(&self, offset: u8, estimate: f64) -> f64 {
        if self.heights.is_empty() {
            return estimate;
        }
        self.offsets
            .binary_search(&offset)
            .map_or(estimate, |i| self.heights[i])
    }
}

impl<K> Measurements<K> {
    fn new() -> Self {
        Self {
            separate: BTreeMap::new(),
            together: BTreeMap::new(),
            recent: 0,
            added: 0,
        }
    }

    fn height(&self, row: usize, estimate: f64) -> f64 {
        if let Some(group) = self.together.get(&(row / BLOCK)) {
            return group.height((row % BLOCK) as u8, estimate);
        }
        self.separate.get(&row).map_or(estimate, |(_, h)| *h)
    }

    fn before(&self, row: usize, estimate: f64) -> f64 {
        if let Some(group) = self.together.get(&(row / BLOCK)) {
            let offset = (row % BLOCK) as u8;
            let n = group.offsets.partition_point(|x| *x < offset);
            return group.heights.iter().take(n).map(|h| h - estimate).sum();
        }
        self.separate
            .range(row / BLOCK * BLOCK..row)
            .map(|(_, (_, h))| h - estimate)
            .sum()
    }

    fn store(&mut self, row: usize, key: K, height: f64, estimate: f64) {
        let block = row / BLOCK;
        if let Some(group) = self.together.get_mut(&block) {
            group.store((row % BLOCK) as u8, key, height, estimate);
            return;
        }
        const MIN: usize = 16;
        if self.separate.insert(row, (key, height)).is_some() {
            return;
        }
        if block != self.recent {
            self.recent = block;
            self.added = 0;
        }
        self.added += 1;
        if self.added < MIN {
            return;
        }
        self.added = 0;
        // Only group rows after a run of fresh measurements in one
        // block. Include earlier isolated rows in that block too.
        let start = block * BLOCK;
        let rows = self.separate.range(start..=start + (BLOCK - 1));
        let mut indices = [0u8; BLOCK];
        let mut count = 0;
        for (&i, _) in rows {
            indices[count] = (i - start) as u8;
            count += 1;
        }
        let mut group = Group {
            offsets: Vec::with_capacity(count),
            keys: Vec::with_capacity(count),
            heights: Vec::new(),
        };
        for &offset in &indices[..count] {
            let (key, height) = self.separate.remove(&(start + offset as usize)).unwrap();
            group.store(offset, key, height, estimate);
        }
        self.together.insert(block, group);
    }

    fn ends(&self) -> [Option<(usize, &K)>; 2] {
        let first = self
            .separate
            .first_key_value()
            .map(|(&i, (key, _))| (i, key));
        let last = self
            .separate
            .last_key_value()
            .map(|(&i, (key, _))| (i, key));
        let first_group = self
            .together
            .first_key_value()
            .map(|(&b, g)| (b * BLOCK + g.offsets[0] as usize, &g.keys[0]));
        let last_group = self.together.last_key_value().map(|(&b, g)| {
            let i = g.keys.len() - 1;
            (b * BLOCK + g.offsets[i] as usize, &g.keys[i])
        });
        [
            first.into_iter().chain(first_group).min_by_key(|(i, _)| *i),
            last.into_iter().chain(last_group).max_by_key(|(i, _)| *i),
        ]
    }

    /// Revisit measured keys in row order, including when an entire
    /// block moves past one of the isolated measurements.
    fn visit(self, estimate: f64, mut visit: impl FnMut(usize, K, f64)) {
        let mut singles = self.separate.into_iter().peekable();
        for (block, group) in self.together {
            let start = block * BLOCK;
            while let Some((i, (k, h))) = singles.next_if(|(i, _)| *i < start) {
                visit(i, k, h)
            }
            let mut heights = group.heights.into_iter();
            for (offset, key) in group.offsets.into_iter().zip(group.keys) {
                visit(
                    start + offset as usize,
                    key,
                    heights.next().unwrap_or(estimate),
                )
            }
        }
        for (i, (k, h)) in singles {
            visit(i, k, h)
        }
    }
}

pub(super) struct Heights<K> {
    estimate: f64,
    count: usize,
    measured: Measurements<K>,
    /// How much higher than estimated each block of rows is.
    extra: Vec<f64>,
}

impl<K: PartialEq + Clone> Heights<K> {
    pub(super) fn new(estimate: f64) -> Self {
        Self {
            estimate,
            count: 0,
            measured: Measurements::new(),
            extra: Vec::new(),
        }
    }

    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn height(&self, row: usize) -> f64 {
        self.measured.height(row, self.estimate)
    }

    /// Where a row starts, from the start of the list.
    pub(super) fn start(&self, row: usize) -> f64 {
        let block = row / BLOCK;
        let blocks: f64 = self.extra.iter().take(block).sum();
        let rows = self.measured.before(row, self.estimate);
        row as f64 * self.estimate + blocks + rows
    }

    pub(super) fn total(&self) -> f64 {
        self.start(self.count)
    }

    /// The row at `place`, the last one for a place behind the list.
    pub(super) fn row_at(&self, place: f64) -> usize {
        // With an exact integral estimate and no corrections, every
        // preceding sum is an exactly representable integer. Correct a
        // division that rounded up at the edge of the preceding row.
        if self.extra.is_empty()
            && self.estimate > 0.0
            && self.estimate.fract() == 0.0
            && (self.count as f64) * self.estimate < (1u64 << 53) as f64
            && place.is_finite()
        {
            let row = ((place / self.estimate) as usize).min(self.count.saturating_sub(1));
            return if row > 0 && row as f64 * self.estimate > place {
                row - 1
            } else {
                row
            };
        }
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
        // Visit measured rows in order. Keep the same additions at
        // fractional boundaries and on crossing into the next block.
        let mut located = 0;
        let mut group = self.measured.together.get(&block);
        let mut sparse = group
            .is_none()
            .then(|| self.measured.separate.range(row..).peekable());
        while row + 1 < self.count {
            if row / BLOCK != block {
                block = row / BLOCK;
                located = 0;
                group = self.measured.together.get(&block);
                sparse = group
                    .is_none()
                    .then(|| self.measured.separate.range(row..).peekable());
            }
            let height = if let Some(rows) = group {
                if rows.offsets.get(located).copied() == Some((row % BLOCK) as u8) {
                    let at = located;
                    located += 1;
                    rows.heights.get(at).copied().unwrap_or(self.estimate)
                } else {
                    self.estimate
                }
            } else {
                sparse
                    .as_mut()
                    .unwrap()
                    .next_if(|(index, _)| **index == row)
                    .map_or(self.estimate, |(_, (_, h))| *h)
            };
            let end = start + height;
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
        self.measured.store(row, key, height, self.estimate);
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
        let ends = self.measured.ends();
        let shift = [0, moved].into_iter().find(|shift| {
            let mut ends = ends.iter().flatten();
            ends.all(|(row, key)| still(*row, key, *shift).is_some())
        });
        if shift == Some(0) {
            return;
        }
        let measured = std::mem::replace(&mut self.measured, Measurements::new());
        self.extra.clear();
        let estimate = self.estimate;
        measured.visit(estimate, |row, key, height| {
            let now = match shift {
                Some(shift) => at(row, shift),
                None => still(row, &key, 0).or_else(|| still(row, &key, moved)),
            };
            if let Some(now) = now {
                self.measure(now, key, height);
            }
        });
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
    fn the_point_before_an_integral_row_boundary_belongs_to_the_previous_row() {
        for estimate in [1.0, 10.0, 37.0, 56.0, 117.0] {
            let mut heights = Heights::new(estimate);
            assert_eq!(heights.row_at(0.0), 0);
            heights.change(1_000_000, |row| row);
            for row in [1, 2, 255, 256, 257, 12_343, 999_999] {
                let start = heights.start(row);
                let previous = f64::from_bits(start.to_bits() - 1);
                assert_eq!(heights.row_at(previous), row - 1);
                assert_eq!(heights.row_at(start), row);
            }
            assert_eq!(heights.row_at(heights.total()), 999_999);
        }
    }

    #[test]
    fn grouped_rows_and_isolated_rows_keep_their_order_and_exact_heights() {
        let mut heights = list(4 * BLOCK);
        let mut expected = vec![10.0; heights.count()];
        // The last row in this block is measured in isolation before
        // a contiguous run of rows promotes the block.
        for row in [2 * BLOCK - 1, 2, 3 * BLOCK + 2] {
            assert!(!heights.measure(row, row, 10.0));
        }
        for row in (BLOCK + 13..BLOCK + 51).rev() {
            assert!(!heights.measure(row, row, 10.0));
        }
        assert!(heights.measured.together[&1].heights.is_empty());
        for (row, h) in [
            (2 * BLOCK - 1, 22.25),
            (BLOCK, 0.25),
            (BLOCK + 25, 11.125),
            (2, 9.5),
            (3 * BLOCK + 2, 13.0),
        ] {
            assert!(heights.measure(row, row, h));
            expected[row] = h;
        }
        let verify = |heights: &Heights<usize>, expected: &[f64]| {
            let mut start = 0.0;
            for (row, &height) in expected.iter().enumerate() {
                assert_eq!(heights.height(row), height);
                assert_eq!(heights.start(row), start);
                assert_eq!(heights.row_at(start), row);
                start += height;
                assert_eq!(heights.row_at(start - 1.0 / 64.0), row);
            }
            assert_eq!(heights.total(), start);
        };
        verify(&heights, &expected);
        // Move the measurements through two block boundaries and back.
        let shift = BLOCK + 7;
        heights.change(expected.len() + shift, |row| row.wrapping_sub(shift));
        verify(&heights, &[vec![10.0; shift], expected.clone()].concat());
        heights.change(expected.len(), |row| row);
        verify(&heights, &expected);
    }

    #[test]
    fn visiting_rows_merges_groups_and_single_measurements_in_order() {
        let mut rows = Measurements::new();
        let mut expected = BTreeMap::new();
        for base in [0, 2 * BLOCK, 4 * BLOCK] {
            for offset in (0..BLOCK).step_by(7).rev() {
                let row = base + offset;
                rows.store(row, row, 10.0, 10.0);
                expected.insert(row, (row, 10.0));
            }
        }
        for row in [BLOCK + 3, 3 * BLOCK, 2 * BLOCK + 7, BLOCK - 1, 5 * BLOCK] {
            rows.store(row, row + 1, 9.75, 10.0);
            expected.insert(row, (row + 1, 9.75));
        }
        assert_eq!(rows.together.len(), 3);
        let mut seen = Vec::new();
        rows.visit(10.0, |row, key, value| seen.push((row, (key, value))));
        assert_eq!(seen, expected.into_iter().collect::<Vec<_>>());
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
