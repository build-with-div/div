//! ExclusionSpace — tracks float exclusion areas within a BFC.
//!
//! Source: core/layout/exclusions/exclusion_space.h/cc (~2,000 lines)
//!
//! The exclusion space maintains sorted lists of left and right float
//! exclusion rectangles and provides efficient queries for:
//! - Finding layout opportunities (available inline space at a given block offset)
//! - Computing clearance offsets (block offset to clear past floats)
//! - Adding new float exclusions
//!
//! Blink uses a shelf-based algorithm for O(n) opportunity queries. This
//! implementation mirrors that approach.

use div_geometry::{BfcOffset, BfcRect, LayoutUnit};
use std::fmt;

/// Type of float exclusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionType {
    /// `float: left` — content flows to the right of this exclusion.
    Left,
    /// `float: right` — content flows to the left of this exclusion.
    Right,
}

/// A single float exclusion area within the BFC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionArea {
    /// The rectangle this float occupies in BFC coordinates.
    pub rect: BfcRect,
    /// Whether this is a left or right float.
    pub exclusion_type: ExclusionType,
}

/// A layout opportunity — a rectangular region where content can be placed
/// without overlapping any floats.
///
/// Source: Blink's `LayoutOpportunity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutOpportunity {
    /// The available rectangle in BFC coordinates.
    pub rect: BfcRect,
}

impl LayoutOpportunity {
    /// Inline size of this opportunity.
    #[inline]
    pub fn inline_size(&self) -> LayoutUnit {
        self.rect.inline_size()
    }

    /// Block size of this opportunity.
    #[inline]
    pub fn block_size(&self) -> LayoutUnit {
        self.rect.block_size()
    }
}

/// CSS `clear` property values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearType {
    None,
    Left,
    Right,
    Both,
}

/// Tracks float exclusion areas within a block formatting context.
///
/// Provides queries for finding available space (layout opportunities) at
/// any block offset, and for computing clearance offsets. Float exclusions
/// are stored as sorted rectangles and queried using a shelf-based algorithm
/// matching Blink's `ExclusionSpace`.
///
/// Source: `ExclusionSpace` in `exclusions/exclusion_space.h/cc`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExclusionSpace {
    /// Left float exclusions, sorted by block_start ascending.
    left_floats: Vec<ExclusionArea>,
    /// Right float exclusions, sorted by block_start ascending.
    right_floats: Vec<ExclusionArea>,

    /// Cached clearance offsets for efficient lookup.
    left_clear_offset: LayoutUnit,
    right_clear_offset: LayoutUnit,

    /// How many of `left_floats` and `right_floats` come before the inline
    /// content being laid out, once [`Self::begin_inline_content`] was called.
    before_inline_content: Option<(usize, usize)>,
}

impl ExclusionSpace {
    /// Create an empty exclusion space.
    pub fn new() -> Self {
        Self {
            left_floats: Vec::new(),
            right_floats: Vec::new(),
            left_clear_offset: LayoutUnit::zero(),
            right_clear_offset: LayoutUnit::zero(),
            before_inline_content: None,
        }
    }

    /// Note that the floats added from here on are inside the inline content
    /// that is laid out next.
    pub(crate) fn begin_inline_content(&mut self) {
        self.before_inline_content = Some((self.left_floats.len(), self.right_floats.len()));
    }

    /// The floats that come before the inline content: all of them unless
    /// [`Self::begin_inline_content`] was called.
    pub(crate) fn before_inline_content(&self) -> Self {
        let mut before = Self::new();
        let (left, right) = self
            .before_inline_content
            .unwrap_or((self.left_floats.len(), self.right_floats.len()));
        for float in self.left_floats[..left]
            .iter()
            .chain(&self.right_floats[..right])
        {
            before.add(float.clone());
        }
        before
    }

    /// Add a float exclusion to the space.
    ///
    /// Updates the internal sorted lists and clearance caches.
    pub fn add(&mut self, exclusion: ExclusionArea) {
        let block_end = exclusion.rect.block_end_offset();

        match exclusion.exclusion_type {
            ExclusionType::Left => {
                if block_end > self.left_clear_offset {
                    self.left_clear_offset = block_end;
                }
                self.left_floats.push(exclusion);
            }
            ExclusionType::Right => {
                if block_end > self.right_clear_offset {
                    self.right_clear_offset = block_end;
                }
                self.right_floats.push(exclusion);
            }
        }
    }

    /// Highest block-start reached by any previously placed float.
    /// CSS 2.1 forbids a later float's outer top from being above it, even
    /// when the floats occupy opposite inline sides and do not overlap.
    pub fn last_float_block_start(&self) -> LayoutUnit {
        self.left_floats
            .iter()
            .chain(&self.right_floats)
            .map(|float| float.rect.block_start_offset())
            .max()
            .unwrap_or_default()
    }

    /// Find the first layout opportunity at or below `offset` that has at
    /// least `min_inline_size` of inline space within `available_inline_size`.
    ///
    /// This implements Blink's shelf-based algorithm: scan down block offsets
    /// where float edges change, and at each shelf compute available inline
    /// space by subtracting overlapping float widths.
    pub fn find_layout_opportunity(
        &self,
        offset: &BfcOffset,
        available_inline_size: LayoutUnit,
        min_inline_size: LayoutUnit,
    ) -> LayoutOpportunity {
        let mut block_offset = offset.block_offset;

        // Collect all distinct block offsets where shelves change
        let mut shelf_edges: Vec<LayoutUnit> = Vec::new();
        shelf_edges.push(block_offset);

        for f in &self.left_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }
        for f in &self.right_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }

        shelf_edges.sort_unstable();
        shelf_edges.dedup();

        // At each shelf edge, compute available space
        for &shelf_start in &shelf_edges {
            if shelf_start < block_offset {
                continue;
            }

            let (left_edge, right_edge) =
                self.compute_edges_at(shelf_start, offset.line_offset, available_inline_size);
            let inline_space = right_edge - left_edge;

            if inline_space >= min_inline_size {
                // Find block end of this opportunity (where a new float starts)
                let block_end = self.next_float_start_after(shelf_start);

                return LayoutOpportunity {
                    rect: BfcRect::new(
                        BfcOffset::new(left_edge, shelf_start),
                        BfcOffset::new(right_edge, block_end),
                    ),
                };
            }

            block_offset = shelf_start;
        }

        // No floats obstruct — full width available below all floats
        let max_clear = if self.left_clear_offset > self.right_clear_offset {
            self.left_clear_offset
        } else {
            self.right_clear_offset
        };
        let start_block = if max_clear > block_offset {
            max_clear
        } else {
            block_offset
        };

        LayoutOpportunity {
            rect: BfcRect::new(
                BfcOffset::new(offset.line_offset, start_block),
                BfcOffset::new(
                    offset.line_offset + available_inline_size,
                    LayoutUnit::max(),
                ),
            ),
        }
    }

    /// Find a float placement shelf when its signed margin-box inline size
    /// is negative. CSS float fitting compares the signed outer width, so a
    /// sufficiently negative margin may fit even after opposing edges cross.
    /// BfcRect cannot represent that inverted interval; expose the selected
    /// physical side as a zero-width opportunity while preserving the shelf.
    pub fn find_layout_opportunity_for_float(
        &self,
        offset: &BfcOffset,
        available_inline_size: LayoutUnit,
        min_inline_size: LayoutUnit,
        is_left: bool,
    ) -> LayoutOpportunity {
        if min_inline_size >= LayoutUnit::zero() || !self.has_floats() {
            return self.find_layout_opportunity(
                offset,
                available_inline_size,
                min_inline_size.max_of(LayoutUnit::zero()),
            );
        }

        let mut block_offset = offset.block_offset;
        let mut shelf_edges = vec![block_offset];
        for float in self.left_floats.iter().chain(&self.right_floats) {
            let start = float.rect.block_start_offset();
            let end = float.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }
        shelf_edges.sort_unstable();
        shelf_edges.dedup();

        for shelf_start in shelf_edges {
            if shelf_start < block_offset {
                continue;
            }
            let (left_edge, right_edge) =
                self.compute_edges_at(shelf_start, offset.line_offset, available_inline_size);
            if right_edge - left_edge >= min_inline_size {
                let (line_start, line_end) = if right_edge >= left_edge {
                    (left_edge, right_edge)
                } else if is_left {
                    (left_edge, left_edge)
                } else {
                    (right_edge, right_edge)
                };
                return LayoutOpportunity {
                    rect: BfcRect::new(
                        BfcOffset::new(line_start, shelf_start),
                        BfcOffset::new(line_end, self.next_float_start_after(shelf_start)),
                    ),
                };
            }
            block_offset = shelf_start;
        }

        self.find_layout_opportunity(
            &BfcOffset::new(offset.line_offset, block_offset),
            available_inline_size,
            LayoutUnit::zero(),
        )
    }

    /// Find a layout opportunity where a BFC of the given block size fits
    /// without overlapping any float margin boxes across its full height.
    ///
    /// Unlike `find_layout_opportunity` which only checks one shelf level,
    /// this verifies that sufficient inline space exists at every shelf
    /// within the BFC's block extent.
    pub fn find_opportunity_for_bfc(
        &self,
        offset: &BfcOffset,
        available_inline_size: LayoutUnit,
        min_inline_size: LayoutUnit,
        bfc_block_size: LayoutUnit,
    ) -> LayoutOpportunity {
        let mut block_offset = offset.block_offset;

        // Collect all distinct block offsets where shelves change
        let mut shelf_edges: Vec<LayoutUnit> = Vec::new();
        shelf_edges.push(block_offset);

        for f in &self.left_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }
        for f in &self.right_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }

        shelf_edges.sort_unstable();
        shelf_edges.dedup();

        // At each candidate shelf, check if the BFC fits for its full height.
        'outer: for idx in 0..shelf_edges.len() {
            let shelf_start = shelf_edges[idx];
            if shelf_start < block_offset {
                continue;
            }

            let (left_edge, right_edge) =
                self.compute_edges_at(shelf_start, offset.line_offset, available_inline_size);
            let inline_space = right_edge - left_edge;

            if inline_space < min_inline_size {
                block_offset = shelf_start;
                continue;
            }

            // Verify this opportunity holds for the full BFC block extent.
            // Check every shelf edge within [shelf_start, shelf_start + bfc_block_size).
            let bfc_block_end = shelf_start + bfc_block_size;
            let mut narrowest_left = left_edge;
            let mut narrowest_right = right_edge;

            for &inner_shelf in &shelf_edges[(idx + 1)..] {
                if inner_shelf >= bfc_block_end {
                    break;
                }
                let (mut l, mut r) =
                    self.compute_edges_at(inner_shelf, offset.line_offset, available_inline_size);
                // A float without a block size that the box would lie around
                // counts as well (`float-lines-v1`, `bfc-0`).
                let is_flat_here = |float: &&ExclusionArea| {
                    float.rect.block_start_offset() == inner_shelf
                        && float.rect.block_end_offset() == inner_shelf
                };
                for float in self.left_floats.iter().filter(is_flat_here) {
                    l = l.max_of(float.rect.line_end_offset());
                }
                for float in self.right_floats.iter().filter(is_flat_here) {
                    r = r.min_of(float.rect.line_start_offset());
                }
                if l > narrowest_left {
                    narrowest_left = l;
                }
                if r < narrowest_right {
                    narrowest_right = r;
                }
            }

            let narrowest = narrowest_right - narrowest_left;
            if narrowest < min_inline_size {
                // BFC doesn't fit for its full height here; try next shelf.
                block_offset = shelf_start;
                continue 'outer;
            }

            let block_end = self.next_float_start_after(shelf_start);
            return LayoutOpportunity {
                rect: BfcRect::new(
                    BfcOffset::new(narrowest_left, shelf_start),
                    BfcOffset::new(narrowest_right, block_end),
                ),
            };
        }

        // No floats obstruct — full width available below all floats
        let max_clear = if self.left_clear_offset > self.right_clear_offset {
            self.left_clear_offset
        } else {
            self.right_clear_offset
        };
        let start_block = if max_clear > block_offset {
            max_clear
        } else {
            block_offset
        };

        LayoutOpportunity {
            rect: BfcRect::new(
                BfcOffset::new(offset.line_offset, start_block),
                BfcOffset::new(
                    offset.line_offset + available_inline_size,
                    LayoutUnit::max(),
                ),
            ),
        }
    }

    /// Find a layout opportunity for a BFC whose block size depends on the
    /// candidate inline size (for example, auto block-size from aspect-ratio).
    pub fn find_opportunity_for_auto_sized_bfc<F>(
        &self,
        offset: &BfcOffset,
        available_inline_size: LayoutUnit,
        min_inline_size: LayoutUnit,
        block_size_for_inline: F,
    ) -> LayoutOpportunity
    where
        F: Fn(LayoutUnit) -> LayoutUnit,
    {
        let mut block_offset = offset.block_offset;

        let mut shelf_edges: Vec<LayoutUnit> = Vec::new();
        shelf_edges.push(block_offset);

        for f in &self.left_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }
        for f in &self.right_floats {
            let start = f.rect.block_start_offset();
            let end = f.rect.block_end_offset();
            if end > block_offset {
                if start > block_offset {
                    shelf_edges.push(start);
                }
                shelf_edges.push(end);
            }
        }

        shelf_edges.sort_unstable();
        shelf_edges.dedup();

        'outer: for idx in 0..shelf_edges.len() {
            let shelf_start = shelf_edges[idx];
            if shelf_start < block_offset {
                continue;
            }

            let (left_edge, right_edge) =
                self.compute_edges_at(shelf_start, offset.line_offset, available_inline_size);
            let inline_space = right_edge - left_edge;

            if inline_space < min_inline_size {
                block_offset = shelf_start;
                continue;
            }

            let bfc_block_end = shelf_start + block_size_for_inline(inline_space);
            let mut narrowest_left = left_edge;
            let mut narrowest_right = right_edge;

            for &inner_shelf in &shelf_edges[(idx + 1)..] {
                if inner_shelf >= bfc_block_end {
                    break;
                }
                let (mut l, mut r) =
                    self.compute_edges_at(inner_shelf, offset.line_offset, available_inline_size);
                // A float without a block size that the box would lie around
                // counts as well (`float-lines-v1`, `bfc-0`).
                let is_flat_here = |float: &&ExclusionArea| {
                    float.rect.block_start_offset() == inner_shelf
                        && float.rect.block_end_offset() == inner_shelf
                };
                for float in self.left_floats.iter().filter(is_flat_here) {
                    l = l.max_of(float.rect.line_end_offset());
                }
                for float in self.right_floats.iter().filter(is_flat_here) {
                    r = r.min_of(float.rect.line_start_offset());
                }
                if l > narrowest_left {
                    narrowest_left = l;
                }
                if r < narrowest_right {
                    narrowest_right = r;
                }
            }

            let narrowest = narrowest_right - narrowest_left;
            if narrowest < min_inline_size
                || narrowest_left > left_edge
                || narrowest_right < right_edge
            {
                block_offset = shelf_start;
                continue 'outer;
            }

            let block_end = self.next_float_start_after(shelf_start);
            return LayoutOpportunity {
                rect: BfcRect::new(
                    BfcOffset::new(left_edge, shelf_start),
                    BfcOffset::new(right_edge, block_end),
                ),
            };
        }

        let max_clear = if self.left_clear_offset > self.right_clear_offset {
            self.left_clear_offset
        } else {
            self.right_clear_offset
        };
        let start_block = if max_clear > block_offset {
            max_clear
        } else {
            block_offset
        };

        LayoutOpportunity {
            rect: BfcRect::new(
                BfcOffset::new(offset.line_offset, start_block),
                BfcOffset::new(
                    offset.line_offset + available_inline_size,
                    LayoutUnit::max(),
                ),
            ),
        }
    }

    /// Compute the clearance offset for the given clear type.
    ///
    /// Returns the block offset below which no floats of the specified type exist.
    pub fn clearance_offset(&self, clear_type: ClearType) -> LayoutUnit {
        match clear_type {
            ClearType::None => LayoutUnit::zero(),
            ClearType::Left => self.left_clear_offset,
            ClearType::Right => self.right_clear_offset,
            ClearType::Both => {
                if self.left_clear_offset > self.right_clear_offset {
                    self.left_clear_offset
                } else {
                    self.right_clear_offset
                }
            }
        }
    }

    /// Whether this exclusion space has any floats.
    #[inline]
    pub fn has_floats(&self) -> bool {
        !self.left_floats.is_empty() || !self.right_floats.is_empty()
    }

    /// Whether a float exclusion intersects the shelf at `block_offset`.
    ///
    /// An inherited exclusion space can retain floats that ended above a
    /// cleared descendant. Those historical entries must not make the
    /// descendant use ancestor-wide float fitting rules at its new shelf.
    pub fn has_active_float_at(&self, block_offset: LayoutUnit) -> bool {
        self.left_floats
            .iter()
            .chain(&self.right_floats)
            .any(|float| {
                float.rect.block_start_offset() <= block_offset
                    && float.rect.block_end_offset() > block_offset
            })
    }

    /// Number of float exclusions tracked.
    #[inline]
    pub fn num_exclusions(&self) -> usize {
        self.left_floats.len() + self.right_floats.len()
    }

    /// Return all float exclusions (left and right) for propagation through
    /// non-BFC ancestors. Used to implement CSS 2.1 §9.5: floats participate
    /// in the nearest BFC's exclusion space, even when nested inside non-BFC
    /// wrapper blocks.
    pub fn all_exclusions(&self) -> Vec<ExclusionArea> {
        let mut result = Vec::with_capacity(self.left_floats.len() + self.right_floats.len());
        result.extend_from_slice(&self.left_floats);
        result.extend_from_slice(&self.right_floats);
        result
    }

    /// Return floats added after a child inherited its parent's exclusion
    /// space. Propagating the inherited entries again would duplicate them at
    /// each non-BFC ancestor and can give them the wrong translated offset.
    pub fn added_exclusions_since(&self, inherited: &Self) -> Vec<ExclusionArea> {
        assert!(self.left_floats.starts_with(&inherited.left_floats));
        assert!(self.right_floats.starts_with(&inherited.right_floats));
        let mut added = self.left_floats[inherited.left_floats.len()..].to_vec();
        added.extend_from_slice(&self.right_floats[inherited.right_floats.len()..]);
        added
    }

    /// Whether `rect` has positive-area overlap with any float exclusion.
    pub fn overlaps_float(&self, rect: &BfcRect) -> bool {
        self.left_floats
            .iter()
            .chain(self.right_floats.iter())
            .any(|float| rects_overlap_with_area(rect, &float.rect))
    }

    // ── Internal helpers ─────────────────────────────────────────────

    /// Compute the left and right edges of available space at a given block offset.
    fn compute_edges_at(
        &self,
        block_offset: LayoutUnit,
        bfc_line_start: LayoutUnit,
        available_inline_size: LayoutUnit,
    ) -> (LayoutUnit, LayoutUnit) {
        let mut left_edge = bfc_line_start;
        let mut right_edge = bfc_line_start + available_inline_size;

        for f in &self.left_floats {
            if f.rect.block_start_offset() <= block_offset
                && f.rect.block_end_offset() > block_offset
            {
                let float_right = f.rect.line_end_offset();
                if float_right > left_edge {
                    left_edge = float_right;
                }
            }
        }

        for f in &self.right_floats {
            if f.rect.block_start_offset() <= block_offset
                && f.rect.block_end_offset() > block_offset
            {
                let float_left = f.rect.line_start_offset();
                if float_left < right_edge {
                    right_edge = float_left;
                }
            }
        }

        (left_edge, right_edge)
    }

    /// Find the next block offset where a float edge starts after the given offset.
    fn next_float_start_after(&self, block_offset: LayoutUnit) -> LayoutUnit {
        let mut next = LayoutUnit::max();

        for f in &self.left_floats {
            let start = f.rect.block_start_offset();
            if start > block_offset && start < next {
                next = start;
            }
            let end = f.rect.block_end_offset();
            if end > block_offset && end < next {
                next = end;
            }
        }

        for f in &self.right_floats {
            let start = f.rect.block_start_offset();
            if start > block_offset && start < next {
                next = start;
            }
            let end = f.rect.block_end_offset();
            if end > block_offset && end < next {
                next = end;
            }
        }

        next
    }
}

fn rects_overlap_with_area(a: &BfcRect, b: &BfcRect) -> bool {
    let line_start = a.line_start_offset().max_of(b.line_start_offset());
    let line_end = a.line_end_offset().min_of(b.line_end_offset());
    let block_start = a.block_start_offset().max_of(b.block_start_offset());
    let block_end = a.block_end_offset().min_of(b.block_end_offset());

    line_end > line_start && block_end > block_start
}

impl Default for ExclusionSpace {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ExclusionSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ExclusionSpace(left: {}, right: {})",
            self.left_floats.len(),
            self.right_floats.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lu(v: i32) -> LayoutUnit {
        LayoutUnit::from_i32(v)
    }

    fn make_float(
        exclusion_type: ExclusionType,
        line_start: i32,
        block_start: i32,
        line_end: i32,
        block_end: i32,
    ) -> ExclusionArea {
        ExclusionArea {
            rect: BfcRect::new(
                BfcOffset::new(lu(line_start), lu(block_start)),
                BfcOffset::new(lu(line_end), lu(block_end)),
            ),
            exclusion_type,
        }
    }

    #[test]
    fn empty_space_full_opportunity() {
        let space = ExclusionSpace::new();
        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(0)), lu(800), lu(100));
        assert_eq!(opp.rect.line_start_offset(), lu(0));
        assert_eq!(opp.rect.line_end_offset(), lu(800));
        assert_eq!(opp.rect.block_start_offset(), lu(0));
    }

    #[test]
    fn left_float_reduces_inline_space() {
        let mut space = ExclusionSpace::new();
        // Left float: 0-200px wide, 0-100px tall
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 100));

        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(0)), lu(800), lu(100));
        // Content starts at line_offset 200 (after the float)
        assert_eq!(opp.rect.line_start_offset(), lu(200));
        assert_eq!(opp.rect.line_end_offset(), lu(800));
    }

    #[test]
    fn right_float_reduces_inline_space() {
        let mut space = ExclusionSpace::new();
        // Right float: 600-800px wide, 0-100px tall
        space.add(make_float(ExclusionType::Right, 600, 0, 800, 100));

        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(0)), lu(800), lu(100));
        assert_eq!(opp.rect.line_start_offset(), lu(0));
        assert_eq!(opp.rect.line_end_offset(), lu(600));
    }

    #[test]
    fn both_floats_narrow_space() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 100));
        space.add(make_float(ExclusionType::Right, 600, 0, 800, 100));

        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(0)), lu(800), lu(100));
        assert_eq!(opp.rect.line_start_offset(), lu(200));
        assert_eq!(opp.rect.line_end_offset(), lu(600));
    }

    #[test]
    fn content_drops_below_float_if_no_space() {
        let mut space = ExclusionSpace::new();
        // Float takes almost all width
        space.add(make_float(ExclusionType::Left, 0, 0, 700, 100));

        // Need 200px but only 100px available (800 - 700)
        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(0)), lu(800), lu(200));
        // Should drop below the float
        assert!(opp.rect.block_start_offset() >= lu(100));
        assert_eq!(opp.inline_size(), lu(800));
    }

    #[test]
    fn clearance_offset_left() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 150));
        assert_eq!(space.clearance_offset(ClearType::Left), lu(150));
        assert_eq!(space.clearance_offset(ClearType::Right), lu(0));
        assert_eq!(space.clearance_offset(ClearType::Both), lu(150));
    }

    #[test]
    fn clearance_offset_both() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 100));
        space.add(make_float(ExclusionType::Right, 600, 0, 800, 200));
        assert_eq!(space.clearance_offset(ClearType::Left), lu(100));
        assert_eq!(space.clearance_offset(ClearType::Right), lu(200));
        assert_eq!(space.clearance_offset(ClearType::Both), lu(200));
    }

    #[test]
    fn has_floats() {
        let mut space = ExclusionSpace::new();
        assert!(!space.has_floats());
        space.add(make_float(ExclusionType::Left, 0, 0, 100, 50));
        assert!(space.has_floats());
    }

    #[test]
    fn active_float_query_excludes_ended_shelves() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 10, 100, 50));

        assert!(!space.has_active_float_at(lu(9)));
        assert!(space.has_active_float_at(lu(10)));
        assert!(space.has_active_float_at(lu(49)));
        assert!(!space.has_active_float_at(lu(50)));
    }

    #[test]
    fn opportunity_below_expired_float() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 50));

        // At block_offset 50, float has expired
        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(50)), lu(800), lu(100));
        assert_eq!(opp.rect.line_start_offset(), lu(0));
        assert_eq!(opp.rect.line_end_offset(), lu(800));
    }

    #[test]
    fn multiple_stacked_left_floats() {
        let mut space = ExclusionSpace::new();
        space.add(make_float(ExclusionType::Left, 0, 0, 200, 100));
        space.add(make_float(ExclusionType::Left, 0, 50, 300, 150));

        // At offset 50, both floats active — wider one wins (300px)
        let opp = space.find_layout_opportunity(&BfcOffset::new(lu(0), lu(50)), lu(800), lu(100));
        assert_eq!(opp.rect.line_start_offset(), lu(300));
    }
}
