//! Out-of-flow layout — CSS 2.1 §10.3.7 / §10.6.4 (absolute & fixed positioning).
//!
//! Ported from Blink's `OutOfFlowLayoutPart` (core/layout/out_of_flow_layout_part.cc).
//!
//! Absolutely and fixed positioned elements are removed from normal flow.
//! Their position and size are resolved against their containing block using
//! the constraint equations from CSS 2.1 §10.3.7 (horizontal) and §10.6.4
//! (vertical).

use crate::layout_context::LayoutDocument;
use div_dom::{Document, NodeId};
use div_geometry::{
    BoxStrut, LayoutUnit, LogicalSize, PhysicalOffset, PhysicalSize, WritingDirectionMode,
    WritingModeConverter,
};
use div_style::{BoxSizing, ComputedStyle, Direction, WritingMode};
use std::borrow::Cow;

use crate::block::{block_layout_with_layout, resolve_border, resolve_margins, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::fragment::Fragment;
use crate::intrinsic_sizing::{
    compute_intrinsic_block_sizes_with_layout, shrink_to_fit_inline_size,
};
use crate::length_resolver::{resolve_length, resolve_margin_or_padding};

/// The edge of an out-of-flow box represented by one static-position axis.
///
/// The carrier remains physical (`horizontal` and `vertical` below), while
/// start/end are interpreted in the writing direction of the static-position
/// containing block. This lets ordinary flow keep its traditional start-edge
/// anchor and lets flex layout retain center/end alignment without inspecting
/// flex style again in the generic positioned solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticPositionEdge {
    Start,
    Center,
    End,
}

/// A candidate for out-of-flow layout, collected during the in-flow pass.
///
/// When block layout encounters an absolutely or fixed positioned child, it
/// records this struct instead of laying out the child inline. After the
/// in-flow pass completes, `layout_out_of_flow_children_with_layout()` processes these.
#[derive(Debug, Clone)]
pub struct OutOfFlowCandidate {
    /// The DOM node of the out-of-flow element.
    pub node_id: NodeId,
    /// The computed style snapshot (includes position, insets, size).
    pub style: ComputedStyle,
    /// The static position — where this element would appear if `position: static`.
    pub static_position: PhysicalOffset,
    /// The horizontal margin-box edge represented by `static_position.left`.
    pub static_position_horizontal_edge: StaticPositionEdge,
    /// The vertical margin-box edge represented by `static_position.top`.
    pub static_position_vertical_edge: StaticPositionEdge,
    /// Origin of the containing-block fragment that owns this candidate.
    /// Insets resolve from this origin; static positions remain expressed in
    /// the parent coordinate space and are translated into it below.
    pub containing_block_offset: PhysicalOffset,
    /// DOM node that establishes the containing block. `NodeId::NONE` means
    /// the candidate is still bubbling toward its eventual owner.
    pub containing_block_node: NodeId,
    /// The size of the containing block (for resolving percentages and insets).
    pub containing_block_size: PhysicalSize,
    /// The border of the containing block. Used to convert from padding-edge
    /// coordinates (where abs-pos insets are measured) to the parent's
    /// border-box coordinates (where fragment offsets are stored).
    pub containing_block_border: BoxStrut,
    /// The direction of the containing block. CSS 2.1 §10.3.7 requires this
    /// (not the element's own direction) for auto-margin / over-constrained
    /// resolution.
    pub containing_block_direction: Direction,
    /// The direction of the static-position containing block (the element's
    /// direct parent in normal flow). CSS 2.1 §10.3.7 uses this (not the
    /// actual CB's direction) to decide whether to use the static-left or
    /// static-right position when left/right/width are all auto. This field
    /// is set at candidate creation time and never overwritten during bubbling.
    pub static_position_direction: Direction,
    /// Whether an inline positioned ancestor already supplied the candidate's
    /// containing-block geometry. Such candidates are resolved by the block
    /// that owns the inline formatting context without replacing that geometry.
    pub has_inline_containing_block: bool,
    /// The positioned inline ancestor that owns this candidate, when one
    /// exists.  Atomic inlines can bubble an unresolved descendant before the
    /// ancestor's first/last line-fragment geometry is known; the enclosing
    /// inline formatting context resolves this node after all lines exist.
    pub inline_containing_block_node: Option<NodeId>,
}

/// Private coordinate boundary for positioned layout.
///
/// `OutOfFlowCandidate` predates logical layout and intentionally remains a
/// physical/public data carrier.  The three directions involved in positioned
/// layout are nevertheless independent: the containing block decides which
/// physical constraint is over-constrained, the normal-flow parent decides
/// the static-position start side, and the child decides how physical resolved
/// sizes enter its logical `ConstraintSpace`.
#[derive(Debug, Clone, Copy)]
struct OutOfFlowAxisMapping {
    containing_block: WritingDirectionMode,
    static_position: WritingDirectionMode,
    child: WritingDirectionMode,
}

impl OutOfFlowAxisMapping {
    fn for_candidate(doc: &dyn LayoutDocument, candidate: &OutOfFlowCandidate) -> Self {
        let containing_block_mode = if candidate.containing_block_node.is_none() {
            WritingMode::HorizontalTb
        } else {
            doc.node(candidate.containing_block_node).style.writing_mode
        };
        let static_parent = doc.node(candidate.node_id).parent;
        let static_position_mode = if static_parent.is_none() {
            WritingMode::HorizontalTb
        } else {
            doc.node(static_parent).style.writing_mode
        };

        Self {
            // Retain the direction components captured when the candidate was
            // created/bubbled, while recovering the writing modes from the
            // resolved DOM nodes. This preserves the distinct CSS direction
            // contexts without duplicating writing-mode fields in the carrier.
            containing_block: candidate
                .containing_block_direction
                .writing_direction(containing_block_mode),
            static_position: if is_in_top_layer(doc, candidate.node_id) {
                // The `body` decides, if there is one (CSS Writing Modes 4,
                // section 8).
                let source = doc.source_document();
                let html = || source.document_element().unwrap_or(source.root());
                let writer = source.body_element().unwrap_or_else(html);
                let style = &doc.node(writer).style;
                style.direction.writing_direction(style.writing_mode)
            } else {
                candidate
                    .static_position_direction
                    .writing_direction(static_position_mode)
            },
            child: candidate
                .style
                .direction
                .writing_direction(candidate.style.writing_mode),
        }
    }

    /// Whether the physical x-axis start side is `left`.
    fn horizontal_start_is_left(direction: WritingDirectionMode) -> bool {
        if direction.is_horizontal() {
            !direction.is_rtl()
        } else {
            !direction.is_flipped_blocks()
        }
    }

    /// Whether the physical y-axis start side is `top`.
    fn vertical_start_is_top(direction: WritingDirectionMode) -> bool {
        if direction.is_horizontal() {
            true
        } else {
            !(direction.is_flipped_lines() ^ direction.is_rtl())
        }
    }

    fn containing_horizontal_start_is_left(self) -> bool {
        Self::horizontal_start_is_left(self.containing_block)
    }

    fn containing_vertical_start_is_top(self) -> bool {
        Self::vertical_start_is_top(self.containing_block)
    }

    fn static_horizontal_start_is_left(self) -> bool {
        Self::horizontal_start_is_left(self.static_position)
    }

    fn static_vertical_start_is_top(self) -> bool {
        Self::vertical_start_is_top(self.static_position)
    }

    fn child_logical_size(self, physical: PhysicalSize) -> LogicalSize {
        WritingModeConverter::new(self.child, physical).to_logical_size(physical)
    }

    fn child_constraint_space(
        self,
        available: PhysicalSize,
        percentage_resolution: PhysicalSize,
        fixed_width: bool,
        fixed_height: bool,
    ) -> ConstraintSpace {
        let available = self.child_logical_size(available);
        let percentage_resolution = self.child_logical_size(percentage_resolution);
        let mut space = ConstraintSpace::for_block_child_with_writing_direction(
            available.inline_size,
            available.block_size,
            percentage_resolution.inline_size,
            percentage_resolution.block_size,
            true,
            self.child,
        );
        if self.child.is_horizontal() {
            space.is_fixed_inline_size = fixed_width;
            space.is_fixed_block_size = fixed_height;
        } else {
            space.is_fixed_inline_size = fixed_height;
            space.is_fixed_block_size = fixed_width;
        }
        space
    }
}

/// Bias of a retained static-position edge on an increasing physical axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhysicalAxisBias {
    Start,
    Center,
    End,
}

impl PhysicalAxisBias {
    fn from_static_edge(edge: StaticPositionEdge, static_start_is_low: bool) -> Self {
        match (edge, static_start_is_low) {
            (StaticPositionEdge::Center, _) => Self::Center,
            (StaticPositionEdge::Start, true) | (StaticPositionEdge::End, false) => Self::Start,
            (StaticPositionEdge::Start, false) | (StaticPositionEdge::End, true) => Self::End,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct StaticPositionInterval {
    start: LayoutUnit,
    end: LayoutUnit,
    bias: PhysicalAxisBias,
}

impl StaticPositionInterval {
    fn new(
        anchor: LayoutUnit,
        available_size: LayoutUnit,
        edge: StaticPositionEdge,
        static_start_is_low: bool,
    ) -> Self {
        let bias = PhysicalAxisBias::from_static_edge(edge, static_start_is_low);
        let (start, end) = match bias {
            PhysicalAxisBias::Start => (anchor, available_size),
            PhysicalAxisBias::End => (LayoutUnit::zero(), anchor),
            PhysicalAxisBias::Center => {
                let half = anchor
                    .min_of(available_size - anchor)
                    .max_of(LayoutUnit::zero());
                (anchor - half, anchor + half)
            }
        };
        Self { start, end, bias }
    }

    fn size(self) -> LayoutUnit {
        (self.end - self.start).clamp_negative_to_zero()
    }

    /// Align a complete margin box in the interval and return its border edge.
    fn align_border_box(
        self,
        border_box_size: LayoutUnit,
        margin_start: LayoutUnit,
        margin_end: LayoutUnit,
    ) -> LayoutUnit {
        match self.bias {
            PhysicalAxisBias::Start => self.start + margin_start,
            PhysicalAxisBias::End => self.end - margin_end - border_box_size,
            PhysicalAxisBias::Center => {
                let margin_box_size = margin_start + border_box_size + margin_end;
                self.start + (self.size() - margin_box_size) / 2 + margin_start
            }
        }
    }
}

/// Layout all out-of-flow candidates and return positioned fragments.
///
/// This is the main entry point, equivalent to Blink's
/// `OutOfFlowLayoutPart::Run()`. For each candidate it:
/// 1. Resolves horizontal position and width (CSS 2.1 §10.3.7)
/// 2. Resolves vertical position and height (CSS 2.1 §10.6.4)
/// 3. Lays out the child with a constraint space derived from the resolved size
/// 4. Positions the resulting fragment
pub(crate) fn layout_out_of_flow_children_with_layout(
    doc: &dyn LayoutDocument,
    candidates: &[OutOfFlowCandidate],
) -> Vec<Fragment> {
    let mut fragments = Vec::with_capacity(candidates.len());

    for candidate in candidates {
        let fragment = layout_out_of_flow_child(doc, candidate);
        fragments.push(fragment);
    }

    fragments
}

/// Whether `node` is in the document's top layer.
pub(crate) fn is_in_top_layer(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    doc.source_document().is_in_top_layer(node)
}

/// Whether `container` holds the out-of-flow box `candidate` it would
/// capture. A top-layer box's containing block is the viewport's (CSS
/// Position 4, "Top Layer"), whatever its ancestors establish, so only the
/// root holds it.
pub(crate) fn held_by(doc: &dyn LayoutDocument, container: NodeId, candidate: NodeId) -> bool {
    container == doc.root() || !is_in_top_layer(doc, candidate)
}

/// Lay out the out-of-flow boxes a container holds, and the boxes inside them
/// that it holds too.
///
/// A box inside a laid-out one that needs a containing block further out (a
/// fixed or a top-layer box) comes back on that box's fragment. `hold`
/// decides whether the container takes it, and then gives it the container's
/// containing block; the others go to `bubbled`, in the container's
/// coordinates.
pub(crate) fn layout_held_children(
    doc: &dyn LayoutDocument,
    mut pending: Vec<OutOfFlowCandidate>,
    bubbled: &mut Vec<OutOfFlowCandidate>,
    hold: impl Fn(&mut OutOfFlowCandidate) -> bool,
) -> Vec<Fragment> {
    let mut fragments = Vec::new();
    while !pending.is_empty() {
        let laid_out = layout_out_of_flow_children_with_layout(doc, &pending);
        pending = Vec::new();
        for mut fragment in laid_out {
            for mut nested in std::mem::take(&mut fragment.oof_candidates) {
                nested.static_position.left += fragment.offset.left;
                nested.static_position.top += fragment.offset.top;
                if hold(&mut nested) {
                    pending.push(nested);
                } else {
                    bubbled.push(nested);
                }
            }
            fragments.push(fragment);
        }
    }
    fragments
}

/// The used width an out-of-flow box had in its first layout.
#[derive(Clone, Copy)]
struct FirstWidth {
    /// The solution of the inset equation, before `min-width` and `max-width`.
    tentative: LayoutUnit,
    /// Whether `max-width` made it smaller and nothing else depends on it.
    at_maximum: bool,
}

/// A top-layer box has no place in the flow. Where its insets are `auto`, it
/// is in the corner of the viewport where text starts (`places` in
/// `print-state-v1`).
fn at_start_of_the_viewport<'a>(
    doc: &dyn LayoutDocument,
    candidate: &'a OutOfFlowCandidate,
) -> Cow<'a, OutOfFlowCandidate> {
    if !is_in_top_layer(doc, candidate.node_id) {
        return Cow::Borrowed(candidate);
    }
    let axes = OutOfFlowAxisMapping::for_candidate(doc, candidate);
    let mut moved = candidate.clone();
    let border = &candidate.containing_block_border;
    let corner = &mut moved.static_position;
    corner.left = candidate.containing_block_offset.left + border.left;
    corner.top = candidate.containing_block_offset.top + border.top;
    if !axes.static_horizontal_start_is_left() {
        corner.left = corner.left + candidate.containing_block_size.width;
    }
    if !axes.static_vertical_start_is_top() {
        corner.top = corner.top + candidate.containing_block_size.height;
    }
    moved.static_position_horizontal_edge = StaticPositionEdge::Start;
    moved.static_position_vertical_edge = StaticPositionEdge::Start;
    Cow::Owned(moved)
}

/// Lay out a single out-of-flow child: twice when an auto scrollbar takes
/// space inside a box whose width comes from its content.
fn layout_out_of_flow_child(doc: &dyn LayoutDocument, candidate: &OutOfFlowCandidate) -> Fragment {
    let at_start = at_start_of_the_viewport(doc, candidate);
    let candidate = &*at_start;
    let in_area = crate::abspos_alignment::in_anchor_area(candidate);
    let candidate = &*in_area;
    let containing_block = OutOfFlowAxisMapping::for_candidate(doc, candidate).containing_block;
    let candidate =
        &*crate::abspos_alignment::sized_for_alignment(doc, candidate, containing_block);
    let (fragment, width) =
        layout_out_of_flow_child_with_gutter(doc, candidate, LayoutUnit::zero(), None)
            .expect("a first layout always has a result");
    let gutter = auto_scrollbar_width(doc, candidate, &fragment);
    if gutter > LayoutUnit::zero() {
        if let Some((widened, _)) =
            layout_out_of_flow_child_with_gutter(doc, candidate, gutter, Some(width))
        {
            return widened;
        }
    }
    fragment
}

/// The width an auto scrollbar took inside a shrink-to-fit box, or zero.
///
/// Intrinsic sizes count only fixed scrollbars: an auto one is found by
/// laying the box out. A box whose width comes from its content then grows
/// by that scrollbar rather than losing it from its content, as pinned
/// Chromium 147 does for a tall modal `dialog` (`width: fit-content`).
/// Horizontal writing modes only.
fn auto_scrollbar_width(
    doc: &dyn LayoutDocument,
    candidate: &OutOfFlowCandidate,
    fragment: &Fragment,
) -> LayoutUnit {
    let style = &candidate.style;
    let content_sized = style.width.is_auto() || style.width.is_content_or_intrinsic();
    if !content_sized || !style.writing_mode.is_horizontal() {
        return LayoutUnit::zero();
    }
    let Some(scrollbars) = fragment.element_scrollbars else {
        return LayoutUnit::zero();
    };
    let fixed = crate::scrollbars::intrinsic_insets(doc, candidate.node_id);
    (scrollbars.insets.left + scrollbars.insets.right - fixed.left - fixed.right)
        .clamp_negative_to_zero()
}

/// [`layout_out_of_flow_child`] with `gutter` added to the box's
/// intrinsic widths. Returns `None`, without laying the content out, when the
/// box would be no wider than in its `first` layout.
fn layout_out_of_flow_child_with_gutter(
    doc: &dyn LayoutDocument,
    candidate: &OutOfFlowCandidate,
    gutter: LayoutUnit,
    first: Option<FirstWidth>,
) -> Option<(Fragment, FirstWidth)> {
    let style = &candidate.style;
    let axes = OutOfFlowAxisMapping::for_candidate(doc, candidate);
    let cb_width = candidate.containing_block_size.width;
    let cb_height = if candidate.has_inline_containing_block
        && candidate.containing_block_size.width == LayoutUnit::zero()
        && !style.top.is_auto()
        && !style.bottom.is_auto()
    {
        // A genuinely empty positioned inline has coincident inline
        // containing-block edges in Chromium. Font metrics still give its
        // anonymous inline fragment a line-box height, but that metric is not
        // the block-axis inset basis for an abspos stretched between both
        // edges.
        LayoutUnit::zero()
    } else {
        candidate.containing_block_size.height
    };
    let cb_border = &candidate.containing_block_border;

    // Static position is in parent border-box coordinates. Convert to
    // padding-edge coordinates for the constraint equations.
    let static_left =
        candidate.static_position.left - candidate.containing_block_offset.left - cb_border.left;
    let static_top =
        candidate.static_position.top - candidate.containing_block_offset.top - cb_border.top;

    let border = resolve_border(style);
    let padding = resolve_padding(style, cb_width);

    let border_padding_h = border.left + border.right + padding.left + padding.right;
    let border_padding_v = border.top + border.bottom + padding.top + padding.bottom;
    let natural_ratio = doc
        .node(candidate.node_id)
        .replaced
        .and_then(|replaced| replaced.intrinsic_ratio)
        .filter(|(width, height)| *width > 0.0 && *height > 0.0);
    let effective_aspect_ratio = style
        .aspect_ratio
        .as_ref()
        .and_then(|ratio| {
            if ratio.auto_flag {
                natural_ratio
                    .map(|natural| div_style::AspectRatio {
                        ratio: natural,
                        auto_flag: true,
                    })
                    .or(Some(*ratio))
            } else {
                Some(*ratio)
            }
        })
        .or_else(|| {
            natural_ratio.map(|natural| div_style::AspectRatio {
                ratio: natural,
                auto_flag: true,
            })
        });

    // CSS Sizing 4 §5.1: For abspos elements with width:auto + aspect-ratio +
    // definite height, compute width from height × ratio instead of shrink-to-fit.
    // We need to know the height BEFORE resolving the horizontal axis.
    //
    // EXCEPTION: When height:auto with both top+bottom set AND both left+right
    // are also set, the width is fully determined by horizontal constraints.
    // In that case, we should resolve width first, then derive height from AR,
    // then apply max-height, and potentially re-derive width — not pre-compute
    // width from the constraint-equation height (which may be 0 when CB has no height).
    let both_horizontal_insets = !style.left.is_auto() && !style.right.is_auto();
    let ar_width_from_height = if style.width.is_auto() && effective_aspect_ratio.is_some() {
        // CSS Sizing 4 §5.1: AR applies to the box specified by box-sizing.
        let ar_uses_border_box = style.box_sizing == BoxSizing::BorderBox;

        // Height is definite if explicitly specified, or if both top+bottom are set.
        // Resolve to the box dimension that AR operates on (content-box or border-box).
        let ar_input_h = if !style.height.is_auto() && !style.height.is_fit_content() {
            let raw = resolve_length(
                &style.height,
                cb_height,
                LayoutUnit::zero(),
                LayoutUnit::zero(),
            );
            if ar_uses_border_box {
                Some(raw) // raw is already border-box
            } else {
                Some(raw) // raw is content-box (no box-sizing adjustment)
            }
        } else if !style.top.is_auto() && !style.bottom.is_auto() && !both_horizontal_insets {
            let top_val = resolve_length(
                &style.top,
                cb_height,
                LayoutUnit::zero(),
                LayoutUnit::zero(),
            );
            let bottom_val = resolve_length(
                &style.bottom,
                cb_height,
                LayoutUnit::zero(),
                LayoutUnit::zero(),
            );
            let mt = if style.margin_top.is_auto() {
                LayoutUnit::zero()
            } else {
                resolve_margin_or_padding(&style.margin_top, cb_width)
            };
            let mb = if style.margin_bottom.is_auto() {
                LayoutUnit::zero()
            } else {
                resolve_margin_or_padding(&style.margin_bottom, cb_width)
            };
            // Constraint equation always gives border-box height
            let border_box_h =
                (cb_height - top_val - bottom_val - mt - mb).clamp_negative_to_zero();
            if ar_uses_border_box {
                Some(border_box_h)
            } else {
                Some((border_box_h - border_padding_v).clamp_negative_to_zero())
            }
        } else {
            None
        };

        if let Some(h_input) = ar_input_h {
            let ar = effective_aspect_ratio.as_ref().unwrap();
            let (w, _) = crate::css_sizing::apply_aspect_ratio_with_auto(
                div_geometry::INDEFINITE_SIZE,
                h_input,
                ar,
                None,
            );
            if !w.is_indefinite() {
                // w is in the same box as h_input (content-box or border-box)
                let border_box_w = if ar_uses_border_box {
                    w
                } else {
                    w + border_padding_h
                };
                Some(border_box_w)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    // Compute shrink-to-fit width from intrinsic sizes (CSS 2.1 §10.3.7).
    // shrink-to-fit = min(max-content, max(min-content, available))
    // intrinsic sizes include border+padding, so convert to content-box.
    let mut intrinsic = compute_intrinsic_block_sizes_with_layout(doc, candidate.node_id);
    // A shrink-to-fit positioned box can have a definite block size before
    // its auto inline size is known (an authored height, or opposing block
    // insets). Percentage-height replaced descendants resolve against that
    // block size and transfer their natural ratio into the box's intrinsic
    // inline contribution.
    if axes.child.is_horizontal()
        && crate::intrinsic_sizing::has_block_dependent_replaced_descendant(doc, candidate.node_id)
        && ((!style.height.is_auto() && !style.height.is_content_or_intrinsic())
            || (style.height.is_auto() && !style.top.is_auto() && !style.bottom.is_auto()))
    {
        let (_, known_block_size, _, _) = resolve_vertical(
            style,
            cb_width,
            cb_height,
            static_top,
            candidate.static_position_vertical_edge,
            &border,
            &padding,
            axes.containing_vertical_start_is_top(),
            axes.static_vertical_start_is_top(),
        );
        let inline =
            crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_block_size_with_layout(
                doc,
                candidate.node_id,
                known_block_size,
                cb_width,
            );
        intrinsic.min_content_inline_size = inline.min;
        intrinsic.max_content_inline_size = inline.max;
    }
    let vertical_inline_formatting_context = !axes.child.is_horizontal()
        && crate::inline::algorithm::has_inline_children_with_layout(doc, candidate.node_id)
        && !crate::block::has_block_children_with_layout(doc, candidate.node_id);
    let (intrinsic_width_min, intrinsic_width_max) = if vertical_inline_formatting_context {
        // The legacy intrinsic entry point stores physical width/height for
        // block descendants, but its inline-layout probe reports line advance
        // and line thickness in inline/block slots. For a vertical IFC the
        // latter is the physical shrink-to-fit width. Replace its legacy
        // top/bottom decoration with the physical left/right decoration.
        (
            (intrinsic.min_content_block_size - border_padding_v).clamp_negative_to_zero()
                + border_padding_h,
            (intrinsic.max_content_block_size - border_padding_v).clamp_negative_to_zero()
                + border_padding_h,
        )
    } else {
        // Percentages in the padding are zero in the intrinsic sizes.
        let percentages =
            padding.inline_sum() - resolve_padding(style, LayoutUnit::zero()).inline_sum();
        (
            intrinsic.min_content_inline_size + percentages,
            intrinsic.max_content_inline_size + percentages,
        )
    };
    let vertical_fit = (!axes.child.is_horizontal()
        && doc.node(candidate.node_id).replaced.is_none()
        && effective_aspect_ratio.is_none()
        && (style.height.is_fit_content()
            || style.height.is_auto() && (style.top.is_auto() || style.bottom.is_auto())))
    .then(|| {
        let zero = LayoutUnit::zero();
        let between_insets = if style.top.is_auto() && style.bottom.is_auto() {
            StaticPositionInterval::new(
                static_top,
                cb_height,
                candidate.static_position_vertical_edge,
                axes.static_vertical_start_is_top(),
            )
            .size()
        } else {
            cb_height
                - resolve_length(&style.top, cb_height, zero, zero)
                - resolve_length(&style.bottom, cb_height, zero, zero)
        };
        let margins = resolve_margins(style, cb_width).inline_sum();
        let definite_width = if style.width.is_auto() {
            (!style.left.is_auto() && !style.right.is_auto()).then(|| {
                let insets = resolve_length(&style.left, cb_width, zero, zero)
                    + resolve_length(&style.right, cb_width, zero, zero);
                (cb_width - insets - margins).clamp_negative_to_zero()
            })
        } else {
            let width = resolve_length(
                &style.width,
                cb_width,
                div_geometry::INDEFINITE_SIZE,
                div_geometry::INDEFINITE_SIZE,
            );
            (!width.is_indefinite()).then(|| {
                if style.box_sizing == div_style::BoxSizing::BorderBox {
                    width
                } else {
                    width + border_padding_h
                }
            })
        };
        crate::vertical_out_of_flow::vertical_fit_content_size(
            doc,
            candidate.node_id,
            between_insets - resolve_margins(style, cb_width).block_sum(),
            definite_width,
            candidate.containing_block_size,
        )
    });
    let lines_width = vertical_fit.map(|size| size.width).or_else(|| {
        crate::vertical_out_of_flow::width_from_lines(
            doc,
            candidate.node_id,
            candidate.containing_block_size,
        )
    });
    let (intrinsic_width_min, intrinsic_width_max) = lines_width
        .map_or((intrinsic_width_min, intrinsic_width_max), |width| {
            (width, width)
        });
    let (intrinsic_width_min, intrinsic_width_max) =
        (intrinsic_width_min + gutter, intrinsic_width_max + gutter);
    let shrink_to_fit_max = (intrinsic_width_max - border_padding_h).clamp_negative_to_zero();
    let shrink_to_fit_min = (intrinsic_width_min - border_padding_h).clamp_negative_to_zero();

    // Resolve horizontal axis (CSS 2.1 §10.3.7)
    let cb_horizontal_start_is_left = axes.containing_horizontal_start_is_left();
    let cb_vertical_start_is_top = axes.containing_vertical_start_is_top();
    // An inline-level hypothetical box starts at the insertion cursor and
    // advances from there. In horizontal flow that cursor is its physical
    // left edge even when the surrounding paragraph is RTL (the box's
    // hypothetical right edge is cursor + its resolved width). Treating the
    // zero-width cursor itself as static-right shifts the box one full width
    // toward inline-end.
    let sp_horizontal_start_is_left = axes.static_horizontal_start_is_left()
        || (axes.static_position.is_horizontal()
            && style.display_before_blockification().is_inline_level());
    let sp_vertical_start_is_top = axes.static_vertical_start_is_top();

    // The space between the insets, without the margins, limits a fit-content
    // width (CSS Sizing 3 §2.1, CSS Position 3 §4.1). Automatic insets give it
    // from the static position. A box with vertical lines has its block size
    // here, and a replaced box one content size: nothing limits those.
    let room = || {
        let zero = LayoutUnit::zero();
        let between_insets = if style.left.is_auto() && style.right.is_auto() {
            StaticPositionInterval::new(
                static_left,
                cb_width,
                candidate.static_position_horizontal_edge,
                sp_horizontal_start_is_left,
            )
            .size()
        } else {
            cb_width
                - resolve_length(&style.left, cb_width, zero, zero)
                - resolve_length(&style.right, cb_width, zero, zero)
        };
        let margins = resolve_margins(style, cb_width).inline_sum();
        (between_insets - margins).clamp_negative_to_zero()
    };
    let fit_content_width =
        if axes.child.is_horizontal() && doc.node(candidate.node_id).replaced.is_none() {
            shrink_to_fit_inline_size(intrinsic_width_min, intrinsic_width_max, room())
        } else {
            intrinsic_width_max
        };
    // A replaced box with only a ratio takes that room, whatever its top and
    // bottom are, and its limits in both axes count through the ratio (CSS
    // 2.2, section 10.3.8; `inline-svg-places-v1`).
    let ar_width_from_height = if axes.child.is_horizontal()
        && style.height.is_auto()
        && crate::natural_sizes::fills_its_container(doc, candidate.node_id)
    {
        let space = axes.child_constraint_space(
            PhysicalSize::new(room(), div_geometry::INDEFINITE_SIZE),
            candidate.containing_block_size,
            false,
            false,
        );
        let laid_out = block_layout_with_layout(doc, candidate.node_id, &space);
        Some(laid_out.size.width)
    } else {
        ar_width_from_height
    };

    // If we have AR width-from-height, use it as a known width in the constraint equation
    // instead of shrink-to-fit.
    let (resolved_left, resolved_width_raw, resolved_margin_left, resolved_margin_right) =
        if let Some(ar_bb_width) = ar_width_from_height {
            resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                ar_bb_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        } else if style.width.is_min_content() || style.width.is_max_content() {
            // CSS Sizing 3: intrinsic keywords resolve to the element's
            // intrinsic size (border-box), then feed into the constraint equation.
            let known_bb_width = if style.width.is_min_content() {
                intrinsic_width_min
            } else {
                intrinsic_width_max
            };
            resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                known_bb_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        } else if style.width.is_fit_content() && !style.width.is_fit_content_function() {
            // Bare fit-content keyword: a known width, so auto margins and
            // insets work correctly.
            resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                fit_content_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        } else if style.width.is_fit_content_function() {
            // fit-content(X) functional notation: resolve the argument as a
            // length-percentage, then apply the fit-content formula.
            let arg_resolved = if !cb_width.is_indefinite() {
                LayoutUnit::from_f32(
                    style.width.value() / 100.0 * cb_width.to_f32() + style.width.calc_offset(),
                )
            } else {
                LayoutUnit::from_f32(style.width.calc_offset())
            };
            // fit-content(X) = min(max-content, max(min-content, X))
            let content_width = arg_resolved.clamp(shrink_to_fit_min, shrink_to_fit_max);
            let known_bb_width = content_width + border_padding_h;
            resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                known_bb_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        } else if style.display.is_table_wrapper() && style.width.is_auto() {
            // The used width of an absolutely positioned table wrapper is
            // its table shrink-to-fit width. It does not become the solution
            // variable merely because both inline insets are specified; auto
            // margins therefore center the shrink-to-fit table border box.
            resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                fit_content_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        } else {
            resolve_horizontal(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                shrink_to_fit_min,
                shrink_to_fit_max,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            )
        };
    let used_width = apply_min_max_inline(
        doc,
        candidate.node_id,
        style,
        cb_width,
        cb_height,
        resolved_width_raw,
        &border,
        &padding,
        fit_content_width,
        style.width.is_auto() || style.width.is_stretch(),
    );
    let solved_width = FirstWidth {
        tentative: resolved_width_raw,
        at_maximum: effective_aspect_ratio.is_none() && used_width < resolved_width_raw,
    };
    if first.is_some_and(|first| first.tentative == solved_width.tentative || first.at_maximum) {
        return None;
    }
    // Resolve vertical axis (CSS 2.1 §10.6.4)
    let (resolved_top, resolved_height_raw, resolved_margin_top, resolved_margin_bottom) =
        resolve_vertical(
            style,
            cb_width,
            cb_height,
            static_top,
            candidate.static_position_vertical_edge,
            &border,
            &padding,
            cb_vertical_start_is_top,
            sp_vertical_start_is_top,
        );

    // Override height for intrinsic keywords (min-content / max-content / fit-content).
    // These resolve to the element's intrinsic block size (border-box).
    // Bare fit-content is content-sized (like max-content clamped to available space),
    // NOT constraint-equation-sized like auto. This ensures margin:auto centering works.
    //
    // For a non-replaced box with horizontal lines, the min-content and
    // max-content block sizes are the block size its content takes at its
    // used inline size (CSS Sizing 3 §5.2), so lay it out at that width with
    // an indefinite block size. Measured at another width, wrapped lines
    // would not count.
    let content_block_size = |intrinsic_size: LayoutUnit| {
        if let Some(size) = vertical_fit {
            return size.height;
        }
        if !axes.child.is_horizontal() || doc.node(candidate.node_id).replaced.is_some() {
            return intrinsic_size;
        }
        let space = axes.child_constraint_space(
            PhysicalSize::new(used_width, div_geometry::INDEFINITE_SIZE),
            PhysicalSize::new(cb_width, div_geometry::INDEFINITE_SIZE),
            true,
            false,
        );
        block_layout_with_layout(doc, candidate.node_id, &space)
            .size
            .height
    };
    let (resolved_top, resolved_height_raw, resolved_margin_top, resolved_margin_bottom) =
        if style.height.is_min_content() || style.height.is_max_content() {
            let known_bb_height = if style.height.is_min_content() {
                content_block_size(intrinsic.min_content_block_size)
            } else {
                content_block_size(intrinsic.max_content_block_size)
            };
            resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                known_bb_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            )
        } else if style.height.is_fit_content() && !style.height.is_fit_content_function() {
            // Bare fit-content keyword: use max-content size as the known height.
            // This differs from auto because fit-content doesn't use the constraint
            // equation even when both top+bottom are specified.
            let known_bb_height = content_block_size(intrinsic.max_content_block_size);
            resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                known_bb_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            )
        } else if style.height.is_fit_content_function() {
            let arg_resolved = if !cb_height.is_indefinite() {
                LayoutUnit::from_f32(
                    style.height.value() / 100.0 * cb_height.to_f32() + style.height.calc_offset(),
                )
            } else {
                LayoutUnit::from_f32(style.height.calc_offset())
            };
            let content_height = arg_resolved.clamp(
                (intrinsic.min_content_block_size - border_padding_v).clamp_negative_to_zero(),
                (intrinsic.max_content_block_size - border_padding_v).clamp_negative_to_zero(),
            );
            let known_bb_height = content_height + border_padding_v;
            resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                known_bb_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            )
        } else if style.display.is_table_wrapper() && style.height.is_auto() {
            // Table wrappers retain their content-based block size in the
            // corresponding vertical constraint equation as well. Between two
            // insets it is the size at their used width; otherwise the final
            // layout supplies it.
            let known_bb_height = if style.top.is_auto() || style.bottom.is_auto() {
                intrinsic.max_content_block_size
            } else {
                content_block_size(intrinsic.max_content_block_size)
            };
            resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                known_bb_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            )
        } else {
            (
                resolved_top,
                resolved_height_raw,
                resolved_margin_top,
                resolved_margin_bottom,
            )
        };

    // CSS Sizing 4 §5.1: When height is auto and aspect-ratio is set,
    // compute height from the resolved width using the aspect ratio.
    // AR applies to the box specified by box-sizing.
    let resolved_height_raw = if style.height.is_auto() && effective_aspect_ratio.is_some() {
        let ar = effective_aspect_ratio.as_ref().unwrap();
        let ar_uses_border_box = style.box_sizing == BoxSizing::BorderBox;
        let w_input = if ar_uses_border_box {
            resolved_width_raw // AR applies to border-box
        } else {
            (resolved_width_raw - border_padding_h).clamp_negative_to_zero()
        };
        let (_, h) = crate::css_sizing::apply_aspect_ratio_with_auto(
            w_input,
            div_geometry::INDEFINITE_SIZE,
            ar,
            None,
        );
        if !h.is_indefinite() {
            if ar_uses_border_box {
                h
            } else {
                h + border_padding_v
            }
        } else {
            resolved_height_raw
        }
    } else {
        resolved_height_raw
    };

    // CSS 2.1 §10.4 / §10.7: Apply min/max constraints to the resolved size.
    // The constraint equation (§10.3.7/§10.6.4) gives a tentative width/height.
    // If that tentative value violates min/max, re-resolve the full constraint
    // equation with the clamped value treated as specified (not auto).
    let width_from_ar = style.width.is_auto() || style.width.is_stretch();
    let height_from_ar = style.height.is_auto() && effective_aspect_ratio.is_some();
    let resolved_width = apply_min_max_inline(
        doc,
        candidate.node_id,
        style,
        cb_width,
        cb_height,
        resolved_width_raw,
        &border,
        &padding,
        fit_content_width,
        width_from_ar,
    );
    let resolved_height = apply_min_max_block(
        doc,
        candidate.node_id,
        style,
        cb_width,
        cb_height,
        resolved_height_raw,
        &border,
        &padding,
        height_from_ar,
    );

    // CSS Sizing 4 §5.1: When min/max-height clamps the AR-derived height
    // AND width was derived from constraints (not from AR), re-derive width
    // from the clamped height via AR. AR applies to the box specified by box-sizing.
    let resolved_width = if resolved_height != resolved_height_raw
        && height_from_ar
        && width_from_ar
        && ar_width_from_height.is_none()
    {
        if let Some(ref ar) = effective_aspect_ratio {
            let ar_uses_border_box = style.box_sizing == BoxSizing::BorderBox;
            let h_input = if ar_uses_border_box {
                resolved_height // AR applies to border-box
            } else {
                (resolved_height - border_padding_v).clamp_negative_to_zero()
            };
            let (w, _) = crate::css_sizing::apply_aspect_ratio_with_auto(
                div_geometry::INDEFINITE_SIZE,
                h_input,
                ar,
                None,
            );
            if !w.is_indefinite() {
                let bb_w = if ar_uses_border_box {
                    w
                } else {
                    w + border_padding_h
                };
                apply_min_max_inline(
                    doc,
                    candidate.node_id,
                    style,
                    cb_width,
                    cb_height,
                    bb_w,
                    &border,
                    &padding,
                    fit_content_width,
                    true,
                )
            } else {
                resolved_width
            }
        } else {
            resolved_width
        }
    } else {
        resolved_width
    };

    // CSS 2.1 §10.4: When min/max changes the width, re-solve §10.3.7 with
    // the clamped width treated as the specified width. This is needed to
    // recompute auto margins (e.g., margin:auto centering with max-width)
    // and auto insets. For the re-solve, shrink_to_fit values are irrelevant
    // since width is now a known quantity.
    let (resolved_left, resolved_margin_left, resolved_margin_right) =
        if resolved_width != resolved_width_raw {
            let (l, _w, ml, mr) = resolve_horizontal_with_known_width(
                style,
                cb_width,
                static_left,
                candidate.static_position_horizontal_edge,
                &border,
                &padding,
                resolved_width,
                cb_horizontal_start_is_left,
                sp_horizontal_start_is_left,
            );
            (l, ml, mr)
        } else {
            (resolved_left, resolved_margin_left, resolved_margin_right)
        };

    // CSS 2.1 §10.7: When min/max changes the height, re-solve §10.6.4 with
    // the clamped height treated as the specified height.
    let (resolved_top, resolved_margin_top, resolved_margin_bottom) =
        if resolved_height != resolved_height_raw {
            let (t, _h, mt, mb) = resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                resolved_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            );
            (t, mt, mb)
        } else {
            (resolved_top, resolved_margin_top, resolved_margin_bottom)
        };

    // Detect whether height was fully determined by the constraint equation
    // (both opposing insets specified with auto height).
    let height_resolved_from_constraints =
        style.height.is_auto() && !style.top.is_auto() && !style.bottom.is_auto();
    // Height is definite if explicitly specified (not auto/fit-content/intrinsic),
    // stretch, from constraints, or derived from aspect-ratio.
    // CSS Sizing 4 §5.1: AR-derived heights are definite for layout purposes.
    let height_is_definite = (!style.height.is_auto() && !style.height.is_content_or_intrinsic())
        || style.height.is_min_content()
        || style.height.is_max_content()
        || style.height.is_fit_content()
        || style.height.is_fit_content_function()
        || height_resolved_from_constraints
        || height_from_ar;

    // The content-box width for the child constraint space
    let content_width = (resolved_width - border_padding_h).clamp_negative_to_zero();
    let content_height = (resolved_height - border_padding_v).clamp_negative_to_zero();
    let auto_static_height_available = (style.height.is_auto()
        && style.top.is_auto()
        && style.bottom.is_auto()
        && candidate.static_position_vertical_edge != StaticPositionEdge::Start)
        .then(|| {
            let interval = StaticPositionInterval::new(
                static_top,
                cb_height,
                candidate.static_position_vertical_edge,
                sp_vertical_start_is_top,
            );
            (interval.size() - resolved_margin_top - resolved_margin_bottom)
                .max_of(border_padding_v)
        });

    // CSS 2.1 §10.5: When the containing block's height is determined by the
    // constraint equation (top + bottom specified), it IS definite for percentage
    // resolution in descendants — even though style.height is auto.
    //
    // A height that comes from the content is the used size, but percentages
    // inside still resolve against an indefinite one and behave as `auto`
    // (CSS Sizing 3 §5.2.1).
    let content_sized_height = axes.child.is_horizontal() && style.height.is_content_or_intrinsic();
    let child_percentage_block_size = if height_is_definite && !content_sized_height {
        content_height
    } else {
        div_geometry::INDEFINITE_SIZE
    };

    // Create constraint space and lay out the child.
    // Pass border-box resolved_width/resolved_height as available sizes —
    // block_layout_with_layout subtracts its own border+padding to get the content area.
    // Percentages in the box's own padding resolve against the width of its
    // containing block.
    // When the height is determined by constraints (top+bottom specified, height auto),
    // signal it as fixed so descendants can resolve percentage heights against it.
    // Similarly, when height is explicitly specified, it's a fixed block size.
    //
    // Exception: when height comes from AR and min-height is auto, the element
    // can grow to fit content (CSS Sizing 4 §5.1 — non-replaced elements use
    // content height as a floor). Don't fix the block size so block_layout_with_layout
    // returns the actual content extent. block.rs already handles AR-based
    // percentage resolution for auto-height elements with AR (lines 220-257).
    let percentage_width = if axes.child.is_horizontal() {
        cb_width
    } else {
        content_width
    };
    let ar_content_floor = height_from_ar && style.min_height.is_auto();
    let fixed_block = height_is_definite && !ar_content_floor;
    // The fit-content height of a box with vertical lines is its used inline
    // size, which percentages inside resolve against.
    let vertical_fit = vertical_fit.filter(|_| !fixed_block && style.height.is_auto());
    let child_percentage_block_size = vertical_fit.map_or(child_percentage_block_size, |size| {
        (size.height - border_padding_v).clamp_negative_to_zero()
    });
    let available_block = if let Some(size) = vertical_fit {
        size.height
    } else if fixed_block || height_from_ar {
        resolved_height
    } else if !axes.child.is_horizontal() && style.height.is_auto() {
        // A vertical child's physical auto height is its logical inline size.
        // With two auto physical insets, the retained static edge supplies the
        // fit-content interval. Other static positions remain indefinite as
        // before instead of forcing the tentative zero-height equation.
        auto_static_height_available.unwrap_or(div_geometry::INDEFINITE_SIZE)
    } else {
        content_height
    };
    let mut child_space = axes.child_constraint_space(
        PhysicalSize::new(resolved_width, available_block),
        PhysicalSize::new(
            percentage_width,
            // Chromium 147 resolves the padding of a box with vertical lines
            // against the containing block's width for its own size, and
            // against the height inside of it (`content-sized-items-v1`).
            if axes.child.is_horizontal() {
                child_percentage_block_size
            } else {
                cb_height
            },
        ),
        true, // Physical width is pre-determined by the constraint equation.
        fixed_block || vertical_fit.is_some(),
    );
    child_space.is_initial_block_size_indefinite = content_sized_height;

    let mut child_fragment = block_layout_with_layout(doc, candidate.node_id, &child_space);

    // CSS 2.1 §10.3.7: The width is pre-determined by the constraint equation.
    // Exception: when width comes from AR and min-width is auto, content width
    // acts as a floor (CSS Sizing 4 §5.1 for non-replaced elements).
    let ar_content_floor_inline =
        width_from_ar && style.min_width.is_auto() && effective_aspect_ratio.is_some();
    let final_width = if ar_content_floor_inline && style.width.is_auto() {
        // Compute content extent from children's border-box positions.
        // Don't include margin-right: it can be negative due to CSS 2.1 §10.3.3
        // overconstrained adjustment when child is wider than parent.
        let content_right = child_fragment
            .children
            .iter()
            .map(|c| c.offset.left + c.size.width)
            .fold(LayoutUnit::zero(), |a, b| a.max_of(b));
        let content_extent = content_right + border.right + padding.right;
        let effective = resolved_width.max_of(content_extent);
        apply_min_max_inline(
            doc,
            candidate.node_id,
            style,
            cb_width,
            cb_height,
            effective,
            &border,
            &padding,
            fit_content_width,
            true,
        )
    } else {
        resolved_width
    };

    // CSS 2.1 §10.7: For auto-height content-sized abspos, the content height
    // must still be clamped by min-height / max-height constraints.
    // When height comes from AR with auto min-height, content is a floor.
    let final_height = if (style.height.is_auto() || style.height.is_fit_content())
        && !height_resolved_from_constraints
    {
        if ar_content_floor {
            // Non-replaced element with AR and min-height:auto — content is a
            // floor for the AR-derived height (block_layout_with_layout returned the actual
            // content extent since is_fixed_block_size was false).
            let content_h = child_fragment.size.height;
            let effective = resolved_height.max_of(content_h);
            apply_min_max_block(
                doc,
                candidate.node_id,
                style,
                cb_width,
                cb_height,
                effective,
                &border,
                &padding,
                true,
            )
        } else if height_from_ar {
            // min-height explicitly set (e.g., 0) — AR height is strict
            resolved_height
        } else {
            let content_height = child_fragment.size.height;
            apply_min_max_block(
                doc,
                candidate.node_id,
                style,
                cb_width,
                cb_height,
                content_height,
                &border,
                &padding,
                false,
            )
        }
    } else {
        resolved_height
    };

    // CSS 2.1 §10.7: When auto-height was clamped by min/max, lay the box out
    // again at the clamped height. Percentage heights inside still resolve
    // against an indefinite size, unless an aspect ratio gave the height.
    // Save the original unclamped height BEFORE relayout, because relayout
    // will produce a fragment with height == final_height, making the
    // comparison meaningless afterward.
    let original_unclamped = child_fragment.size.height;
    if (style.height.is_auto() || style.height.is_fit_content())
        && !height_resolved_from_constraints
    {
        if final_height != original_unclamped {
            let clamped_content = (final_height - border_padding_v).clamp_negative_to_zero();
            let indefinite = axes.child.is_horizontal() && !height_from_ar;
            let percentage_basis = if indefinite {
                div_geometry::INDEFINITE_SIZE
            } else {
                clamped_content
            };
            let mut relayout_space = axes.child_constraint_space(
                PhysicalSize::new(resolved_width, final_height),
                PhysicalSize::new(percentage_width, percentage_basis),
                true,
                true,
            );
            relayout_space.is_initial_block_size_indefinite = indefinite;
            child_fragment = block_layout_with_layout(doc, candidate.node_id, &relayout_space);
        }
    }

    // When the auto-height was clamped by min/max, re-solve the vertical
    // constraint equation to correctly recompute auto margins and insets.
    let (resolved_top, resolved_margin_top, resolved_margin_bottom) = if (style.height.is_auto()
        || style.height.is_fit_content())
        && !height_resolved_from_constraints
    {
        if final_height != original_unclamped {
            let (t, _h, mt, mb) = resolve_vertical_with_known_height(
                style,
                cb_width,
                cb_height,
                static_top,
                candidate.static_position_vertical_edge,
                &border,
                &padding,
                final_height,
                cb_vertical_start_is_top,
                sp_vertical_start_is_top,
            );
            (t, mt, mb)
        } else {
            (resolved_top, resolved_margin_top, resolved_margin_bottom)
        }
    } else {
        (resolved_top, resolved_margin_top, resolved_margin_bottom)
    };

    // Recompute horizontal placement if layout supplied a different final
    // width (for example an aspect-ratio content floor). Center/end static
    // edges must align the final margin box, not the tentative one.
    let (final_left, resolved_margin_left, resolved_margin_right) = if final_width != resolved_width
        && candidate.static_position_horizontal_edge != StaticPositionEdge::Start
    {
        let (left, _width, margin_left, margin_right) = resolve_horizontal_with_known_width(
            style,
            cb_width,
            static_left,
            candidate.static_position_horizontal_edge,
            &border,
            &padding,
            final_width,
            cb_horizontal_start_is_left,
            sp_horizontal_start_is_left,
        );
        (left, margin_left, margin_right)
    } else {
        (resolved_left, resolved_margin_left, resolved_margin_right)
    };

    // Recompute top when height was auto-sized (content-determined) and the
    // vertical constraint equation has a top:auto + bottom:specified pattern.
    // Note: if min/max clamped the auto-height, resolved_top was already
    // re-solved above via resolve_vertical_with_known_height.
    let final_top = if (style.height.is_auto() || style.height.is_fit_content())
        && !height_resolved_from_constraints
        && final_height == child_fragment.size.height
    // was NOT clamped by min/max
    {
        if style.top.is_auto()
            && style.bottom.is_auto()
            && candidate.static_position_vertical_edge != StaticPositionEdge::Start
        {
            // The tentative auto-height equation cannot position a completed
            // center/end margin box. Re-apply the retained edge after layout
            // reveals the final physical height.
            StaticPositionInterval::new(
                static_top,
                cb_height,
                candidate.static_position_vertical_edge,
                sp_vertical_start_is_top,
            )
            .align_border_box(
                final_height,
                resolved_margin_top,
                resolved_margin_bottom,
            )
        } else if style.display_before_blockification().is_inline_level()
            && style.top.is_auto()
            && style.bottom.is_auto()
            && !sp_vertical_start_is_top
        {
            // Preserve the completed hypothetical inline box's legacy
            // physical end-edge affinity for ordinary start static positions.
            static_top - resolved_margin_bottom - final_height
        } else if style.top.is_auto() && !style.bottom.is_auto() {
            let zero = LayoutUnit::zero();
            let bottom_val = resolve_length(&style.bottom, cb_height, zero, zero);
            let mb = resolved_margin_bottom;
            // CSS 2.1 §10.6.4: top + mt + height + mb + bottom = cb_height
            // Solving: top = cb_height - bottom - mb - height - mt
            // Border-edge position = top + mt = cb_height - bottom - mb - height
            cb_height - bottom_val - mb - final_height
        } else {
            resolved_top
        }
    } else {
        resolved_top
    };

    child_fragment.size = PhysicalSize::new(final_width, final_height);
    // CSS 2.1 §10.3.7/§10.6.4: insets are measured from the containing block's
    // padding edge. Fragment offsets are in the parent's border-box coordinates.
    // Add the containing block's border to convert from padding-edge to border-box.
    let cb_border = &candidate.containing_block_border;
    let alignment = crate::abspos_alignment::inset_alignment_shift(
        doc,
        candidate,
        OutOfFlowAxisMapping::for_candidate(doc, candidate).containing_block,
        child_fragment.size,
        &BoxStrut::new(
            resolved_margin_top,
            resolved_margin_right,
            resolved_margin_bottom,
            resolved_margin_left,
        ),
    );
    child_fragment.offset = PhysicalOffset::new(
        final_left + cb_border.left + candidate.containing_block_offset.left + alignment.left,
        final_top + cb_border.top + candidate.containing_block_offset.top + alignment.top,
    );
    child_fragment.positioned_fragmentation = Some(crate::fragment::PositionedFragmentationData {
        static_position: candidate.static_position,
        static_position_horizontal_edge: candidate.static_position_horizontal_edge,
        static_position_vertical_edge: candidate.static_position_vertical_edge,
        containing_block_offset: candidate.containing_block_offset,
        containing_block_node: candidate.containing_block_node,
        containing_block_size: candidate.containing_block_size,
        has_inline_containing_block: candidate.has_inline_containing_block,
        inline_containing_block_node: candidate.inline_containing_block_node,
        block_in_inline_static_advance: LayoutUnit::zero(),
        visual_offset: PhysicalOffset::zero(),
        continuation_visual_offset: PhysicalOffset::zero(),
        transform_containing_block_source_offset: None,
        fragmentainer_index: None,
        split_containing_block_source_offset: None,
    });
    child_fragment.border = border;
    child_fragment.padding = padding;
    child_fragment.margin = BoxStrut::new(
        resolved_margin_top,
        resolved_margin_right,
        resolved_margin_bottom,
        resolved_margin_left,
    );

    Some((child_fragment, solved_width))
}

/// Resolve horizontal position and width per CSS 2.1 §10.3.7.
///
/// The constraint equation for absolutely positioned, non-replaced elements:
///
///   left + margin_left + border_left + padding_left + width +
///   padding_right + border_right + margin_right + right = CB_width
///
/// `shrink_to_fit_min` and `shrink_to_fit_max` are content-box values
/// (intrinsic sizes with border+padding subtracted).
///
/// Returns `(left, border_box_width, margin_left, margin_right)`.
fn resolve_horizontal(
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    static_left: LayoutUnit,
    static_edge: StaticPositionEdge,
    border: &BoxStrut,
    padding: &BoxStrut,
    shrink_to_fit_min: LayoutUnit,
    shrink_to_fit_max: LayoutUnit,
    cb_start_is_left: bool,
    sp_start_is_left: bool,
) -> (LayoutUnit, LayoutUnit, LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();

    let border_padding_h = border.left + border.right + padding.left + padding.right;

    // Resolve specified values (auto remains as a sentinel)
    let left_auto = style.left.is_auto();
    let right_auto = style.right.is_auto();
    let width_stretch = style.width.is_stretch();
    // CSS Sizing 3 §4.1: fit-content for OOF width uses shrink-to-fit, same as auto.
    let width_auto = style.width.is_auto() || style.width.is_fit_content();

    let left_val = if left_auto {
        zero
    } else {
        resolve_length(&style.left, cb_width, zero, zero)
    };
    let right_val = if right_auto {
        zero
    } else {
        resolve_length(&style.right, cb_width, zero, zero)
    };
    // Resolve width and convert to border-box, accounting for box-sizing.
    let (_width_val, border_box_from_specified) = if width_auto {
        (zero, zero)
    } else {
        let raw = resolve_length(&style.width, cb_width, zero, zero);
        if style.box_sizing == BoxSizing::BorderBox {
            // width is already border-box — content-width = width - bp
            let content = (raw - border_padding_h).clamp_negative_to_zero();
            (content, raw.max_of(border_padding_h))
        } else {
            (raw, raw + border_padding_h)
        }
    };

    // Resolve margins — auto margins are handled specially below
    let margin_left_auto = style.margin_left.is_auto();
    let margin_right_auto = style.margin_right.is_auto();
    let margin_left_val = if margin_left_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_left, cb_width)
    };
    let margin_right_val = if margin_right_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_right, cb_width)
    };

    // CSS 2.1 §10.3.7: Determine which values are auto and solve the equation.

    if !left_auto && !width_auto && !width_stretch && !right_auto {
        // ── Case 1: None are auto — possibly over-constrained ────────
        let border_box_width = border_box_from_specified;

        if margin_left_auto && margin_right_auto {
            // Auto margins absorb remaining space (centering)
            let remaining = cb_width - left_val - right_val - border_box_width;
            if remaining >= zero {
                let half = remaining / 2;
                return (left_val + half, border_box_width, half, remaining - half);
            } else {
                // Negative available space: per CSS 2.1 §10.3.7,
                // Use containing block's direction (not element's).
                // LTR → margin-left=0, margin-right absorbs the deficit.
                // RTL → margin-right=0, margin-left absorbs the deficit.
                if !cb_start_is_left {
                    return (left_val + remaining, border_box_width, remaining, zero);
                } else {
                    return (left_val, border_box_width, zero, remaining);
                }
            }
        }

        if margin_left_auto {
            let ml = cb_width - left_val - right_val - border_box_width - margin_right_val;
            return (left_val + ml, border_box_width, ml, margin_right_val);
        }

        if margin_right_auto {
            let mr = cb_width - left_val - right_val - border_box_width - margin_left_val;
            return (
                left_val + margin_left_val,
                border_box_width,
                margin_left_val,
                mr,
            );
        }

        // Over-constrained: all specified including margins
        // Use containing block's direction: LTR ignores right, RTL ignores left.
        if !cb_start_is_left {
            // Ignore left, recompute it
            let new_left =
                cb_width - right_val - margin_left_val - border_box_width - margin_right_val;
            return (
                new_left + margin_left_val,
                border_box_width,
                margin_left_val,
                margin_right_val,
            );
        } else {
            // Ignore right (LTR default)
            return (
                left_val + margin_left_val,
                border_box_width,
                margin_left_val,
                margin_right_val,
            );
        }
    }

    // For the remaining cases, treat auto margins as zero
    let ml = if margin_left_auto {
        zero
    } else {
        margin_left_val
    };
    let mr = if margin_right_auto {
        zero
    } else {
        margin_right_val
    };
    let static_interval =
        StaticPositionInterval::new(static_left, cb_width, static_edge, sp_start_is_left);

    // CSS Sizing 4: width: stretch fills the available space in the CB.
    // With both insets auto, use the static-position side just like the
    // corresponding auto-width positioned layout equation.
    if width_stretch {
        if left_auto && right_auto {
            let content_width =
                (static_interval.size() - ml - mr - border_padding_h).clamp_negative_to_zero();
            let border_box_width = content_width + border_padding_h;
            let left = static_interval.align_border_box(border_box_width, ml, mr);
            return (left, border_box_width, ml, mr);
        }
        let l = if left_auto && right_auto && sp_start_is_left {
            static_left
        } else if left_auto {
            zero
        } else {
            left_val
        };
        let r = if right_auto { zero } else { right_val };
        let content_width =
            (cb_width - l - r - ml - mr - border_padding_h).clamp_negative_to_zero();
        let border_box_width = content_width + border_padding_h;
        if left_auto && right_auto && !sp_start_is_left {
            let static_right = cb_width - static_left;
            let left = cb_width - static_right - mr - border_box_width - ml;
            return (left + ml, border_box_width, ml, mr);
        }
        return (l + ml, border_box_width, ml, mr);
    }

    if width_auto && left_auto && right_auto {
        // All three auto: derive the available interval from the retained
        // static edge, shrink-to-fit inside it, then align the complete margin
        // box using the same edge bias.
        let available =
            (static_interval.size() - ml - mr - border_padding_h).clamp_negative_to_zero();
        let width = shrink_to_fit_max.min_of(shrink_to_fit_min.max_of(available));
        let border_box_width = width + border_padding_h;
        let left = static_interval.align_border_box(border_box_width, ml, mr);
        return (left, border_box_width, ml, mr);
    }

    if width_auto && left_auto {
        // left and width auto, right specified
        // Shrink-to-fit width, then left = CB - right - margins - width
        let available =
            (cb_width - right_val - ml - mr - border_padding_h).clamp_negative_to_zero();
        let width = shrink_to_fit_max.min_of(shrink_to_fit_min.max_of(available));
        let border_box_width = width + border_padding_h;
        let left = cb_width - right_val - mr - border_box_width - ml;
        return (left + ml, border_box_width, ml, mr);
    }

    if width_auto && right_auto {
        // width and right auto, left specified
        // Shrink-to-fit width, right is computed
        let available = (cb_width - left_val - ml - mr - border_padding_h).clamp_negative_to_zero();
        let width = shrink_to_fit_max.min_of(shrink_to_fit_min.max_of(available));
        let border_box_width = width + border_padding_h;
        return (left_val + ml, border_box_width, ml, mr);
    }

    if left_auto && right_auto {
        // Both insets auto: align the complete known-size margin box in the
        // interval selected by the static edge.
        let border_box_width = border_box_from_specified;
        let left = static_interval.align_border_box(border_box_width, ml, mr);
        return (left, border_box_width, ml, mr);
    }

    if left_auto {
        // Only left is auto
        let border_box_width = border_box_from_specified;
        let left = cb_width - right_val - mr - border_box_width - ml;
        return (left + ml, border_box_width, ml, mr);
    }

    if right_auto {
        // Only right is auto
        let border_box_width = border_box_from_specified;
        return (left_val + ml, border_box_width, ml, mr);
    }

    if width_auto {
        // Only width is auto
        let width =
            (cb_width - left_val - right_val - ml - mr - border_padding_h).clamp_negative_to_zero();
        let border_box_width = width + border_padding_h;
        return (left_val + ml, border_box_width, ml, mr);
    }

    // Fallback (shouldn't reach here)
    (static_left, zero, zero, zero)
}

/// Resolve vertical position and height per CSS 2.1 §10.6.4.
///
/// The constraint equation for absolutely positioned, non-replaced elements:
///
///   top + margin_top + border_top + padding_top + height +
///   padding_bottom + border_bottom + margin_bottom + bottom = CB_height
///
/// Returns `(top, border_box_height, margin_top, margin_bottom)`.
fn resolve_vertical(
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    cb_height: LayoutUnit,
    static_top: LayoutUnit,
    static_edge: StaticPositionEdge,
    border: &BoxStrut,
    padding: &BoxStrut,
    cb_start_is_top: bool,
    sp_start_is_top: bool,
) -> (LayoutUnit, LayoutUnit, LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();

    let border_padding_v = border.top + border.bottom + padding.top + padding.bottom;

    let top_auto = style.top.is_auto();
    let bottom_auto = style.bottom.is_auto();
    let height_stretch = style.height.is_stretch();
    // CSS Sizing 3 §4.1: fit-content for OOF height is content-sized, same as auto.
    let height_auto = style.height.is_auto() || style.height.is_fit_content();

    let top_val = if top_auto {
        zero
    } else {
        resolve_length(&style.top, cb_height, zero, zero)
    };
    let bottom_val = if bottom_auto {
        zero
    } else {
        resolve_length(&style.bottom, cb_height, zero, zero)
    };
    // Resolve height and convert to border-box, accounting for box-sizing.
    let height_val_bb = if height_auto {
        border_padding_v // auto height → content-sized (0 + bp)
    } else {
        let raw = resolve_length(&style.height, cb_height, zero, zero);
        if style.box_sizing == BoxSizing::BorderBox {
            raw.max_of(border_padding_v)
        } else {
            raw + border_padding_v
        }
    };

    // CSS 2.1 §8.3: Percentage margins resolve against containing block WIDTH,
    // even for vertical margins. This is true for all four margins.
    let margin_top_auto = style.margin_top.is_auto();
    let margin_bottom_auto = style.margin_bottom.is_auto();
    let margin_top_val = if margin_top_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_top, cb_width)
    };
    let margin_bottom_val = if margin_bottom_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_bottom, cb_width)
    };

    if !top_auto && !height_auto && !height_stretch && !bottom_auto {
        // ── Case 1: None are auto — possibly over-constrained ────────
        let border_box_height = height_val_bb;

        if margin_top_auto && margin_bottom_auto {
            let remaining = cb_height - top_val - bottom_val - border_box_height;
            let half = remaining / 2;
            return (top_val + half, border_box_height, half, remaining - half);
        }

        if margin_top_auto {
            let mt = cb_height - top_val - bottom_val - border_box_height - margin_bottom_val;
            return (top_val + mt, border_box_height, mt, margin_bottom_val);
        }

        if margin_bottom_auto {
            let mb = cb_height - top_val - bottom_val - border_box_height - margin_top_val;
            return (
                top_val + margin_top_val,
                border_box_height,
                margin_top_val,
                mb,
            );
        }

        // Over-constrained: discard the physical end-side inset.
        if cb_start_is_top {
            return (
                top_val + margin_top_val,
                border_box_height,
                margin_top_val,
                margin_bottom_val,
            );
        }
        let new_top =
            cb_height - bottom_val - margin_bottom_val - border_box_height - margin_top_val;
        return (
            new_top + margin_top_val,
            border_box_height,
            margin_top_val,
            margin_bottom_val,
        );
    }

    // For remaining cases, treat auto margins as zero
    let mt = if margin_top_auto {
        zero
    } else {
        margin_top_val
    };
    let mb = if margin_bottom_auto {
        zero
    } else {
        margin_bottom_val
    };
    let static_interval =
        StaticPositionInterval::new(static_top, cb_height, static_edge, sp_start_is_top);

    // CSS Sizing 4: height: stretch fills the available space in the CB.
    // With both insets auto, use the static block position.
    if height_stretch {
        if top_auto && bottom_auto {
            let content_height =
                (static_interval.size() - mt - mb - border_padding_v).clamp_negative_to_zero();
            let border_box_height = content_height + border_padding_v;
            let top = static_interval.align_border_box(border_box_height, mt, mb);
            return (top, border_box_height, mt, mb);
        }
        let t = if top_auto && bottom_auto && sp_start_is_top {
            static_top
        } else if top_auto && bottom_auto {
            cb_height - static_top
        } else if top_auto {
            zero
        } else {
            top_val
        };
        let b = if bottom_auto { zero } else { bottom_val };
        let content_height =
            (cb_height - t - b - mt - mb - border_padding_v).clamp_negative_to_zero();
        let border_box_height = content_height + border_padding_v;
        if top_auto && bottom_auto && !sp_start_is_top {
            let top = cb_height - t - mb - border_box_height - mt;
            return (top + mt, border_box_height, mt, mb);
        }
        return (t + mt, border_box_height, mt, mb);
    }

    if height_auto && top_auto && bottom_auto {
        let border_box_height = height_val_bb; // auto height → content-sized (0 for now)
        let top = static_interval.align_border_box(border_box_height, mt, mb);
        return (top, border_box_height, mt, mb);
    }

    if height_auto && top_auto {
        // height and top auto, bottom specified
        let border_box_height = height_val_bb; // auto height → content-sized
        let top = cb_height - bottom_val - mb - border_box_height - mt;
        return (top + mt, border_box_height, mt, mb);
    }

    if height_auto && bottom_auto {
        // height and bottom auto, top specified
        let border_box_height = height_val_bb; // auto height → content-sized
        return (top_val + mt, border_box_height, mt, mb);
    }

    if top_auto && bottom_auto {
        let border_box_height = height_val_bb;
        let top = static_interval.align_border_box(border_box_height, mt, mb);
        return (top, border_box_height, mt, mb);
    }

    if top_auto {
        // Only top is auto
        let border_box_height = height_val_bb;
        let top = cb_height - bottom_val - mb - border_box_height - mt;
        return (top + mt, border_box_height, mt, mb);
    }

    if bottom_auto {
        // Only bottom is auto
        let border_box_height = height_val_bb;
        return (top_val + mt, border_box_height, mt, mb);
    }

    if height_auto {
        // Only height is auto
        let height = (cb_height - top_val - bottom_val - mt - mb - border_padding_v)
            .clamp_negative_to_zero();
        let border_box_height = height + border_padding_v;
        return (top_val + mt, border_box_height, mt, mb);
    }

    // Fallback
    (static_top, zero, zero, zero)
}

/// Apply min-width / max-width constraints to a resolved border-box width.
///
/// CSS 2.1 §10.4: If the tentative used width is greater than max-width, the
/// rules are applied again with max-width as the computed width. If the
/// resulting width is less than min-width, the rules are applied again with
/// min-width as the computed width.
fn apply_min_max_inline(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    cb_height: LayoutUnit,
    border_box_width: LayoutUnit,
    border: &BoxStrut,
    padding: &BoxStrut,
    fit_content_width: LayoutUnit,
    width_from_ar: bool,
) -> LayoutUnit {
    let zero = LayoutUnit::zero();
    let border_padding_h = border.left + border.right + padding.left + padding.right;
    let border_padding_v = border.top + border.bottom + padding.top + padding.bottom;

    let content_min = if style.min_width.is_fit_content() {
        Some(fit_content_width.max_of(border_padding_h))
    } else if style.min_width.is_content_or_intrinsic() {
        let intrinsic = compute_intrinsic_block_sizes_with_layout(doc, node_id);
        let val = match style.min_width.length_type() {
            div_geometry::LengthType::MinContent => intrinsic.min_content_inline_size,
            _ => intrinsic.max_content_inline_size,
        };
        Some(val.max_of(border_padding_h))
    } else {
        None
    };
    let min_raw = if style.min_width.is_auto() || content_min.is_some() {
        zero
    } else {
        resolve_length(&style.min_width, cb_width, zero, zero)
    };
    let min_bb = if let Some(content_min) = content_min {
        content_min
    } else if min_raw > zero {
        if style.box_sizing == BoxSizing::ContentBox {
            min_raw + border_padding_h
        } else {
            min_raw.max_of(border_padding_h)
        }
    } else {
        zero
    };

    let max_raw = if style.max_width.is_fit_content() {
        return border_box_width
            .min_of(fit_content_width.max_of(border_padding_h))
            .max_of(min_bb);
    } else if style.max_width.is_content_or_intrinsic() {
        let intrinsic = compute_intrinsic_block_sizes_with_layout(doc, node_id);
        let val = match style.max_width.length_type() {
            div_geometry::LengthType::MinContent => intrinsic.min_content_inline_size,
            _ => intrinsic.max_content_inline_size,
        };
        return border_box_width
            .min_of(val.max_of(border_padding_h))
            .max_of(min_bb);
    } else {
        resolve_length(
            &style.max_width,
            cb_width,
            LayoutUnit::max(),
            LayoutUnit::max(),
        )
    };
    let max_bb = if max_raw == LayoutUnit::max() {
        max_raw
    } else if style.box_sizing == BoxSizing::ContentBox {
        max_raw + border_padding_h
    } else {
        max_raw.max_of(border_padding_h)
    };
    if content_min.is_some() {
        // The minimum wins over the maximum (CSS 2.2 §10.4).
        return border_box_width.clamp(min_bb, max_bb);
    }

    // CSS Sizing 4 §5.2: Transferred min/max through aspect-ratio.
    // min-height/max-height transfer to the inline axis via the ratio.
    // Only apply when width was resolved through the aspect ratio.
    let (min_bb, max_bb) = if width_from_ar {
        if let Some(ar) = &style.aspect_ratio {
            let ratio = ar.ratio;
            if ratio.0 == 0.0 || ratio.1 == 0.0 {
                (min_bb, max_bb)
            } else {
                let h_to_w = ratio.0 / ratio.1;

                let transferred_min_bb = if !style.min_height.is_auto() {
                    let min_h_raw = resolve_length(&style.min_height, cb_height, zero, zero);
                    if min_h_raw > zero {
                        let transferred_bb = crate::aspect_ratio_limits::transferred_limit(
                            style,
                            min_h_raw,
                            border_padding_v,
                            border_padding_h,
                            false,
                        );
                        min_bb.max_of(transferred_bb)
                    } else {
                        min_bb
                    }
                } else {
                    min_bb
                };

                let transferred_max_bb = if max_raw == LayoutUnit::max() {
                    let max_h_raw = resolve_length(
                        &style.max_height,
                        cb_height,
                        LayoutUnit::max(),
                        LayoutUnit::max(),
                    );
                    if max_h_raw != LayoutUnit::max() {
                        let transferred_bb = crate::aspect_ratio_limits::transferred_limit(
                            style,
                            max_h_raw,
                            border_padding_v,
                            border_padding_h,
                            false,
                        );
                        max_bb.min_of(transferred_bb)
                    } else {
                        max_bb
                    }
                } else {
                    max_bb
                };

                // A transferred minimum doesn't exceed the box's own maximum.
                (
                    transferred_min_bb.min_of(max_bb).max_of(min_bb),
                    transferred_max_bb,
                )
            }
        } else {
            (min_bb, max_bb)
        }
    } else {
        (min_bb, max_bb)
    };

    border_box_width.clamp(min_bb, max_bb)
}

/// Apply min-height / max-height constraints to a resolved border-box height.
///
/// CSS 2.1 §10.7: Same logic as §10.4 but for the block axis.
fn apply_min_max_block(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    cb_height: LayoutUnit,
    border_box_height: LayoutUnit,
    border: &BoxStrut,
    padding: &BoxStrut,
    height_from_ar: bool,
) -> LayoutUnit {
    let zero = LayoutUnit::zero();
    let border_padding_h = border.left + border.right + padding.left + padding.right;
    let border_padding_v = border.top + border.bottom + padding.top + padding.bottom;

    let min_raw = if style.min_height.is_auto() {
        zero
    } else if style.min_height.is_content_or_intrinsic() {
        let sizes = compute_intrinsic_block_sizes_with_layout(doc, node_id);
        let intrinsic_bb = match style.min_height.length_type() {
            div_geometry::LengthType::MinContent => sizes.min_content_block_size,
            div_geometry::LengthType::MaxContent => sizes.max_content_block_size,
            _ => sizes.min_content_block_size,
        };
        return border_box_height.max_of(intrinsic_bb.max_of(border_padding_v));
    } else {
        resolve_length(&style.min_height, cb_height, zero, zero)
    };
    let min_bb = if min_raw > zero {
        if style.box_sizing == BoxSizing::ContentBox {
            min_raw + border_padding_v
        } else {
            min_raw.max_of(border_padding_v)
        }
    } else {
        zero
    };

    let max_raw = if style.max_height.is_content_or_intrinsic() {
        let sizes = compute_intrinsic_block_sizes_with_layout(doc, node_id);
        let intrinsic_bb = match style.max_height.length_type() {
            div_geometry::LengthType::MinContent => sizes.min_content_block_size,
            div_geometry::LengthType::MaxContent | div_geometry::LengthType::FitContent => {
                sizes.max_content_block_size
            }
            _ => sizes.max_content_block_size,
        };
        return border_box_height
            .min_of(intrinsic_bb.max_of(border_padding_v))
            .max_of(min_bb);
    } else {
        resolve_length(
            &style.max_height,
            cb_height,
            LayoutUnit::max(),
            LayoutUnit::max(),
        )
    };
    let max_bb = if max_raw == LayoutUnit::max() {
        max_raw
    } else if style.box_sizing == BoxSizing::ContentBox {
        max_raw + border_padding_v
    } else {
        max_raw.max_of(border_padding_v)
    };

    // CSS Sizing 4 §5.2: Transferred min/max through aspect-ratio.
    // min-width/max-width transfer to the block axis via the ratio.
    // Only apply when height was resolved through the aspect ratio.
    let (min_bb, max_bb) = if height_from_ar {
        if let Some(ar) = &style.aspect_ratio {
            let ratio = ar.ratio;
            if ratio.0 == 0.0 || ratio.1 == 0.0 {
                (min_bb, max_bb)
            } else {
                let w_to_h = ratio.1 / ratio.0;

                let transferred_min_bb = if !style.min_width.is_auto() {
                    let min_w_raw = resolve_length(&style.min_width, cb_width, zero, zero);
                    if min_w_raw > zero {
                        let transferred_bb = crate::aspect_ratio_limits::transferred_limit(
                            style,
                            min_w_raw,
                            border_padding_h,
                            border_padding_v,
                            true,
                        );
                        min_bb.max_of(transferred_bb)
                    } else {
                        min_bb
                    }
                } else {
                    min_bb
                };

                let transferred_max_bb = if max_raw == LayoutUnit::max() {
                    let max_w_raw = resolve_length(
                        &style.max_width,
                        cb_width,
                        LayoutUnit::max(),
                        LayoutUnit::max(),
                    );
                    if max_w_raw != LayoutUnit::max() {
                        let transferred_bb = crate::aspect_ratio_limits::transferred_limit(
                            style,
                            max_w_raw,
                            border_padding_h,
                            border_padding_v,
                            true,
                        );
                        max_bb.min_of(transferred_bb)
                    } else {
                        max_bb
                    }
                } else {
                    max_bb
                };

                // A transferred minimum doesn't exceed the box's own maximum.
                (
                    transferred_min_bb.min_of(max_bb).max_of(min_bb),
                    transferred_max_bb,
                )
            }
        } else {
            (min_bb, max_bb)
        }
    } else {
        (min_bb, max_bb)
    };

    border_box_height.clamp(min_bb, max_bb)
}

/// Re-solve the horizontal constraint equation with a known border-box width.
///
/// CSS 2.1 §10.4: When min/max constrains the width, re-run §10.3.7 treating
/// the clamped width as the specified width. This properly recomputes auto
/// margins (e.g., centering via `margin: auto` with `max-width`) and auto
/// insets (e.g., `left: auto` + `right: 50px`).
///
/// Returns `(left, border_box_width, margin_left, margin_right)`.
fn resolve_horizontal_with_known_width(
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    static_left: LayoutUnit,
    static_edge: StaticPositionEdge,
    _border: &BoxStrut,
    _padding: &BoxStrut,
    border_box_width: LayoutUnit,
    cb_start_is_left: bool,
    sp_start_is_left: bool,
) -> (LayoutUnit, LayoutUnit, LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();

    let left_auto = style.left.is_auto();
    let right_auto = style.right.is_auto();

    let left_val = if left_auto {
        zero
    } else {
        resolve_length(&style.left, cb_width, zero, zero)
    };
    let right_val = if right_auto {
        zero
    } else {
        resolve_length(&style.right, cb_width, zero, zero)
    };

    let margin_left_auto = style.margin_left.is_auto();
    let margin_right_auto = style.margin_right.is_auto();
    let margin_left_val = if margin_left_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_left, cb_width)
    };
    let margin_right_val = if margin_right_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_right, cb_width)
    };

    // Width is now known (clamped), so the equation has at most two unknowns.
    // Re-solve with width treated as specified.
    if !left_auto && !right_auto {
        // Both insets specified — Case 1: auto margins absorb space
        if margin_left_auto && margin_right_auto {
            let remaining = cb_width - left_val - right_val - border_box_width;
            if remaining >= zero {
                let half = remaining / 2;
                return (left_val + half, border_box_width, half, remaining - half);
            } else {
                if !cb_start_is_left {
                    return (left_val + remaining, border_box_width, remaining, zero);
                } else {
                    return (left_val, border_box_width, zero, remaining);
                }
            }
        }
        if margin_left_auto {
            let ml = cb_width - left_val - right_val - border_box_width - margin_right_val;
            return (left_val + ml, border_box_width, ml, margin_right_val);
        }
        if margin_right_auto {
            let mr = cb_width - left_val - right_val - border_box_width - margin_left_val;
            return (
                left_val + margin_left_val,
                border_box_width,
                margin_left_val,
                mr,
            );
        }
        // Over-constrained: ignore right in LTR, ignore left in RTL
        if !cb_start_is_left {
            let new_left =
                cb_width - right_val - margin_left_val - border_box_width - margin_right_val;
            return (
                new_left + margin_left_val,
                border_box_width,
                margin_left_val,
                margin_right_val,
            );
        } else {
            return (
                left_val + margin_left_val,
                border_box_width,
                margin_left_val,
                margin_right_val,
            );
        }
    }

    let ml = if margin_left_auto {
        zero
    } else {
        margin_left_val
    };
    let mr = if margin_right_auto {
        zero
    } else {
        margin_right_val
    };

    if left_auto && right_auto {
        let interval =
            StaticPositionInterval::new(static_left, cb_width, static_edge, sp_start_is_left);
        let left = interval.align_border_box(border_box_width, ml, mr);
        return (left, border_box_width, ml, mr);
    }

    if left_auto {
        let left = cb_width - right_val - mr - border_box_width - ml;
        return (left + ml, border_box_width, ml, mr);
    }

    if right_auto {
        return (left_val + ml, border_box_width, ml, mr);
    }

    (static_left, border_box_width, zero, zero)
}

/// Re-solve the vertical constraint equation with a known border-box height.
///
/// CSS 2.1 §10.7: When min/max constrains the height, re-run §10.6.4 treating
/// the clamped height as the specified height.
///
/// Returns `(top, border_box_height, margin_top, margin_bottom)`.
fn resolve_vertical_with_known_height(
    style: &ComputedStyle,
    cb_width: LayoutUnit,
    cb_height: LayoutUnit,
    static_top: LayoutUnit,
    static_edge: StaticPositionEdge,
    _border: &BoxStrut,
    _padding: &BoxStrut,
    border_box_height: LayoutUnit,
    cb_start_is_top: bool,
    sp_start_is_top: bool,
) -> (LayoutUnit, LayoutUnit, LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();

    let top_auto = style.top.is_auto();
    let bottom_auto = style.bottom.is_auto();

    let top_val = if top_auto {
        zero
    } else {
        resolve_length(&style.top, cb_height, zero, zero)
    };
    let bottom_val = if bottom_auto {
        zero
    } else {
        resolve_length(&style.bottom, cb_height, zero, zero)
    };

    // CSS 2.1 §8.3: Percentage margins resolve against CB WIDTH
    let margin_top_auto = style.margin_top.is_auto();
    let margin_bottom_auto = style.margin_bottom.is_auto();
    let margin_top_val = if margin_top_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_top, cb_width)
    };
    let margin_bottom_val = if margin_bottom_auto {
        zero
    } else {
        resolve_margin_or_padding(&style.margin_bottom, cb_width)
    };

    if !top_auto && !bottom_auto {
        // Both insets specified — auto margins absorb space
        if margin_top_auto && margin_bottom_auto {
            let remaining = cb_height - top_val - bottom_val - border_box_height;
            let half = remaining / 2;
            return (top_val + half, border_box_height, half, remaining - half);
        }
        if margin_top_auto {
            let mt = cb_height - top_val - bottom_val - border_box_height - margin_bottom_val;
            return (top_val + mt, border_box_height, mt, margin_bottom_val);
        }
        if margin_bottom_auto {
            let mb = cb_height - top_val - bottom_val - border_box_height - margin_top_val;
            return (
                top_val + margin_top_val,
                border_box_height,
                margin_top_val,
                mb,
            );
        }
        if cb_start_is_top {
            return (
                top_val + margin_top_val,
                border_box_height,
                margin_top_val,
                margin_bottom_val,
            );
        }
        let new_top =
            cb_height - bottom_val - margin_bottom_val - border_box_height - margin_top_val;
        return (
            new_top + margin_top_val,
            border_box_height,
            margin_top_val,
            margin_bottom_val,
        );
    }

    let mt = if margin_top_auto {
        zero
    } else {
        margin_top_val
    };
    let mb = if margin_bottom_auto {
        zero
    } else {
        margin_bottom_val
    };

    if top_auto && bottom_auto {
        let interval =
            StaticPositionInterval::new(static_top, cb_height, static_edge, sp_start_is_top);
        let top = interval.align_border_box(border_box_height, mt, mb);
        return (top, border_box_height, mt, mb);
    }

    if top_auto {
        let top = cb_height - bottom_val - mb - border_box_height - mt;
        return (top + mt, border_box_height, mt, mb);
    }

    if bottom_auto {
        return (top_val + mt, border_box_height, mt, mb);
    }

    (static_top, border_box_height, zero, zero)
}
///
/// CSS 2.1 §10.3.5/7: shrink-to-fit = min(preferred, max(minimum, available))
/// where preferred = max-content width, minimum = min-content width.
///
/// For float layout, call this with the child's intrinsic sizes and available width.
pub(crate) fn compute_shrink_to_fit_width_with_layout(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    available: LayoutUnit,
) -> LayoutUnit {
    if crate::natural_sizes::fills_its_container(doc, node_id) {
        // Its own layout makes it narrower when its height or its limits say
        // so (`inline-svg-places-v1`, `float`).
        return available.clamp_negative_to_zero();
    }
    let style = &doc.node(node_id).style;
    let direction = style.direction.writing_direction(style.writing_mode);
    let intrinsic = if direction.is_horizontal()
        && style.height.is_fixed()
        && crate::intrinsic_sizing::has_nested_block_dependent_replaced_descendant(doc, node_id)
    {
        let border = resolve_border(style);
        let padding = resolve_padding(style, available);
        let block_edges = border.top + border.bottom + padding.top + padding.bottom;
        let specified = LayoutUnit::from_f32(style.height.value());
        let border_box_block_size = if style.box_sizing == BoxSizing::BorderBox {
            specified.max_of(block_edges)
        } else {
            specified + block_edges
        };
        let inline =
            crate::intrinsic_sizing::compute_intrinsic_inline_sizes_with_block_size_with_layout(
                doc,
                node_id,
                border_box_block_size,
                available,
            );
        crate::intrinsic_sizing::IntrinsicSizes {
            min_content_inline_size: inline.min,
            max_content_inline_size: inline.max,
            min_content_block_size: border_box_block_size,
            max_content_block_size: border_box_block_size,
        }
    } else {
        compute_intrinsic_block_sizes_with_layout(doc, node_id)
    };
    let preferred = if style.float != div_style::Float::None
        && crate::multicol::ColumnLayoutAlgorithm::from_style(style).is_some()
        && (style.margin_left.is_percent() || style.margin_right.is_percent())
    {
        // Percentage inline margins are cyclic while an auto-width floated
        // multicol is intrinsically sized. Resolve that cycle against the
        // float's actual placement opportunity: its columnar preferred
        // contribution must not make the float narrower than the space left
        // after those margins have resolved.
        intrinsic.max_content_inline_size.max_of(available)
    } else {
        intrinsic.max_content_inline_size
    };
    let minimum = intrinsic.min_content_inline_size;
    // shrink-to-fit = min(preferred, max(minimum, available))
    preferred
        .min_of(minimum.max_of(available))
        .clamp_negative_to_zero()
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::Length;
    use div_style::{Display, Position, WritingMode};

    fn make_abs_style() -> ComputedStyle {
        let mut s = ComputedStyle::initial();
        s.update_derived(|computed| computed.display = Display::Block);
        s.update_derived(|computed| computed.position = Position::Absolute);
        s
    }

    fn cb_size(w: i32, h: i32) -> PhysicalSize {
        PhysicalSize::new(LayoutUnit::from_i32(w), LayoutUnit::from_i32(h))
    }

    fn static_pos(l: i32, t: i32) -> PhysicalOffset {
        PhysicalOffset::new(LayoutUnit::from_i32(l), LayoutUnit::from_i32(t))
    }

    #[test]
    fn resolve_horizontal_all_specified() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.left = Length::px(10.0));
        style.update_derived(|computed| computed.right = Length::px(20.0));
        style.update_derived(|computed| computed.width = Length::px(100.0));
        let border = BoxStrut::zero();
        let padding = BoxStrut::zero();
        let stf_min = LayoutUnit::from_i32(800);
        let stf_max = LayoutUnit::from_i32(800);
        let (left, width, ml, mr) = resolve_horizontal(
            &style,
            LayoutUnit::from_i32(800),
            LayoutUnit::zero(),
            StaticPositionEdge::Start,
            &border,
            &padding,
            stf_min,
            stf_max,
            true,
            true,
        );
    }

    #[test]
    fn resolve_horizontal_auto_margins_center() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.left = Length::px(0.0));
        style.update_derived(|computed| computed.right = Length::px(0.0));
        style.update_derived(|computed| computed.width = Length::px(200.0));
        style.update_derived(|computed| computed.margin_left = Length::auto());
        style.update_derived(|computed| computed.margin_right = Length::auto());
        let border = BoxStrut::zero();
        let padding = BoxStrut::zero();
        let stf_min = LayoutUnit::from_i32(800);
        let stf_max = LayoutUnit::from_i32(800);
        let (left, width, ml, mr) = resolve_horizontal(
            &style,
            LayoutUnit::from_i32(800),
            LayoutUnit::zero(),
            StaticPositionEdge::Start,
            &border,
            &padding,
            stf_min,
            stf_max,
            true,
            true,
        );
        assert_eq!(ml.to_i32(), 300);
        assert_eq!(mr.to_i32(), 300);
        assert_eq!(left.to_i32(), 300);
        assert_eq!(width.to_i32(), 200);
    }

    #[test]
    fn resolve_vertical_all_specified() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.top = Length::px(50.0));
        style.update_derived(|computed| computed.bottom = Length::px(30.0));
        style.update_derived(|computed| computed.height = Length::px(200.0));
        let border = BoxStrut::zero();
        let padding = BoxStrut::zero();
        let (top, height, mt, mb) = resolve_vertical(
            &style,
            LayoutUnit::from_i32(800),
            LayoutUnit::from_i32(600),
            LayoutUnit::zero(),
            StaticPositionEdge::Start,
            &border,
            &padding,
            true,
            true,
        );
        assert_eq!(top.to_i32(), 50);
        assert_eq!(height.to_i32(), 200);
    }

    #[test]
    fn resolve_vertical_auto_height() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.top = Length::px(10.0));
        style.update_derived(|computed| computed.bottom = Length::px(20.0));
        // height is auto
        let border = BoxStrut::zero();
        let padding = BoxStrut::zero();
        let (top, height, _, _) = resolve_vertical(
            &style,
            LayoutUnit::from_i32(800),
            LayoutUnit::from_i32(600),
            LayoutUnit::zero(),
            StaticPositionEdge::Start,
            &border,
            &padding,
            true,
            true,
        );
        assert_eq!(top.to_i32(), 10);
        // height = 600 - 10 - 20 = 570
        assert_eq!(height.to_i32(), 570);
    }

    #[test]
    fn shrink_to_fit_empty_doc() {
        // An empty document node has zero intrinsic size, so shrink-to-fit = 0
        let doc = Document::new();
        let root = doc.root();
        let result = compute_shrink_to_fit_width_with_layout(&doc, root, LayoutUnit::from_i32(300));
        // Result is min(max_content=0, max(min_content=0, 300)) = 0
        assert_eq!(result.to_i32(), 0);
    }

    #[test]
    fn shrink_to_fit_negative_available_clamped() {
        let doc = Document::new();
        let root = doc.root();
        let result = compute_shrink_to_fit_width_with_layout(&doc, root, LayoutUnit::from_i32(-10));
        assert_eq!(result.to_i32(), 0);
    }

    #[test]
    fn physical_start_polarity_uses_the_complete_writing_direction() {
        let cases = [
            (WritingMode::HorizontalTb, Direction::Ltr, true, true),
            (WritingMode::HorizontalTb, Direction::Rtl, false, true),
            (WritingMode::VerticalLr, Direction::Ltr, true, true),
            (WritingMode::VerticalLr, Direction::Rtl, true, false),
            (WritingMode::VerticalRl, Direction::Ltr, false, true),
            (WritingMode::VerticalRl, Direction::Rtl, false, false),
        ];
        for (mode, direction, left_is_start, top_is_start) in cases {
            let writing_direction = direction.writing_direction(mode);
            assert_eq!(
                OutOfFlowAxisMapping::horizontal_start_is_left(writing_direction),
                left_is_start,
                "horizontal polarity for {mode:?}/{direction:?}"
            );
            assert_eq!(
                OutOfFlowAxisMapping::vertical_start_is_top(writing_direction),
                top_is_start,
                "vertical polarity for {mode:?}/{direction:?}"
            );
        }
    }

    #[test]
    fn orthogonal_child_constraints_transpose_sizes_bases_and_fixed_flags() {
        let axes = OutOfFlowAxisMapping {
            containing_block: Direction::Ltr.writing_direction(WritingMode::HorizontalTb),
            static_position: Direction::Ltr.writing_direction(WritingMode::HorizontalTb),
            child: Direction::Rtl.writing_direction(WritingMode::VerticalRl),
        };
        let space = axes.child_constraint_space(
            PhysicalSize::new(LayoutUnit::from_i32(300), LayoutUnit::from_i32(180)),
            PhysicalSize::new(LayoutUnit::from_i32(240), LayoutUnit::from_i32(120)),
            true,
            false,
        );
        assert_eq!(space.available_inline_size, LayoutUnit::from_i32(180));
        assert_eq!(space.available_block_size, LayoutUnit::from_i32(300));
        assert_eq!(
            space.percentage_resolution_inline_size,
            LayoutUnit::from_i32(120)
        );
        assert_eq!(
            space.percentage_resolution_block_size,
            LayoutUnit::from_i32(240)
        );
        assert!(!space.is_fixed_inline_size);
        assert!(space.is_fixed_block_size);
        assert_eq!(space.writing_direction, axes.child);

        let relayout = axes.child_constraint_space(
            PhysicalSize::new(LayoutUnit::from_i32(220), LayoutUnit::from_i32(140)),
            PhysicalSize::new(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100)),
            true,
            true,
        );
        assert!(relayout.is_fixed_inline_size);
        assert!(relayout.is_fixed_block_size);
    }

    #[test]
    fn physical_auto_margins_and_overconstraint_follow_axis_start() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.left = Length::px(0.0));
        style.update_derived(|computed| computed.right = Length::px(0.0));
        style.update_derived(|computed| computed.margin_left = Length::auto());
        style.update_derived(|computed| computed.margin_right = Length::auto());
        let zero = BoxStrut::zero();

        for (auto_left, auto_right, expected_left, expected_ml, expected_mr) in [
            (true, true, 190, 190, 190),
            (true, false, 380, 380, 0),
            (false, true, 0, 0, 380),
        ] {
            style.update_derived(|computed| {
                computed.margin_left = if auto_left {
                    Length::auto()
                } else {
                    Length::px(0.0)
                }
            });
            style.update_derived(|computed| {
                computed.margin_right = if auto_right {
                    Length::auto()
                } else {
                    Length::px(0.0)
                }
            });
            let (left, _, ml, mr) = resolve_horizontal_with_known_width(
                &style,
                LayoutUnit::from_i32(500),
                LayoutUnit::zero(),
                StaticPositionEdge::Start,
                &zero,
                &zero,
                LayoutUnit::from_i32(120),
                true,
                true,
            );
            assert_eq!(left.to_i32(), expected_left);
            assert_eq!(ml.to_i32(), expected_ml);
            assert_eq!(mr.to_i32(), expected_mr);
        }

        style.update_derived(|computed| computed.margin_left = Length::px(10.0));
        style.update_derived(|computed| computed.margin_right = Length::px(20.0));
        let (left, _, _, _) = resolve_horizontal_with_known_width(
            &style,
            LayoutUnit::from_i32(500),
            LayoutUnit::zero(),
            StaticPositionEdge::Start,
            &zero,
            &zero,
            LayoutUnit::from_i32(120),
            false,
            false,
        );
        assert_eq!(left.to_i32(), 360);
    }

    /// Whether a 15px scrollbar gutter makes a box with 90px wide content lay
    /// it out again.
    fn gutter_relays_out(adjust: impl Fn(&mut div_style::ComputedStyleFields)) -> bool {
        let mut doc = Document::new();
        let node = doc.create_node(div_dom::ElementTag::Div);
        doc.append_child(doc.root(), node);
        doc.update_resolved_style(node, |style| {
            style.display = Display::Block;
            style.position = Position::Absolute;
            style.top = Length::px(0.0);
            style.left = Length::px(0.0);
        });
        doc.update_resolved_style(node, adjust);
        let content = doc.create_node(div_dom::ElementTag::Div);
        doc.append_child(node, content);
        doc.update_resolved_style(content, |style| {
            style.display = Display::Block;
            style.width = Length::px(90.0);
            style.height = Length::px(1000.0);
        });
        let candidate = OutOfFlowCandidate {
            node_id: node,
            style: doc.node(node).style.clone(),
            static_position: static_pos(0, 0),
            static_position_horizontal_edge: StaticPositionEdge::Start,
            static_position_vertical_edge: StaticPositionEdge::Start,
            containing_block_offset: PhysicalOffset::zero(),
            containing_block_node: doc.root(),
            containing_block_size: cb_size(400, 300),
            containing_block_border: BoxStrut::zero(),
            containing_block_direction: div_style::Direction::Ltr,
            static_position_direction: div_style::Direction::Ltr,
            has_inline_containing_block: false,
            inline_containing_block_node: None,
        };
        let zero = LayoutUnit::zero();
        let (_, width) =
            layout_out_of_flow_child_with_gutter(&doc, &candidate, zero, None).unwrap();
        let gutter = LayoutUnit::from_i32(15);
        layout_out_of_flow_child_with_gutter(&doc, &candidate, gutter, Some(width)).is_some()
    }

    #[test]
    fn a_scrollbar_repeats_the_layout_only_when_the_box_gets_wider() {
        assert!(gutter_relays_out(|_| {}));
        assert!(gutter_relays_out(|style| {
            style.right = Length::px(0.0);
            style.width = Length::fit_content();
        }));
        assert!(!gutter_relays_out(|style| style.right = Length::px(0.0)));
        assert!(!gutter_relays_out(
            |style| style.max_width = Length::px(70.0)
        ));
    }

    #[test]
    fn negative_vertical_auto_margins_remain_symmetric() {
        let mut style = make_abs_style();
        style.update_derived(|computed| computed.top = Length::px(0.0));
        style.update_derived(|computed| computed.bottom = Length::px(0.0));
        style.update_derived(|computed| computed.margin_top = Length::auto());
        style.update_derived(|computed| computed.margin_bottom = Length::auto());
        let zero = BoxStrut::zero();

        for start_is_top in [true, false] {
            let (top, height, margin_top, margin_bottom) = resolve_vertical_with_known_height(
                &style,
                LayoutUnit::from_i32(100),
                LayoutUnit::from_i32(100),
                LayoutUnit::zero(),
                StaticPositionEdge::Start,
                &zero,
                &zero,
                LayoutUnit::from_i32(120),
                start_is_top,
                start_is_top,
            );
            assert_eq!(top.to_i32(), -10);
            assert_eq!(height.to_i32(), 120);
            assert_eq!(margin_top.to_i32(), -10);
            assert_eq!(margin_bottom.to_i32(), -10);
        }
    }
}

// Public entry points retain the original native Document signatures.
pub fn layout_out_of_flow_children(
    doc: &Document,
    candidates: &[OutOfFlowCandidate],
) -> Vec<Fragment> {
    layout_out_of_flow_children_with_layout(doc, candidates)
}

pub fn compute_shrink_to_fit_width(
    doc: &Document,
    node_id: NodeId,
    available: LayoutUnit,
) -> LayoutUnit {
    compute_shrink_to_fit_width_with_layout(doc, node_id, available)
}
