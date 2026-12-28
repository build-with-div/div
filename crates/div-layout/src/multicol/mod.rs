//! CSS Multi-column Layout Module Level 1 — column container and fragmentainer
//! integration with the block layout and fragmentation system.
//!
//! Ported from Blink's `ColumnLayoutAlgorithm` (`column_layout_algorithm.cc`).
//!
//! Multi-column layout (`column-count`, `column-width`) creates multiple columns
//! within a block container. Content flows from one column to the next using the
//! fragmentation system (break tokens, fragmentainer space).
//!
//! Key concepts:
//! - **`ColumnLayoutAlgorithm`**: Main entry point. Resolves column count/width,
//!   dispatches content into fragmentainer columns, and optionally balances heights.
//! - **`resolve_column_count_and_width()`**: Per CSS Multicol §3-4, resolves the
//!   used column count and width from the specified values and available space.
//! - **`layout_columns()`**: Lays out content across columns using break tokens.
//! - **`balance_columns()`**: Binary search for the minimum balanced column height.

pub(crate) mod baseline;
pub(crate) mod intrinsic;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalSize};
use div_style::{BorderStyle, Color, ColumnFill, ColumnWrap, ComputedStyle};

use crate::fragment::Fragment;
use crate::fragmentation::FragmentainerSpace;

// ── Column Rule ─────────────────────────────────────────────────────────

/// Visual rule (divider line) drawn between adjacent columns.
///
/// Corresponds to `column-rule-width`, `column-rule-style`, `column-rule-color`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnRule {
    pub width: LayoutUnit,
    pub style: BorderStyle,
    pub color: Color,
}

// ── Column Layout Algorithm ─────────────────────────────────────────────

/// Main entry point for multi-column layout.
///
/// Mirrors Blink's `ColumnLayoutAlgorithm`. Holds the resolved multicol
/// properties and drives the column fragmentation loop.
#[derive(Debug, Clone)]
pub struct ColumnLayoutAlgorithm {
    pub column_count: u32,
    pub column_width: Option<LayoutUnit>,
    pub column_height: Option<LayoutUnit>,
    pub column_gap: LayoutUnit,
    pub row_gap: LayoutUnit,
    pub column_fill: ColumnFill,
    pub column_wrap: ColumnWrap,
    pub column_rule: Option<ColumnRule>,
}

/// Result of resolving column count and width from CSS properties and
/// available inline space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedColumns {
    /// The used column count.
    pub count: u32,
    /// The used column width.
    pub width: LayoutUnit,
}

/// Result of laying out content across columns.
#[derive(Debug)]
pub struct ColumnLayoutResult {
    /// The container fragment holding all column child fragments.
    pub fragment: Fragment,
    /// Column fragments positioned inside the container.
    pub column_fragments: Vec<Fragment>,
    /// Total block size (height) of the column container.
    pub block_size: LayoutUnit,
}

// ── Resolution: column-count and column-width (CSS Multicol §3-4) ───────

/// Resolve the used column count and column width from specified CSS values
/// and the available inline size.
///
/// Implements the algorithm from CSS Multicol §3-4:
/// - If both `column-count` and `column-width` are specified:
///   `actual_count = max(1, min(count, floor((available - gap) / (width + gap))))`
/// - If only `column-count`:
///   `width = (available - (count - 1) * gap) / count`
/// - If only `column-width`:
///   `count = max(1, floor((available + gap) / (width + gap)))`
/// - If neither: defaults to 1 column filling available space.
pub fn resolve_column_count_and_width(
    specified_count: Option<u32>,
    specified_width: Option<LayoutUnit>,
    available_inline_size: LayoutUnit,
    column_gap: LayoutUnit,
) -> ResolvedColumns {
    // Clamp available size to at least zero.
    let available = if available_inline_size.raw() > 0 {
        available_inline_size
    } else {
        LayoutUnit::zero()
    };

    match (specified_count, specified_width) {
        // Both count and width specified.
        (Some(count), Some(width)) => {
            let count = count.max(1);
            let width = clamp_column_width(width);

            // How many columns of this width fit?
            let width_plus_gap = width + column_gap;
            let fitting = if width_plus_gap.raw() > 0 {
                let avail_plus_gap = available + column_gap;
                let raw_fit = avail_plus_gap.raw() / width_plus_gap.raw();
                (raw_fit as u32).max(1)
            } else {
                count
            };

            let used_count = count.min(fitting);
            let used_width = compute_column_width(available, used_count, column_gap);
            ResolvedColumns {
                count: used_count,
                width: used_width,
            }
        }

        // Only count specified; derive width.
        (Some(count), None) => {
            let count = count.max(1);
            let width = compute_column_width(available, count, column_gap);
            ResolvedColumns { count, width }
        }

        // Only width specified; derive count.
        (None, Some(width)) => {
            let width = clamp_column_width(width);
            let width_plus_gap = width + column_gap;
            let count = if width_plus_gap.raw() > 0 {
                let avail_plus_gap = available + column_gap;
                let raw_fit = avail_plus_gap.raw() / width_plus_gap.raw();
                (raw_fit as u32).max(1)
            } else {
                1
            };
            // Redistribute to fill available space.
            let used_width = compute_column_width(available, count, column_gap);
            ResolvedColumns {
                count,
                width: used_width,
            }
        }

        // Neither specified: default to 1 column.
        (None, None) => ResolvedColumns {
            count: 1,
            width: available,
        },
    }
}

/// Compute column width given available space, count, and gap.
/// `width = (available - (count - 1) * gap) / count`
fn compute_column_width(available: LayoutUnit, count: u32, gap: LayoutUnit) -> LayoutUnit {
    if count <= 1 {
        return available;
    }
    let total_gaps = gap * LayoutUnit::from_i32((count - 1) as i32);
    let remaining = available - total_gaps;
    if remaining.raw() <= 0 {
        return LayoutUnit::zero();
    }
    LayoutUnit::from_raw(remaining.raw() / count as i32)
}

/// Clamp column-width to the smallest usable fragmentainer inline size.
fn clamp_column_width(width: LayoutUnit) -> LayoutUnit {
    if width.raw() <= 0 {
        LayoutUnit::from_i32(1)
    } else {
        width
    }
}

// ── Column position computation ─────────────────────────────────────────

/// Computed inline position for each column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnPosition {
    /// Inline offset of this column from the container's content edge.
    pub inline_offset: LayoutUnit,
    /// Width of this column.
    pub width: LayoutUnit,
}

/// Calculate the inline position of each column within the container.
///
/// When `center` is false (the normal case), the remaining space
/// (`available_inline_size − total_gaps`) is distributed across columns
/// using cumulative fractions so that every sub-pixel remainder is
/// accounted for.  Column *i* gets width
/// `round(remaining*(i+1)/count) − round(remaining*i/count)`.
///
/// When `center` is true, uniform `column_width` is used and the group
/// is centered within the available space.
pub fn compute_column_positions(
    column_count: u32,
    column_width: LayoutUnit,
    column_gap: LayoutUnit,
    available_inline_size: LayoutUnit,
    center: bool,
) -> Vec<ColumnPosition> {
    if column_count == 0 {
        return Vec::new();
    }

    if center {
        // Centering mode: uniform column_width, centered within available.
        let total_width = column_width * LayoutUnit::from_i32(column_count as i32)
            + column_gap * LayoutUnit::from_i32(column_count.saturating_sub(1) as i32);
        let start_offset = if total_width < available_inline_size {
            LayoutUnit::from_raw((available_inline_size - total_width).raw() / 2)
        } else {
            LayoutUnit::zero()
        };
        let stride = column_width + column_gap;
        return (0..column_count)
            .map(|i| ColumnPosition {
                inline_offset: start_offset + stride * LayoutUnit::from_i32(i as i32),
                width: column_width,
            })
            .collect();
    }

    // Non-centered: distribute remaining space using cumulative fractions
    // so that the column widths sum to exactly (available − total_gaps).
    let total_gaps = column_gap * LayoutUnit::from_i32(column_count.saturating_sub(1) as i32);
    let remaining_raw = (available_inline_size - total_gaps).raw().max(0) as i64;
    let n = column_count as i64;

    (0..column_count)
        .map(|i| {
            let i64_i = i as i64;
            // Blink's LayoutUnit distribution rounds each cumulative edge,
            // then derives the individual widths. This keeps the group exact
            // while placing the sub-pixel remainder on the same columns as
            // Chromium (important for LCD glyph rasterization at a column
            // start).
            let rounded_edge = |numerator: i64| ((numerator + n / 2) / n) as i32;
            let left_raw = rounded_edge(remaining_raw * i64_i);
            let right_raw = rounded_edge(remaining_raw * (i64_i + 1));
            let w = right_raw - left_raw;
            let gap_offset = column_gap * LayoutUnit::from_i32(i as i32);
            ColumnPosition {
                inline_offset: LayoutUnit::from_raw(left_raw) + gap_offset,
                width: LayoutUnit::from_raw(w),
            }
        })
        .collect()
}

/// Compute the inline positions of column rules (dividers between columns).
///
/// Rules are centered in the gap between adjacent columns.
/// Returns the inline center offset for each rule (count - 1 rules).
pub fn compute_column_rule_positions(
    column_count: u32,
    column_width: LayoutUnit,
    column_gap: LayoutUnit,
) -> Vec<LayoutUnit> {
    if column_count <= 1 {
        return Vec::new();
    }
    let stride = column_width + column_gap;
    let half_gap = LayoutUnit::from_raw(column_gap.raw() / 2);
    (0..column_count - 1)
        .map(|i| column_width + stride * LayoutUnit::from_i32(i as i32) + half_gap)
        .collect()
}

// ── Column layout (fragmentainer dispatch) ──────────────────────────────

/// Lay out content across multiple columns using the fragmentation system.
///
/// Creates a `FragmentainerSpace` for each column, simulates laying out
/// content by consuming block size from each column, and advances to the
/// next column when a break is needed.
///
/// `child_block_sizes` represents the block sizes of content blocks to be
/// distributed across columns. In a full implementation this would call
/// `block_layout()` with fragmentation constraints; here we simulate the
/// fragmentation loop.
///
/// Returns the container fragment with column children.
pub fn layout_columns(
    algo: &ColumnLayoutAlgorithm,
    node_id: NodeId,
    available_inline_size: LayoutUnit,
    available_block_size: LayoutUnit,
    child_block_sizes: &[LayoutUnit],
) -> ColumnLayoutResult {
    let resolved = resolve_column_count_and_width(
        if algo.column_count > 0 {
            Some(algo.column_count)
        } else {
            None
        },
        algo.column_width,
        available_inline_size,
        algo.column_gap,
    );

    let column_height = match algo.column_fill {
        ColumnFill::Balance | ColumnFill::BalanceAll => balance_columns(
            child_block_sizes,
            &vec![false; child_block_sizes.len()],
            resolved.count,
            available_block_size,
            &vec![false; child_block_sizes.len()],
        ),
        ColumnFill::Auto => {
            if available_block_size.raw() > 0 && available_block_size.raw() < i32::MAX / 2 {
                available_block_size
            } else {
                // Fallback: sum of all content (single tall column).
                let total: i32 = child_block_sizes.iter().map(|s| s.raw()).sum();
                LayoutUnit::from_raw(total)
            }
        }
    };

    // Distribute children across columns using fragmentainer simulation.
    let positions = compute_column_positions(
        resolved.count,
        resolved.width,
        algo.column_gap,
        available_inline_size,
        false,
    );

    let mut column_fragments: Vec<Fragment> = Vec::new();
    let mut col_idx: usize = 0;
    let mut space = FragmentainerSpace::new(column_height);
    let mut child_iter = child_block_sizes.iter().peekable();
    let mut current_col_children: Vec<LayoutUnit> = Vec::new();

    while let Some(&&child_size) = child_iter.peek() {
        if col_idx >= positions.len() {
            // Overflow: more content than columns. Place remaining in last column.
            current_col_children.push(child_size);
            child_iter.next();
            continue;
        }

        if space.remaining().raw() >= child_size.raw() {
            // Child fits in the current column.
            space.consume(child_size);
            current_col_children.push(child_size);
            child_iter.next();
        } else {
            // Column is full — finalize this column and move to next.
            let col_frag = make_column_fragment(
                node_id,
                &positions[col_idx],
                column_height,
                &current_col_children,
            );
            column_fragments.push(col_frag);
            current_col_children.clear();
            col_idx += 1;
            space = FragmentainerSpace::new(column_height);
        }
    }

    // Finalize the last (or only) column.
    if !current_col_children.is_empty() || column_fragments.is_empty() {
        let pos_idx = col_idx.min(positions.len().saturating_sub(1));
        let pos = positions.get(pos_idx).copied().unwrap_or(ColumnPosition {
            inline_offset: LayoutUnit::zero(),
            width: resolved.width,
        });
        let col_frag = make_column_fragment(node_id, &pos, column_height, &current_col_children);
        column_fragments.push(col_frag);
    }

    // Build the container fragment.
    let total_inline = available_inline_size;
    let container_size = PhysicalSize::new(total_inline, column_height);
    let mut container = Fragment::new_box(node_id, container_size);

    // Re-create column fragments as children of the container.
    for cf in &column_fragments {
        let mut child = Fragment::new_box(cf.node_id, cf.size);
        child.offset = cf.offset;
        container.children.push(child);
    }

    let result_fragments: Vec<Fragment> = column_fragments;

    ColumnLayoutResult {
        fragment: container,
        column_fragments: result_fragments,
        block_size: column_height,
    }
}

/// Create a fragment representing a single column.
fn make_column_fragment(
    node_id: NodeId,
    position: &ColumnPosition,
    height: LayoutUnit,
    _child_sizes: &[LayoutUnit],
) -> Fragment {
    let size = PhysicalSize::new(position.width, height);
    let mut frag = Fragment::new_box(node_id, size);
    frag.offset = PhysicalOffset::new(position.inline_offset, LayoutUnit::zero());
    frag
}

// ── Column balancing ────────────────────────────────────────────────────

/// Binary search for the minimum column height that fits all content in the
/// given number of columns.
///
/// Algorithm:
/// 1. Start with `total_height / column_count` as initial guess.
/// 2. Iterate: if content overflows (needs more columns), increase height.
///    If it fits with room to spare, decrease height.
/// 3. Max 10 iterations for convergence guarantee.
///
/// `forced_break_before` indicates children that must start in a new column
/// due to `break-before: column` or the previous child's `break-after: column`.
/// Per CSS Fragmentation §3.4, a forced break on the very first child is
/// ignored.
///
/// Returns the balanced column height.
pub fn balance_columns(
    child_block_sizes: &[LayoutUnit],
    avoid_break_inside: &[bool],
    column_count: u32,
    max_height: LayoutUnit,
    forced_break_before: &[bool],
) -> LayoutUnit {
    // Delegate to the margin-aware version with empty margins
    // (backward-compatible: effective_sizes already include margins).
    let zeros = vec![LayoutUnit::zero(); child_block_sizes.len()];
    let no_avoid = vec![false; child_block_sizes.len()];
    balance_columns_with_margins(
        child_block_sizes,
        &zeros,
        &zeros,
        avoid_break_inside,
        column_count,
        max_height,
        forced_break_before,
        &no_avoid,
        false,
    )
}

/// The source of an adjoining self-collapsing empty chain is one margin
/// strut. Share that source between balancing, row continuation and admission;
/// column capacity does not shorten the original strut.
pub(crate) fn collapsed_empty_margin_source_extent(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    forced_break_before: &[bool],
    collapse_empty_margin_chain: bool,
) -> Option<LayoutUnit> {
    if !collapse_empty_margin_chain
        || raw_sizes.is_empty()
        || raw_sizes.iter().any(|size| *size != LayoutUnit::zero())
        || forced_break_before.iter().any(|forced| *forced)
    {
        return None;
    }
    let mut largest_positive = LayoutUnit::zero();
    let mut smallest_negative = LayoutUnit::zero();
    for margin in margins_top.iter().chain(margins_bottom.iter()) {
        largest_positive = largest_positive.max_of(*margin);
        smallest_negative = smallest_negative.min_of(*margin);
    }
    Some((largest_positive + smallest_negative).clamp_negative_to_zero())
}

/// Margin-aware column balancing. Receives raw child block sizes and separate
/// margin arrays. Margins at the top of non-first columns are truncated
/// per CSS Fragmentation §3.5.
pub fn balance_columns_with_margins(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    column_count: u32,
    max_height: LayoutUnit,
    forced_break_before: &[bool],
    avoid_break_after: &[bool],
    collapse_empty_margin_chain: bool,
) -> LayoutUnit {
    if let Some(collapsed) = collapsed_empty_margin_source_extent(
        raw_sizes,
        margins_top,
        margins_bottom,
        forced_break_before,
        collapse_empty_margin_chain,
    ) {
        // Consecutive self-collapsing empty blocks contribute one adjoining
        // margin strut, not one margin per child. The strut is fragmentable
        // content of the multicol formatting context and is therefore shared
        // across the balanced columns.
        let count = column_count.max(1) as i32;
        let balanced = if margins_top
            .iter()
            .any(|margin| *margin > LayoutUnit::zero())
        {
            // A block-start strut belongs to the empty principal box. Keep a
            // complete strut in its fragmentainer; only a trailing adjoining
            // chain with no block-start contribution is itself distributed.
            collapsed
        } else {
            LayoutUnit::from_raw((collapsed.raw() + count - 1) / count)
        };
        return if max_height.raw() > 0 && max_height.raw() < i32::MAX / 2 {
            balanced.min_of(max_height)
        } else {
            balanced
        };
    }

    if column_count <= 1 || raw_sizes.is_empty() {
        // Single column: total is sum of all sizes + collapsed margins.
        let mut total: i64 = 0;
        let mut prev_mb = LayoutUnit::zero();
        for i in 0..raw_sizes.len() {
            let mt = margins_top[i];
            let collapsed = if i == 0 { mt } else { prev_mb.max_of(mt) };
            total += (collapsed + raw_sizes[i]).raw() as i64;
            prev_mb = margins_bottom[i];
        }
        // A multicol establishes a formatting context, so the final child's
        // block-end margin cannot collapse through the container.
        total += prev_mb.raw() as i64;
        return LayoutUnit::from_raw(total as i32);
    }

    // Compute effective sizes (margin-inclusive) for total calculation.
    let effective_sizes: Vec<LayoutUnit> = {
        let mut eff = Vec::with_capacity(raw_sizes.len());
        let mut prev_mb = LayoutUnit::zero();
        for i in 0..raw_sizes.len() {
            let mt = margins_top[i];
            let collapsed = if i == 0 { mt } else { prev_mb.max_of(mt) };
            eff.push(collapsed + raw_sizes[i]);
            prev_mb = margins_bottom[i];
        }
        if let Some(last) = eff.last_mut() {
            *last = *last + prev_mb;
        }
        eff
    };

    let total_raw: i64 = effective_sizes.iter().map(|s| s.raw() as i64).sum();

    // The minimum column height must accommodate any unsplittable child.
    // For unsplittable children, the minimum height is the raw size plus
    // margin-bottom (the entire margin box must fit).  Margin-top is
    // truncated at column top.
    let hard_max_height = if max_height.raw() > 0 && max_height.raw() < i32::MAX / 2 {
        Some(max_height.raw() as i64)
    } else {
        None
    };
    let mut has_oversized_avoid = false;
    let max_unsplittable_single = raw_sizes
        .iter()
        .zip(avoid_break_inside.iter())
        .zip(margins_bottom.iter())
        .enumerate()
        .filter(|(_, ((_, &avoid), _))| avoid)
        .filter_map(|(index, ((s, _), mb))| {
            // Only the first child's block-start margin is guaranteed to
            // survive at a fragmentainer start. Later start margins may be
            // truncated when their avoid unit moves to a fresh column.
            let leading_margin = if index == 0 {
                margins_top[index].raw() as i64
            } else {
                0
            };
            let avoid_size = leading_margin + s.raw() as i64 + mb.raw() as i64;
            if hard_max_height.is_some_and(|max_height| avoid_size > max_height) {
                has_oversized_avoid = true;
                None
            } else {
                Some(avoid_size)
            }
        })
        .max()
        .unwrap_or(0);

    // CSS Fragmentation §3.2: break-after:avoid groups — consecutive children
    // linked by break-after:avoid (or equivalently break-before:avoid on the
    // next child) must stay together.  Compute the maximum group size.
    let max_avoid_group: i64 = {
        let mut max_group: i64 = 0;
        let mut group_size: i64 = 0;
        let mut in_group = false;
        for i in 0..raw_sizes.len() {
            let mt = margins_top[i];
            let margin = if in_group {
                // Within an avoid group, margins collapse between siblings.
                let prev_mb = if i > 0 {
                    margins_bottom[i - 1]
                } else {
                    LayoutUnit::zero()
                };
                prev_mb.max_of(mt).raw() as i64
            } else {
                0 // First item in group: margin truncated at column top
            };
            group_size += margin + raw_sizes[i].raw() as i64;

            let has_avoid_after = avoid_break_after.get(i).copied().unwrap_or(false);
            if has_avoid_after {
                in_group = true;
            } else {
                if in_group {
                    if !hard_max_height.is_some_and(|max_height| group_size > max_height) {
                        max_group = max_group.max(group_size);
                    }
                }
                group_size = 0;
                in_group = false;
            }
        }
        if in_group {
            if !hard_max_height.is_some_and(|max_height| group_size > max_height) {
                max_group = max_group.max(group_size);
            }
        }
        max_group
    };

    let max_unsplittable = max_unsplittable_single.max(max_avoid_group);

    // Count how many forced breaks exist (excluding the first child).
    let forced_count = forced_break_before
        .iter()
        .enumerate()
        .filter(|&(i, &f)| f && i > 0)
        .count() as u32;

    // Forced breaks create fragmentainers even when their segment count is
    // greater than the authored column count. Those are overflow columns;
    // balancing is performed across the resulting segment count rather than
    // packing later forced segments into the last regular column.
    let min_forced_height: i64 = if forced_count > 0 {
        let mut segments: Vec<i64> = Vec::new();
        let mut cur_segment: i64 = 0;
        for (i, &size) in effective_sizes.iter().enumerate() {
            let has_forced = forced_break_before.get(i).copied().unwrap_or(false) && i > 0;
            if has_forced {
                segments.push(cur_segment);
                cur_segment = 0;
            }
            cur_segment += size.raw() as i64;
        }
        segments.push(cur_segment);

        segments.iter().copied().max().unwrap_or(0)
    } else {
        0
    };

    let balancing_column_count = column_count.max(forced_count.saturating_add(1));
    let oversized_avoid_floor = if has_oversized_avoid {
        hard_max_height.unwrap_or(0)
    } else {
        0
    };
    let min_raw = ((total_raw + balancing_column_count as i64 - 1) / balancing_column_count as i64)
        .max(max_unsplittable)
        .max(min_forced_height)
        .max(oversized_avoid_floor) as i32;

    let mut lo = min_raw;
    let mut hi = if max_height.raw() > 0 && max_height.raw() < i32::MAX / 2 {
        total_raw.min(max_height.raw() as i64) as i32
    } else {
        total_raw.min(i32::MAX as i64 / 2) as i32
    };

    if lo > hi {
        hi = lo;
    }

    const MAX_ITERATIONS: u32 = 32;

    for _ in 0..MAX_ITERATIONS {
        if lo >= hi {
            break;
        }
        let mid = lo + (hi - lo) / 2;
        let needed = columns_needed_for_height_with_margins(
            raw_sizes,
            margins_top,
            margins_bottom,
            avoid_break_inside,
            LayoutUnit::from_raw(mid),
            forced_break_before,
            balancing_column_count,
            avoid_break_after,
        );
        if needed <= balancing_column_count {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }

    LayoutUnit::from_raw(lo)
}

/// Count how many columns are needed to fit all children at the given height.
/// Children with break-inside: avoid are treated as unsplittable units.
/// Children with forced_break_before always start a new column (except the
/// first). Forced segments beyond the authored count create overflow columns.
///
/// Margin-aware column counting. Truncates top margins at the start of
/// non-first columns per CSS Fragmentation §3.5.
fn columns_needed_for_height_with_margins(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    height: LayoutUnit,
    forced_break_before: &[bool],
    column_count: u32,
    avoid_break_after: &[bool],
) -> u32 {
    column_partition_with_margins(
        raw_sizes,
        margins_top,
        margins_bottom,
        avoid_break_inside,
        height,
        forced_break_before,
        column_count,
        avoid_break_after,
    )
    .0
}

/// A whole-unit preference needs a partition witness at the final height.
/// Counting alone permits real oversized avoid units to overflow a column;
/// that behavior remains valid for normal fragmentation, but does not prove fit.
pub(crate) fn columns_fit_height_with_margins(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    height: LayoutUnit,
    forced_break_before: &[bool],
    column_count: u32,
    avoid_break_after: &[bool],
) -> bool {
    let (needed, units_fit) = column_partition_with_margins(
        raw_sizes,
        margins_top,
        margins_bottom,
        avoid_break_inside,
        height,
        forced_break_before,
        column_count,
        avoid_break_after,
    );
    units_fit && needed <= column_count
}

#[derive(Clone, Copy, Debug)]
struct ColumnSourceCursor {
    child_index: usize,
    consumed_block_size: LayoutUnit,
    remaining_margin: LayoutUnit,
}

struct ColumnPartition {
    columns: u32,
    units_fit: bool,
    next_source: Option<ColumnSourceCursor>,
}

fn column_partition_with_margins(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    height: LayoutUnit,
    forced_break_before: &[bool],
    column_count: u32,
    avoid_break_after: &[bool],
) -> (u32, bool) {
    let partition = column_partition_with_margins_until(
        raw_sizes,
        margins_top,
        margins_bottom,
        avoid_break_inside,
        height,
        forced_break_before,
        column_count,
        avoid_break_after,
        None,
    );
    (partition.columns, partition.units_fit)
}

fn column_partition_with_margins_until(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    height: LayoutUnit,
    forced_break_before: &[bool],
    _column_count: u32,
    avoid_break_after: &[bool],
    stop_after_columns: Option<u32>,
) -> ColumnPartition {
    if height.raw() <= 0 {
        return ColumnPartition {
            columns: u32::MAX,
            units_fit: false,
            next_source: None,
        };
    }
    let mut columns = 1u32;
    let mut units_fit = true;
    let mut remaining = height;
    let mut prev_mb = LayoutUnit::zero();
    let mut at_column_start = true;

    for (i, &raw_size) in raw_sizes.iter().enumerate() {
        let has_forced = forced_break_before.get(i).copied().unwrap_or(false) && i > 0;
        if has_forced {
            if stop_after_columns == Some(columns) {
                return ColumnPartition {
                    columns,
                    units_fit,
                    next_source: Some(ColumnSourceCursor {
                        child_index: i,
                        consumed_block_size: LayoutUnit::zero(),
                        remaining_margin: LayoutUnit::zero(),
                    }),
                };
            }
            columns += 1;
            remaining = height;
            prev_mb = LayoutUnit::zero();
            at_column_start = true;
        }

        // CSS Fragmentation §3.5: top margin truncated at non-first column start.
        let mut margin_space = if at_column_start && columns > 1 {
            LayoutUnit::zero()
        } else if at_column_start {
            margins_top[i]
        } else {
            prev_mb.max_of(margins_top[i])
        };

        let starts_avoid_group = avoid_break_after.get(i).copied().unwrap_or(false)
            && (i == 0 || !avoid_break_after.get(i - 1).copied().unwrap_or(false));
        if starts_avoid_group && !at_column_start {
            let mut group_total = margin_space + raw_size;
            let mut j = i;
            while avoid_break_after.get(j).copied().unwrap_or(false) && j + 1 < raw_sizes.len() {
                group_total =
                    group_total + margins_bottom[j].max_of(margins_top[j + 1]) + raw_sizes[j + 1];
                j += 1;
            }
            group_total = group_total + margins_bottom[j];

            let mut fresh_group_total = raw_size;
            let mut fresh_j = i;
            while avoid_break_after.get(fresh_j).copied().unwrap_or(false)
                && fresh_j + 1 < raw_sizes.len()
            {
                fresh_group_total = fresh_group_total
                    + margins_bottom[fresh_j].max_of(margins_top[fresh_j + 1])
                    + raw_sizes[fresh_j + 1];
                fresh_j += 1;
            }
            fresh_group_total = fresh_group_total + margins_bottom[fresh_j];

            if group_total.raw() > remaining.raw() && fresh_group_total.raw() <= height.raw() {
                if stop_after_columns == Some(columns) {
                    return ColumnPartition {
                        columns,
                        units_fit,
                        next_source: Some(ColumnSourceCursor {
                            child_index: i,
                            consumed_block_size: LayoutUnit::zero(),
                            remaining_margin: LayoutUnit::zero(),
                        }),
                    };
                }
                columns += 1;
                remaining = height;
                at_column_start = true;
                margin_space = LayoutUnit::zero();
            }
        }
        let child_size = margin_space + raw_size;

        let avoid = avoid_break_inside.get(i).copied().unwrap_or(false);
        // break-after:avoid on previous child prevents starting a new column here.
        let prev_avoid_after = if i > 0 {
            avoid_break_after.get(i - 1).copied().unwrap_or(false)
        } else {
            false
        };
        if avoid {
            // Include margin-bottom in the fit check for unbreakable children:
            // the entire margin box must fit in the column.
            let avoid_size = child_size + margins_bottom[i];
            if avoid_size.raw() > remaining.raw() && !at_column_start && !prev_avoid_after {
                if stop_after_columns == Some(columns) {
                    return ColumnPartition {
                        columns,
                        units_fit,
                        next_source: Some(ColumnSourceCursor {
                            child_index: i,
                            consumed_block_size: LayoutUnit::zero(),
                            remaining_margin: LayoutUnit::zero(),
                        }),
                    };
                }
                columns += 1;
                remaining = height;
                // Re-compute margin for new column (truncated if non-first).
                let new_margin = if columns > 1 {
                    LayoutUnit::zero()
                } else {
                    margins_top[i]
                };
                let new_size = new_margin + raw_size + margins_bottom[i];
                remaining = remaining - new_size;
            } else {
                remaining = remaining - child_size;
            }
            if remaining.raw() < 0 {
                units_fit = false;
                remaining = LayoutUnit::zero();
            }
            at_column_start = false;
        } else {
            // break-after:avoid on previous child: don't start a new column.
            if prev_avoid_after {
                remaining = remaining - child_size;
                if remaining.raw() < 0 {
                    units_fit = false;
                    remaining = LayoutUnit::zero();
                }
            } else {
                let mut left = child_size;
                while left.raw() > remaining.raw() {
                    if stop_after_columns == Some(columns) {
                        let consumed_space = child_size - left + remaining;
                        return ColumnPartition {
                            columns,
                            units_fit,
                            next_source: Some(ColumnSourceCursor {
                                child_index: i,
                                consumed_block_size: (consumed_space - margin_space)
                                    .clamp_negative_to_zero()
                                    .min_of(raw_size),
                                remaining_margin: (margin_space - consumed_space)
                                    .clamp_negative_to_zero(),
                            }),
                        };
                    }
                    left = left - remaining;
                    columns += 1;
                    remaining = height;
                    // After a column break, no margin (truncated per §3.5).
                }
                remaining = remaining - left;
            }
            at_column_start = false;
        }
        prev_mb = margins_bottom[i];
    }

    // The trailing margin strut is content of the multicol formatting
    // context.  It may consume the tail of the final fragmentainer and, when
    // balancing, continue into another column just like other block-axis
    // space.
    let mut trailing = prev_mb;
    while trailing.raw() > remaining.raw() {
        if stop_after_columns == Some(columns) {
            return ColumnPartition {
                columns,
                units_fit,
                next_source: Some(ColumnSourceCursor {
                    child_index: raw_sizes.len(),
                    consumed_block_size: LayoutUnit::zero(),
                    remaining_margin: trailing - remaining,
                }),
            };
        }
        trailing = trailing - remaining;
        columns += 1;
        remaining = height;
    }

    ColumnPartition {
        columns,
        units_fit,
        next_source: None,
    }
}

/// Resolve each constrained balanced row from its remaining normal source.
/// One partition owns forced breaks, indivisible units and margin struts for
/// the ordinary count/fit query and this cursor. The caller excludes OOF flow.
pub(crate) fn balanced_outer_row_heights(
    raw_sizes: &[LayoutUnit],
    margins_top: &[LayoutUnit],
    margins_bottom: &[LayoutUnit],
    avoid_break_inside: &[bool],
    forced_break_before: &[bool],
    avoid_break_after: &[bool],
    column_count: u32,
    first_height: LayoutUnit,
    continuation_capacity: LayoutUnit,
    collapse_empty_margin_chain: bool,
) -> Option<Vec<LayoutUnit>> {
    if raw_sizes.is_empty()
        || first_height <= LayoutUnit::zero()
        || continuation_capacity <= LayoutUnit::zero()
    {
        return None;
    }
    let collapsed_source = collapsed_empty_margin_source_extent(
        raw_sizes,
        margins_top,
        margins_bottom,
        forced_break_before,
        collapse_empty_margin_chain,
    );
    let collapsed_empty_source = collapsed_source.is_some();
    // The shared empty-chain balancer keeps a leading strut whole, while
    // distributing a chain with only trailing margins across the columns.
    // Keep that source distinction after normalizing the partition operands.
    let collapsed_leading_source = collapsed_empty_source
        && margins_top
            .iter()
            .any(|margin| *margin > LayoutUnit::zero());
    let collapsed = collapsed_source.unwrap_or(LayoutUnit::zero());
    // The balancing policy represents this chain as one collapsed strut.
    // Its continuation is the same normal source, not the original margins
    // counted once again for each empty child.
    let mut sizes = if collapsed_empty_source {
        vec![collapsed]
    } else {
        raw_sizes.to_vec()
    };
    let mut top = if collapsed_empty_source {
        vec![LayoutUnit::zero()]
    } else {
        margins_top.to_vec()
    };
    let mut bottom = if collapsed_empty_source {
        vec![LayoutUnit::zero()]
    } else {
        margins_bottom.to_vec()
    };
    let mut avoid = if collapsed_empty_source {
        vec![false]
    } else {
        avoid_break_inside.to_vec()
    };
    let mut forced = if collapsed_empty_source {
        vec![false]
    } else {
        forced_break_before.to_vec()
    };
    let mut after = if collapsed_empty_source {
        vec![false]
    } else {
        avoid_break_after.to_vec()
    };
    let mut heights = Vec::new();
    loop {
        let height = if heights.is_empty() {
            first_height
        } else {
            let empty_leading_source = [LayoutUnit::zero()];
            let (balance_sizes, balance_top) = if collapsed_leading_source {
                // Preserve the shared leading-strut floor using the remaining
                // collapsed source as its block-start strut. The partition
                // below still consumes that same source exactly once.
                (empty_leading_source.as_slice(), sizes.as_slice())
            } else {
                (sizes.as_slice(), top.as_slice())
            };
            balance_columns_with_margins(
                balance_sizes,
                balance_top,
                &bottom,
                &avoid,
                column_count,
                continuation_capacity,
                &forced,
                &after,
                collapse_empty_margin_chain,
            )
            .min_of(continuation_capacity)
            .max_of(LayoutUnit::from_raw(1))
        };
        let partition = column_partition_with_margins_until(
            &sizes,
            &top,
            &bottom,
            &avoid,
            height,
            &forced,
            column_count,
            &after,
            Some(column_count.max(1)),
        );
        heights.push(height);
        let Some(cursor) = partition.next_source else {
            return Some(heights);
        };
        // Keep the existing layout path if no source progress can be proved.
        if cursor.child_index == 0
            && cursor.consumed_block_size == LayoutUnit::zero()
            && cursor.remaining_margin == top[0]
        {
            return None;
        }
        if cursor.child_index == sizes.len() {
            sizes = vec![LayoutUnit::zero()];
            top = vec![cursor.remaining_margin];
            bottom = vec![LayoutUnit::zero()];
            avoid = vec![false];
            forced = vec![false];
            after = vec![false];
        } else {
            sizes.drain(..cursor.child_index);
            top.drain(..cursor.child_index);
            bottom.drain(..cursor.child_index);
            avoid.drain(..cursor.child_index);
            forced.drain(..cursor.child_index);
            after.drain(..cursor.child_index);
            sizes[0] = (sizes[0] - cursor.consumed_block_size).clamp_negative_to_zero();
            top[0] = cursor.remaining_margin;
            forced[0] = false;
        }
    }
}

// ── Convenience: construct from ComputedStyle ───────────────────────────

/// The most columns a container is laid out with, since each takes memory
/// whether or not it has content. This many in 1024px are the narrowest
/// that layout can tell from nothing.
const MAX_COLUMNS: u32 = 1 << 16;

impl ColumnLayoutAlgorithm {
    /// Build a `ColumnLayoutAlgorithm` from a `ComputedStyle`.
    pub fn from_style(style: &ComputedStyle) -> Option<Self> {
        // A multicol container must have column-count, column-width, or
        // column-height set. CSS Multicol Level 2 column-height creates a
        // single-column fragmentainer when count/width are both auto.
        // CSS Multicol §3: column-count values less than 1 are invalid;
        // treat Some(0) the same as None (auto).
        let effective_count = style.column_count.filter(|&c| c >= 1);
        let effective_count = effective_count.map(|count| count.min(MAX_COLUMNS));
        if effective_count.is_none()
            && style.column_width.is_none()
            && style.column_height.is_none()
        {
            return None;
        }

        let column_gap = match style.column_gap {
            Some(ref len) if len.is_fixed() => LayoutUnit::from_f32(len.value()),
            Some(ref len) if len.is_percent() => {
                // Percentage column-gap resolved later against available width
                // For now store the percentage value; resolve_columns handles it.
                // Actually, percentage is against the content box of the multicol.
                // We don't have that here yet, so use 0 as placeholder.
                LayoutUnit::zero()
            }
            // Blink resolves the `normal` multicol gap from the font's used
            // pixel size. A fractional computed size (notably the UA `h3`
            // size, 18.72px at a 16px root) therefore contributes a 19px
            // gap. Keeping the unrounded computed value shifts every later
            // column by a fractional layout cell even though the same font's
            // used advance and line height are integral.
            _ => LayoutUnit::from_f32(style.font_size.round()),
        };

        let column_rule = if style.column_rule_style.has_visible_border() {
            Some(ColumnRule {
                width: LayoutUnit::from_i32(style.column_rule_width),
                style: style.column_rule_style,
                color: match style.column_rule_color {
                    div_style::StyleColor::Resolved(c) => c,
                    _ => style.color,
                },
            })
        } else {
            None
        };

        // Without `column-height` or `column-wrap` the columns stand in rows
        // only where a column around them ends. Each of its columns starts
        // with a row then, and there is no gap to leave between two.
        let has_own_rows = style.column_height.is_some() || style.column_wrap == ColumnWrap::Wrap;
        let row_gap = match style.row_gap {
            Some(ref len) if has_own_rows && len.is_fixed() => LayoutUnit::from_f32(len.value()),
            _ => LayoutUnit::zero(),
        };

        Some(Self {
            column_count: effective_count.unwrap_or(0),
            column_width: style.column_width.as_ref().and_then(|l| {
                if l.is_fixed() {
                    Some(LayoutUnit::from_f32(l.value()))
                } else {
                    None
                }
            }),
            column_height: style.column_height.as_ref().and_then(|l| {
                if l.is_fixed() {
                    Some(LayoutUnit::from_f32(l.value()).clamp_negative_to_zero())
                } else {
                    None
                }
            }),
            column_gap,
            row_gap,
            column_fill: style.column_fill,
            column_wrap: style.column_wrap,
            column_rule,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_only_count() {
        let r = resolve_column_count_and_width(
            Some(3),
            None,
            LayoutUnit::from_i32(900),
            LayoutUnit::from_i32(20),
        );
        assert_eq!(r.count, 3);
        // width = (900 - 2*20) / 3 = 860 / 3 ≈ 286
        let expected =
            LayoutUnit::from_raw((LayoutUnit::from_i32(900) - LayoutUnit::from_i32(40)).raw() / 3);
        assert_eq!(r.width, expected);
    }

    #[test]
    fn normal_gap_uses_the_font_used_pixel_size() {
        let mut style = ComputedStyle::default();
        style.update_derived(|style| {
            style.column_count = Some(2);
            style.font_size = 18.72;
        });
        let algorithm = ColumnLayoutAlgorithm::from_style(&style).unwrap();
        assert_eq!(algorithm.column_gap, LayoutUnit::from_i32(19));
    }

    #[test]
    fn resolve_only_width() {
        let r = resolve_column_count_and_width(
            None,
            Some(LayoutUnit::from_i32(200)),
            LayoutUnit::from_i32(900),
            LayoutUnit::from_i32(20),
        );
        // count = floor((900+20)/(200+20)) = floor(920/220) = floor(4.18) = 4
        assert_eq!(r.count, 4);
    }

    #[test]
    fn positions_round_cumulative_fractional_edges() {
        let positions = compute_column_positions(
            3,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
            LayoutUnit::from_raw(10),
            false,
        );
        assert_eq!(positions[0].inline_offset, LayoutUnit::from_raw(0));
        assert_eq!(positions[0].width, LayoutUnit::from_raw(3));
        assert_eq!(positions[1].inline_offset, LayoutUnit::from_raw(3));
        assert_eq!(positions[1].width, LayoutUnit::from_raw(4));
        assert_eq!(positions[2].inline_offset, LayoutUnit::from_raw(7));
        assert_eq!(positions[2].width, LayoutUnit::from_raw(3));
    }

    #[test]
    fn resolve_zero_width_uses_minimum_fragmentainer_width() {
        let r = resolve_column_count_and_width(
            None,
            Some(LayoutUnit::zero()),
            LayoutUnit::from_i32(50),
            LayoutUnit::zero(),
        );
        assert_eq!(r.count, 50);
        assert_eq!(r.width, LayoutUnit::from_i32(1));
    }

    #[test]
    fn resolve_auto_auto() {
        let r = resolve_column_count_and_width(
            None,
            None,
            LayoutUnit::from_i32(600),
            LayoutUnit::from_i32(10),
        );
        assert_eq!(r.count, 1);
        assert_eq!(r.width, LayoutUnit::from_i32(600));
    }

    #[test]
    fn balance_equal_content() {
        let children = vec![
            LayoutUnit::from_i32(100),
            LayoutUnit::from_i32(100),
            LayoutUnit::from_i32(100),
        ];
        let h = balance_columns(
            &children,
            &vec![false; 3],
            3,
            LayoutUnit::from_i32(1000),
            &vec![false; 3],
        );
        assert_eq!(h, LayoutUnit::from_i32(100));
    }

    #[test]
    fn balance_uneven_content() {
        let children = vec![
            LayoutUnit::from_i32(50),
            LayoutUnit::from_i32(80),
            LayoutUnit::from_i32(60),
            LayoutUnit::from_i32(40),
        ];
        let h = balance_columns(
            &children,
            &vec![false; 4],
            2,
            LayoutUnit::from_i32(1000),
            &vec![false; 4],
        );
        // Total = 230, 2 cols. With fragmentation:
        // col1 = 50 + 65 (first part of 80) = 115
        // col2 = 15 (remainder of 80) + 60 + 40 = 115
        assert_eq!(h, LayoutUnit::from_i32(115));
    }

    #[test]
    fn balance_collapses_adjoining_margins_of_empty_blocks() {
        let zero = LayoutUnit::zero();
        let margin = LayoutUnit::from_i32(20);
        let h = balance_columns_with_margins(
            &[zero; 3],
            &[zero; 3],
            &[margin; 3],
            &[false; 3],
            3,
            LayoutUnit::from_i32(600),
            &[false; 3],
            &[false; 3],
            true,
        );
        assert_eq!(h, LayoutUnit::from_raw((margin.raw() + 2) / 3));
    }

    #[test]
    fn balance_keeps_empty_block_start_strut_intact() {
        let zero = LayoutUnit::zero();
        let margin = LayoutUnit::from_i32(20);
        let h = balance_columns_with_margins(
            &[zero; 2],
            &[margin; 2],
            &[margin; 2],
            &[false; 2],
            2,
            LayoutUnit::from_i32(600),
            &[false; 2],
            &[false; 2],
            true,
        );
        assert_eq!(h, margin);
    }
    #[test]
    fn scalar_balancing_floor_does_not_prove_whole_units_fit_the_cap() {
        let rows = [LayoutUnit::from_i32(20); 3];
        let zero = [LayoutUnit::zero(); 3];
        let avoid = [true; 3];
        let no_break = [false; 3];
        let cap = LayoutUnit::from_i32(30);
        // The average and cap are both 30px, but three 20px whole units
        // need three columns at that height. Two whole-unit columns need 40px.
        let scalar = balance_columns_with_margins(
            &rows, &zero, &zero, &avoid, 2, cap, &no_break, &no_break, false,
        );
        assert_eq!(scalar, cap);
        assert_eq!(
            columns_needed_for_height_with_margins(
                &rows, &zero, &zero, &avoid, scalar, &no_break, 2, &no_break,
            ),
            3
        );
        assert!(!columns_fit_height_with_margins(
            &rows, &zero, &zero, &avoid, scalar, &no_break, 2, &no_break,
        ));
        assert!(columns_fit_height_with_margins(
            &rows,
            &zero,
            &zero,
            &avoid,
            LayoutUnit::from_i32(40),
            &no_break,
            2,
            &no_break,
        ));
    }

    #[test]
    fn whole_unit_witness_preserves_margin_and_forced_break_partitioning() {
        let sizes = [LayoutUnit::from_i32(10); 3];
        let zero = [LayoutUnit::zero(); 3];
        let avoid = [true; 3];
        let no_break = [false; 3];
        let margin = LayoutUnit::from_i32(5);
        let top = [margin, margin, LayoutUnit::zero()];
        let bottom = [margin, LayoutUnit::zero(), margin];
        assert!(!columns_fit_height_with_margins(
            &sizes,
            &top,
            &bottom,
            &avoid,
            LayoutUnit::from_i32(20),
            &no_break,
            2,
            &no_break,
        ));
        assert!(columns_fit_height_with_margins(
            &sizes,
            &top,
            &bottom,
            &avoid,
            LayoutUnit::from_i32(25),
            &no_break,
            2,
            &no_break,
        ));
        let forced = [false, false, true];
        assert!(!columns_fit_height_with_margins(
            &sizes,
            &zero,
            &zero,
            &avoid,
            LayoutUnit::from_i32(30),
            &forced,
            1,
            &no_break,
        ));
        assert!(columns_fit_height_with_margins(
            &sizes,
            &zero,
            &zero,
            &avoid,
            LayoutUnit::from_i32(30),
            &forced,
            2,
            &no_break,
        ));
    }

    #[test]
    fn normal_avoid_overflow_count_is_distinct_from_a_whole_unit_fit_witness() {
        let zero = LayoutUnit::zero();
        let no_break = [false; 1];
        let oversized = [LayoutUnit::from_i32(40)];
        // Actual monolithic overflow keeps its ordinary one-column count.
        // It supplies no proof that a row preference fits a 30px column.
        assert_eq!(
            columns_needed_for_height_with_margins(
                &oversized,
                &[zero],
                &[zero],
                &[true],
                LayoutUnit::from_i32(30),
                &no_break,
                1,
                &no_break,
            ),
            1
        );
        assert!(!columns_fit_height_with_margins(
            &oversized,
            &[zero],
            &[zero],
            &[true],
            LayoutUnit::from_i32(30),
            &no_break,
            1,
            &no_break,
        ));
        let linked = [LayoutUnit::from_i32(10); 3];
        let zero = [zero; 3];
        let no_break = [false; 3];
        let links = [true, true, false];
        assert!(!columns_fit_height_with_margins(
            &linked,
            &zero,
            &zero,
            &[true; 3],
            LayoutUnit::from_i32(25),
            &no_break,
            2,
            &links,
        ));
        assert!(columns_fit_height_with_margins(
            &linked,
            &zero,
            &zero,
            &[true; 3],
            LayoutUnit::from_i32(30),
            &no_break,
            2,
            &links,
        ));
    }
    #[test]
    fn constrained_rows_resume_normal_source_and_keep_break_preferences_and_margin_struts() {
        let lu = LayoutUnit::from_i32;
        let plan = |sizes: &[i32], top: &[i32], bottom: &[i32], avoid: &[bool], forced: &[bool]| {
            balanced_outer_row_heights(
                &sizes.iter().copied().map(lu).collect::<Vec<_>>(),
                &top.iter().copied().map(lu).collect::<Vec<_>>(),
                &bottom.iter().copied().map(lu).collect::<Vec<_>>(),
                avoid,
                forced,
                &vec![false; sizes.len()],
                2,
                lu(200),
                lu(200),
                false,
            )
            .unwrap()
        };
        // A long block's first declared row consumes400 source pixels. The
        // remaining200 is balanced independently, rather than kept in one200px column.
        assert_eq!(
            plan(&[600], &[0], &[0], &[false], &[false]),
            vec![lu(200), lu(100)]
        );
        // The forced boundary reserves the first column for100; only200 of
        // the next600 source fits before the real continuation row.
        assert_eq!(
            plan(
                &[100, 600],
                &[0, 0],
                &[0, 0],
                &[false, false],
                &[false, true]
            ),
            vec![lu(200), lu(200)]
        );
        // Avoided150px units remain whole; the final row cannot balance below150.
        assert_eq!(
            plan(&[150, 150, 150], &[0; 3], &[0; 3], &[true; 3], &[false; 3]),
            vec![lu(200), lu(150)]
        );
        // The first20px strut consumes capacity. The final40px strut remains
        // content of the last row, after the remaining220px normal source.
        assert_eq!(
            plan(&[600], &[20], &[40], &[false], &[false]),
            vec![lu(200), lu(130)]
        );
        assert_eq!(
            plan(&[0], &[0], &[600], &[false], &[false]),
            vec![lu(200), lu(100)]
        );
    }
    #[test]
    fn collapsed_empty_margin_chain_is_one_continuing_source_strut() {
        let lu = LayoutUnit::from_i32;
        assert_eq!(
            balanced_outer_row_heights(
                &[lu(0), lu(0)],
                &[lu(0), lu(0)],
                &[lu(600), lu(600)],
                &[false, false],
                &[false, false],
                &[false, false],
                2,
                lu(200),
                lu(200),
                true,
            )
            .unwrap(),
            vec![lu(200), lu(100)]
        );
        assert_eq!(
            balanced_outer_row_heights(
                &[lu(1000)],
                &[lu(0)],
                &[lu(0)],
                &[false],
                &[false],
                &[false],
                2,
                lu(168),
                lu(198),
                false,
            )
            .unwrap(),
            vec![lu(168), lu(198), lu(134)]
        );
    }
    #[test]
    fn collapsed_leading_and_trailing_struts_keep_the_shared_balance_discriminator() {
        let lu = LayoutUnit::from_i32;
        let rows = |leading, trailing| {
            balanced_outer_row_heights(
                &[lu(0)],
                &[lu(leading)],
                &[lu(trailing)],
                &[false],
                &[false],
                &[false],
                2,
                lu(200),
                lu(200),
                true,
            )
            .unwrap()
        };
        // Both cases contain one600px collapsed source. Its trailing-only
        // remainder balances to100px; a positive leading strut retains the
        // existing whole-strut floor, constrained by the fresh200px capacity.
        assert_eq!(rows(0, 600), vec![lu(200), lu(100)]);
        assert_eq!(rows(600, 0), vec![lu(200), lu(200)]);
    }
}
