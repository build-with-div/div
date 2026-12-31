//! The check that a layout with kept results is the layout without them.
//!
//! It is compiled into tests only: into this crate's own, and into those of
//! crates that turn on `check-retained-layout` for their tests.

use div_dom::{Document, NodeId};

use crate::fragment::FragmentDetails;
use crate::{ConstraintSpace, Fragment};

/// How much the full layout of `doc` works out before it keeps results of its
/// own. The pages of the tests take less, so they are compared with nothing
/// kept at all; all but a few boxes nested on purpose.
///
/// With nothing kept, a box that measures its content and then lays it out
/// doubles the work below it, so 32 grids inside each other would take days.
pub(crate) fn unkept_work(doc: &Document) -> u64 {
    (1 << 14) + 8 * doc.node_count() as u64
}

/// Lays the document out again with nothing kept, not even within the pass,
/// and compares every value of every fragment. A page that takes more than
/// [`unkept_work`] that way is laid out with new results from there on.
///
/// # Panics
///
/// When a fragment differs, with the nodes from the root to it and the
/// fields that differ. The deepest differences come first.
#[track_caller]
pub(crate) fn assert_same_as_full_layout(
    doc: &Document,
    space: &ConstraintSpace,
    retained: &Fragment,
) {
    let mut full = {
        let _collected_items = crate::inline::collected_items::enter();
        crate::retained::keeping_nothing_until(doc, unkept_work(doc), || {
            crate::block::block_layout_with_layout(doc, doc.root(), space)
        })
    };
    crate::finalize_fragment_transforms(doc, &mut full);
    let mut differences = Vec::new();
    compare(retained, &full, &mut Vec::new(), &mut differences);
    if !differences.is_empty() {
        let shown = differences.len().min(12);
        panic!(
            "a layout with kept results differs from a full one in {} places:\n{}",
            differences.len(),
            differences[..shown].join("\n")
        );
    }
}

/// Collects the differences of two trees, descendants first.
fn compare(
    retained: &Fragment,
    full: &Fragment,
    path: &mut Vec<NodeId>,
    differences: &mut Vec<String>,
) {
    path.push(retained.node_id);
    let nodes = |fragment: &Fragment| -> Vec<NodeId> {
        fragment
            .children
            .iter()
            .map(|child| child.node_id)
            .collect()
    };
    if nodes(retained) == nodes(full) {
        for (retained, full) in retained.children.iter().zip(full.children.iter()) {
            compare(retained, full, path, differences);
        }
    } else {
        differences.push(format!(
            "{path:?}: children {:?}, in a full layout {:?}",
            nodes(retained),
            nodes(full)
        ));
    }
    let fields = different_fields(retained, full);
    if !fields.is_empty() {
        differences.push(format!("{path:?}: {}", fields.join("; ")));
    }
    path.pop();
}

/// The fields of two fragments that differ, but for their children. Every
/// field is named, so that a new one has to be added.
fn different_fields(retained: &Fragment, full: &Fragment) -> Vec<String> {
    let mut different = Vec::new();
    macro_rules! compare_fields {
        ($kind:ident { $($skip:ident: _,)* } [$($value:ident,)*] [$($text:ident,)*]) => {
            let source: &$kind = retained;
            let $kind { $($skip: _,)* $($value: _,)* $($text: _,)* } = source;
            $(if retained.$value != full.$value {
                different.push(difference(
                    stringify!($value),
                    &retained.$value,
                    &full.$value,
                ));
            })*
            $({
                // These have no equality; their text has every value.
                let (retained, full) = (&retained.$text, &full.$text);
                if format!("{retained:?}") != format!("{full:?}") {
                    different.push(difference(stringify!($text), retained, full));
                }
            })*
        };
    }
    compare_fields!(Fragment { children: _, details: _, } [
        node_id,
        kind,
        box_ownership,
        offset,
        size,
        resolved_transform,
        padding,
        border,
        margin,
        text_content,
        text_start,
        text_run_orientation,
        inherited_style,
        text_style_source,
        is_line_clamp_marker,
        baseline_offset,
        element_scrollbars,
        scroll_area,
        has_overflow_clip,
        block_axis_clip_only,
        inline_axis_clip_only,
        column_block_start_ink_overflow,
        column_block_end_ink_overflow,
        promoted_transform_uses_fragment_decoration,
        decoration_limit_preserves_inline_coverage,
        skip_box_decoration,
        ignore_border_radius,
        paint_border_after_children,
        collapsed_table_border_participant,
        is_hidden_for_paint,
        table_row_span,
        paint_zero_block_outline,
        is_block_end_decoration_marker,
        fills_fragmentainer_block_end_decoration,
        end_margin_strut,
        start_margin_strut,
        first_baseline,
        last_baseline,
        is_first_for_node,
        is_last_for_node,
        is_inline_box_fragment,
        float_resolved_bfc,
    ] [
        shape_result,
        oof_candidates,
    ]);
    compare_fields!(FragmentDetails {} [
        anonymous_layout_box,
        principal_box_rect,
        grid_tracks,
        paint_background_color_override,
        overflow_rect,
        viewport_scrollport,
        fragmentation_visual_offset,
        fragmentation_visual_offsets,
        box_geometry,
        sticky_timeline_geometry,
        positioned_fragmentation,
        promoted_transform_ancestors,
        multicol_fragmentation,
        fragmentation_writing_direction,
        decoration_paint_block_size,
        collapsed_border_segments,
        decoration_clip_rects,
        table_part,
        table_column_background_inline_offset,
        table_column_background_positioning,
        decoration_slice,
        float_exclusions,
        forced_break,
    ] [
        text_combine,
        authored_projection,
        collapsed_table_border_data,
        collapsed_table_section,
        break_token,
    ]);
    different
}

fn difference(field: &str, retained: &dyn std::fmt::Debug, full: &dyn std::fmt::Debug) -> String {
    let short = |value: &dyn std::fmt::Debug| -> String {
        format!("{value:?}").chars().take(400).collect()
    };
    format!(
        "{field} {}, in a full layout {}",
        short(retained),
        short(full)
    )
}
