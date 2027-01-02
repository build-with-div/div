//! Scroll geometry in final physical fragment coordinates.
//!
//! Chromium's ScrollableOverflowCalculator starts with the padding rectangle,
//! adds child overflow, then includes padding around in-flow bounds. The
//! border box used for painting is not the native scroll content size.

mod box_overflow;
mod replaced_box;

use crate::fragment_children::Stage;
use crate::layout_context::LayoutDocument;
use crate::perspective::Perspective;
use crate::{Fragment, FragmentKind, FragmentTablePart};
use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
use div_style::{
    BorderCollapse, ComputedStyle, ContainerType, Containment, Display, FlexDirection, FlexWrap,
    Overflow, OverflowClipBox, WritingMode,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollArea {
    pub client_rect: PhysicalRect,
    pub content_rect: PhysicalRect,
    /// The left and top border offsets of the box, excluding the principal box origin.
    /// Chromium snaps content size at this phase before deriving legal offsets.
    pub contents_snap_origin: PhysicalOffset,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub negative_x: bool,
    pub negative_y: bool,
    /// The scrollbar gutters of a table, which `client_rect` leaves out but its
    /// scroll range does not: a table scrolls less far than its client size
    /// says (`tests/fidelity/fixtures/c-example-geometry-v1`). Zero otherwise.
    pub table_gutters: PhysicalSize,
    /// The pinned Chromium element scrollport rounds logical offsets. The
    /// root-frame viewport retains precision for its subviewports.
    pub integer_offsets: bool,
}

impl ScrollArea {
    /// Whether this retained box owns element scrolling. Viewport propagation,
    /// table adjustment, and replaced-box clipping are resolved during layout.
    pub fn is_scroll_container(self) -> bool {
        is_scrollable_pair((self.overflow_x, self.overflow_y))
    }

    /// Layout-owned used borders of the physical continuation. A captioned
    /// table delegates its source edges to the grid decoration; excluded slice
    /// sides are removed from that source for the retained scrolling box.
    pub fn used_border(fragment: &Fragment) -> BoxStrut {
        truncate_fragment_edges(fragment, Self::source_border(fragment))
    }

    /// Unsliced source borders, before continuation sides are excluded.
    /// Layout's source-geometry capture must retain these independently from
    /// the current physical fragment's client/content edges.
    pub(crate) fn source_border(fragment: &Fragment) -> BoxStrut {
        if fragment.owns_element_box() {
            if let Some(data) = &fragment.collapsed_table_border_data {
                return data
                    .resolved_borders
                    .table_border_widths()
                    .to_physical(data.flow);
            }
            if let Some(grid) = fragment
                .children
                .iter()
                .find(|child| matches!(child.table_part, Some(FragmentTablePart::GridDecoration)))
            {
                return grid.border;
            }
        }
        fragment.border
    }

    /// Actual CSS padding of this physical continuation, with excluded slice
    /// sides removed independently from the source padding.
    pub fn used_padding(fragment: &Fragment) -> BoxStrut {
        truncate_fragment_edges(fragment, Self::source_padding(fragment))
    }

    pub(crate) fn source_padding(fragment: &Fragment) -> BoxStrut {
        if fragment.owns_element_box() {
            if let Some(grid) = fragment
                .children
                .iter()
                .find(|child| matches!(child.table_part, Some(FragmentTablePart::GridDecoration)))
            {
                return grid.padding;
            }
        }
        fragment.padding
    }

    pub fn clamp_offset(self, x: f64, y: f64) -> (f32, f32) {
        let (x_range, y_range) = self.limits();
        let x = x.clamp(x_range.0, x_range.1);
        let y = y.clamp(y_range.0, y_range.1);
        if self.integer_offsets {
            (x.round() as f32, y.round() as f32)
        } else {
            (x as f32, y as f32)
        }
    }

    /// Legal logical offsets derived from the retained scroll origin and the
    /// independently snapped content/client sizes. These are physical axes,
    /// including negative minima and occasionally positive RTL maxima.
    /// Raw physical rectangles and ScrollMetrics retain their fractional sizes.
    pub fn limits(self) -> ((f64, f64), (f64, f64)) {
        fn snap_size(size: LayoutUnit, location: LayoutUnit) -> i32 {
            // Blink147 SnapSizeToPixel: preserve the location's signed phase.
            let fraction = location.fraction();
            let result = (fraction + size).round_i32() - fraction.round_i32();
            if result == 0 && (size.raw() > 4 || size.raw() < -4) {
                if size > LayoutUnit::zero() {
                    1
                } else {
                    -1
                }
            } else {
                result
            }
        }
        let axis = |content_start: LayoutUnit,
                    content_size: LayoutUnit,
                    client_start: LayoutUnit,
                    client_size: LayoutUnit,
                    snap_origin: LayoutUnit,
                    overflow: Overflow| {
            crate::scroll_origin::scroll_limits_on_axis(
                overflow,
                content_start,
                client_start,
                client_size,
                snap_size(content_size, snap_origin),
            )
        };
        (
            axis(
                self.content_rect.x(),
                self.content_rect.width(),
                self.client_rect.x(),
                self.client_rect.width() + self.table_gutters.width,
                self.contents_snap_origin.left,
                self.overflow_x,
            ),
            axis(
                self.content_rect.y(),
                self.content_rect.height(),
                self.client_rect.y(),
                self.client_rect.height() + self.table_gutters.height,
                self.contents_snap_origin.top,
                self.overflow_y,
            ),
        )
    }
}

/// Blink147 BoxFragmentBuilder::ApplicableBorders/ApplicablePadding removes
/// excluded logical block sides before storing physical fragment struts. Native
/// Fragment keeps the source struts for decoration/source geometry, so project
/// that same exclusion only at the used-edge read. Clone pieces keep both
/// first/last decoration flags; inline layout already stores used physical sides.
fn truncate_fragment_edges(fragment: &Fragment, mut edges: BoxStrut) -> BoxStrut {
    if !fragment.owns_layout_box() || fragment.is_inline_box_fragment {
        return edges;
    }
    match fragment.fragmentation_writing_direction {
        Some(direction) if !direction.is_horizontal() && direction.is_flipped_blocks() => {
            if !fragment.is_first_for_node {
                edges.right = LayoutUnit::zero();
            }
            if !fragment.is_last_for_node {
                edges.left = LayoutUnit::zero();
            }
        }
        Some(direction) if !direction.is_horizontal() => {
            if !fragment.is_first_for_node {
                edges.left = LayoutUnit::zero();
            }
            if !fragment.is_last_for_node {
                edges.right = LayoutUnit::zero();
            }
        }
        _ => {
            if !fragment.is_first_for_node {
                edges.top = LayoutUnit::zero();
            }
            if !fragment.is_last_for_node {
                edges.bottom = LayoutUnit::zero();
            }
        }
    }
    edges
}

fn union(a: PhysicalRect, b: PhysicalRect) -> PhysicalRect {
    // Empty border boxes still contribute their edge coordinates.
    let left = a.x().min_of(b.x());
    let top = a.y().min_of(b.y());
    let right = a.right().max_of(b.right());
    let bottom = a.bottom().max_of(b.bottom());
    PhysicalRect::from_xywh(left, top, right - left, bottom - top)
}

/// `content` with the overflow of a child, which counts only where it has an
/// area (`tests/fidelity/fixtures/scroll-child-margins-v1`).
fn with_overflow(content: PhysicalRect, overflow: PhysicalRect) -> PhysicalRect {
    if !has_area(overflow) {
        return content;
    }
    union(content, overflow)
}

fn has_area(rect: PhysicalRect) -> bool {
    rect.width() > LayoutUnit::zero() && rect.height() > LayoutUnit::zero()
}

fn directions(style: &ComputedStyle) -> (bool, bool) {
    let direction = style.direction.writing_direction(style.writing_mode);
    let mut x = if direction.is_horizontal() {
        direction.is_rtl()
    } else {
        direction.is_flipped_blocks()
    };
    let mut y = !direction.is_horizontal()
        && (direction.is_rtl() != (style.writing_mode == WritingMode::SidewaysLr));
    if matches!(style.display, Display::Flex | Display::InlineFlex) {
        let column = matches!(
            style.flex_direction,
            FlexDirection::Column | FlexDirection::ColumnReverse
        );
        let reverse = matches!(
            style.flex_direction,
            FlexDirection::RowReverse | FlexDirection::ColumnReverse
        );
        let inline_reverse = if column {
            style.flex_wrap == FlexWrap::WrapReverse
        } else {
            reverse
        };
        let block_reverse = if column {
            reverse
        } else {
            style.flex_wrap == FlexWrap::WrapReverse
        };
        if direction.is_horizontal() {
            x ^= inline_reverse;
            y ^= block_reverse;
        } else {
            x ^= block_reverse;
            y ^= inline_reverse;
        }
    }
    (x, y)
}

pub fn overflow_pair(style: &ComputedStyle) -> (Overflow, Overflow) {
    box_overflow::overflow_pair_for_box(
        style.overflow_x,
        style.overflow_y,
        style.display.is_table_wrapper(),
    )
}

fn is_scrollable_pair((x, y): (Overflow, Overflow)) -> bool {
    [x, y]
        .iter()
        .any(|value| matches!(value, Overflow::Hidden | Overflow::Auto | Overflow::Scroll))
}

pub(crate) fn is_replaced_layout_box(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    let item = doc.node(node);
    // Children of an `img` are only ever its fallback content. Block layout
    // lays them out, so the box is not replaced then, with or without the
    // engine's mark (`image-alt-columns` of `nested-columns-v1`).
    let image_box = item.is_image_box() && doc.children(node).next().is_none();
    replaced_box::has_replaced_box(item.tag, item.replaced.as_ref(), image_box)
}

/// A textarea is sized like a replaced box but scrolls the text it edits.
pub(crate) fn scrolls_own_text(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    doc.node(node).form_control == Some(div_dom::FormControlRole::TextArea)
}

pub(crate) fn viewport_defining_element(doc: &dyn LayoutDocument) -> Option<NodeId> {
    if doc.body_overflow_is_propagated() {
        doc.body_element()
    } else {
        doc.document_element()
    }
}

/// Used overflow belongs to the retained layout box, not the specified style.
/// LayoutBlock ignores local overflow on the viewport-defining HTML/body box;
/// LayoutReplaced clips non-visible overflow without creating a scrollport.
pub(crate) fn used_overflow_pair_with_layout(
    doc: &dyn LayoutDocument,
    node: NodeId,
) -> (Overflow, Overflow) {
    let item = doc.node(node);
    if (item.tag == ElementTag::Fieldset
        && doc.layout_box_role(node) == crate::layout_context::LayoutBoxRole::Authored)
        || Some(node) == viewport_defining_element(doc)
        || matches!(
            item.style.display,
            Display::Inline
                | Display::TableRow
                | Display::TableRowGroup
                | Display::TableHeaderGroup
                | Display::TableFooterGroup
                | Display::TableColumn
                | Display::TableColumnGroup
        ) && !is_replaced_layout_box(doc, node)
    {
        return (Overflow::Visible, Overflow::Visible);
    }
    let pair = overflow_pair(&item.style);
    if is_replaced_layout_box(doc, node) && !scrolls_own_text(doc, node) {
        let clip = |value| {
            if value == Overflow::Visible {
                value
            } else {
                Overflow::Clip
            }
        };
        (clip(pair.0), clip(pair.1))
    } else {
        pair
    }
}

pub(crate) fn is_scroll_container(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    is_scrollable_pair(used_overflow_pair_with_layout(doc, node))
}

pub(crate) fn has_overflow_clip(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    let (x, y) = used_overflow_pair_with_layout(doc, node);
    x != Overflow::Visible || y != Overflow::Visible
}

fn reachable(rect: PhysicalRect, client: PhysicalRect, x: bool, y: bool) -> PhysicalRect {
    let left = if x {
        rect.x().min_of(client.right())
    } else {
        rect.x().max_of(client.x())
    };
    let right = if x {
        rect.right().min_of(client.right())
    } else {
        rect.right().max_of(client.x())
    };
    let top = if y {
        rect.y().min_of(client.bottom())
    } else {
        rect.y().max_of(client.y())
    };
    let bottom = if y {
        rect.bottom().min_of(client.bottom())
    } else {
        rect.bottom().max_of(client.y())
    };
    PhysicalRect::from_xywh(left, top, right - left, bottom - top)
}

fn scrollable_child_offset(child: &Fragment) -> PhysicalOffset {
    // Sticky is a paint/scroll adjustment. Its retained normal offset owns
    // scrollable overflow, just like Blink's unchanged fragment child offset.
    child
        .sticky_timeline_geometry
        .as_ref()
        .map_or(child.offset, |geometry| {
            geometry.parent_relative_normal_offset
        })
}

/// Whether a block in the flow is among the children of `parent`.
fn holds_blocks(doc: &dyn LayoutDocument, parent: &Fragment) -> bool {
    parent.children.iter().any(|child| {
        #[cfg(test)]
        tests::LOOKED_AT.set(tests::LOOKED_AT.get() + 1);
        !child.node_id.is_none() && {
            let style = &doc.node(child.node_id).style;
            child.owns_element_box()
                && style.float == div_style::Float::None
                && !style.position.is_absolutely_positioned()
        }
    })
}

/// The box a child takes in the flow, whose end the padding follows
/// (`tests/fidelity/fixtures/padded-line-scroll-v1`): without a relative
/// offset, and for a line as wide as what is in it.
fn in_flow_bounds(
    doc: &dyn LayoutDocument,
    parent: &Fragment,
    child: &Fragment,
    offset: PhysicalOffset,
    is_among_blocks: impl FnOnce() -> bool,
) -> PhysicalRect {
    let unmoved = |child: &Fragment, offset: PhysicalOffset| {
        if child.node_id.is_none() || child.kind != FragmentKind::Box {
            return offset;
        }
        let style = &doc.node(child.node_id).style;
        if style.position != div_style::Position::Relative {
            return offset;
        }
        let height = if doc.node(parent.node_id).style.height.is_auto() {
            LayoutUnit::zero()
        } else {
            parent.size.height - parent.border.block_sum() - parent.padding.block_sum()
        };
        let width = parent.size.width - parent.border.inline_sum() - parent.padding.inline_sum();
        let moved = crate::relative::compute_relative_offset(style, width, height);
        PhysicalOffset::new(offset.left - moved.left, offset.top - moved.top)
    };
    let offset = unmoved(child, offset);
    // Lines among blocks are in an anonymous block, as wide as its parent.
    if !child.node_id.is_none() || child.kind != FragmentKind::Box || is_among_blocks() {
        if child.kind == FragmentKind::Box && !child.node_id.is_none() {
            return crate::scroll_child_margins::margin_box(doc, parent, child, offset);
        }
        return PhysicalRect::new(offset, child.size);
    }
    let width = parent.size.width - parent.border.inline_sum() - parent.padding.inline_sum();
    let writing_mode = doc.node(parent.node_id).style.writing_mode;
    let mut line: Option<PhysicalRect> = None;
    for item in &child.children {
        let at = unmoved(item, scrollable_child_offset(item));
        let is_atomic = item.kind == FragmentKind::Box
            && !item.node_id.is_none()
            && !item.is_inline_box_fragment;
        let margin = if is_atomic {
            crate::block::resolve_margins(&doc.node(item.node_id).style, width)
        } else {
            item.margin
        };
        let bounds = if writing_mode.is_horizontal() {
            PhysicalRect::from_xywh(
                at.left - margin.left,
                LayoutUnit::zero(),
                item.size.width + margin.inline_sum(),
                child.size.height,
            )
        } else {
            PhysicalRect::from_xywh(
                LayoutUnit::zero(),
                at.top - margin.top,
                child.size.width,
                item.size.height + margin.block_sum(),
            )
        };
        line = Some(line.map_or(bounds, |line| union(line, bounds)));
    }
    let line = line.map_or(
        PhysicalRect::new(PhysicalOffset::zero(), child.size),
        |line| without_hanging_spaces(child, line),
    );
    // The padding follows the whole of a line that `text-overflow` cut
    // (padded-line-scroll-v1, `ellipsis`).
    let line = match child.overflow_rect.filter(|_| writing_mode.is_horizontal()) {
        Some(uncut) => union(line, uncut),
        None => line,
    };
    PhysicalRect::from_xywh(
        offset.left + line.x(),
        offset.top + line.y(),
        line.width(),
        line.height(),
    )
}

/// The last text of a line in the order of the document, and where it starts
/// in the line.
fn last_text(line: &Fragment) -> Option<(&Fragment, PhysicalOffset)> {
    let mut last: Option<(&Fragment, PhysicalOffset)> = None;
    for child in &line.children {
        let found = if child.kind == FragmentKind::Text {
            Some((child, child.offset))
        } else if child.is_inline_box_fragment {
            last_text(child).map(|(text, at)| {
                let at =
                    PhysicalOffset::new(child.offset.left + at.left, child.offset.top + at.top);
                (text, at)
            })
        } else {
            None
        };
        if let Some(found) = found {
            if last.is_none_or(|last| found.0.text_start >= last.0.text_start) {
                last = Some(found);
            }
        }
    }
    last
}

/// `bounds`, which hold what is on `line`, without the preserved spaces that
/// hang past the line's end (CSS Text 3, section 4.1.3). Nothing scrolls to
/// them (`tests/fidelity/fixtures/padded-line-scroll-v1`, box
/// `pre-wrap-spaces`).
fn without_hanging_spaces(line: &Fragment, bounds: PhysicalRect) -> PhysicalRect {
    let Some((text, at)) = last_text(line) else {
        return bounds;
    };
    let (Some(style), Some(content), Some(shape)) = (
        &text.inherited_style,
        &text.text_content,
        &text.shape_result,
    ) else {
        return bounds;
    };
    if style.white_space != div_style::WhiteSpace::PreWrap {
        return bounds;
    }
    let spaces = content.len() - content.trim_end_matches([' ', '\t']).len();
    let characters = shape.num_characters;
    if spaces == 0 || spaces > characters {
        return bounds;
    }
    let hanging = LayoutUnit::from_f32(shape.width_for_range(characters - spaces, characters));
    let is_rtl = style.direction == div_style::Direction::Rtl;
    let (left, top, right, bottom) = (bounds.x(), bounds.y(), bounds.right(), bounds.bottom());
    // Other things on the line can reach further than its text.
    let at_far_end = |end: LayoutUnit, text_end: LayoutUnit, line_end: LayoutUnit| {
        if end > text_end {
            end
        } else {
            end.min_of((text_end - hanging).max_of(line_end))
        }
    };
    let at_near_end = |end: LayoutUnit, text_end: LayoutUnit| {
        if end < text_end {
            end
        } else {
            end.max_of((text_end + hanging).min_of(LayoutUnit::zero()))
        }
    };
    let (left, top, right, bottom) = match (style.writing_mode, is_rtl) {
        (div_style::WritingMode::HorizontalTb, false) => {
            let right = at_far_end(right, at.left + text.size.width, line.size.width);
            (left, top, right, bottom)
        }
        (div_style::WritingMode::HorizontalTb, true) => {
            (at_near_end(left, at.left), top, right, bottom)
        }
        // The text of `sideways-lr` runs upwards.
        (mode, _) if (mode == div_style::WritingMode::SidewaysLr) == is_rtl => {
            let bottom = at_far_end(bottom, at.top + text.size.height, line.size.height);
            (left, top, right, bottom)
        }
        _ => (left, at_near_end(top, at.top), right, bottom),
    };
    PhysicalRect::from_xywh(left, top, right - left, bottom - top)
}

/// `eye` is the perspective the child is in, in its own coordinates.
fn propagated(
    doc: &dyn LayoutDocument,
    child: &Fragment,
    eye: Option<Perspective>,
) -> PhysicalRect {
    let border = child.border_box_rect();
    let Some(area) = child.scroll_area else {
        let mut rect = child.scrollable_overflow();
        if child.node_id.is_none() || !child.owns_element_box() {
            // Anonymous line wrappers and borrowed layout helpers retain the available inline size, even
            // when nowrap children extend beyond it. They have no principal
            // node or scroll area; propagate their descendants in the same
            // physical coordinates instead of treating that size as a clip.
            for descendant in &child.children {
                let offset = scrollable_child_offset(descendant);
                let eye = eye.map(|eye| eye.from_child(offset));
                let mut overflow = propagated(doc, descendant, eye);
                overflow.offset.left = overflow.offset.left + offset.left;
                overflow.offset.top = overflow.offset.top + offset.top;
                rect = with_overflow(rect, overflow);
            }
        }
        if child.node_id.is_none() && child.kind == FragmentKind::Box {
            rect = without_hanging_spaces(child, rect);
        }
        return rect;
    };
    let style = child.layout_style(&doc.node(child.node_id).style);
    let mut rect = border;
    // Paint containment establishes a formatting context, but its clipped
    // descendants still contribute to ancestor scrolling through clip margins.
    // Only actual layout containment suppresses their overflow propagation.
    let owned = child.owns_element_box();
    let paint_contained = owned && style.has_paint_containment();
    let layout_contained = owned
        && (style.contain.contains(Containment::LAYOUT)
            || style.container_type != ContainerType::Normal);
    if !layout_contained && style.display != Display::Inline {
        let mut content = area.content_rect;
        let applies_clip_margin = owned
            && ((area.overflow_x == Overflow::Clip && area.overflow_y == Overflow::Clip)
                || (paint_contained && !style.is_scroll_container()));
        if applies_clip_margin {
            // A clip margin exposes child overflow to enclosing scrollports.
            // Preserve the actual child extent, intersect it with the authored
            // visual box plus margin, then retain the child's own border box.
            // Blink: ScrollableOverflowCalculator::ScrollableOverflowForChild.
            content = union(content, child.scrollable_overflow());
            let margin = LayoutUnit::from_f32(style.overflow_clip_margin.max(0.0));
            let insets = match style.overflow_clip_box {
                OverflowClipBox::BorderBox => BoxStrut::zero(),
                OverflowClipBox::PaddingBox => child.border,
                OverflowClipBox::ContentBox => BoxStrut::new(
                    child.border.top + child.padding.top,
                    child.border.right + child.padding.right,
                    child.border.bottom + child.padding.bottom,
                    child.border.left + child.padding.left,
                ),
            };
            let mut outsets = BoxStrut::new(
                margin - insets.top,
                margin - insets.right,
                margin - insets.bottom,
                margin - insets.left,
            );
            if let Some(direction) = child.fragmentation_writing_direction {
                if direction.is_horizontal() {
                    if !child.is_first_for_node {
                        outsets.top = LayoutUnit::zero();
                    }
                    if !child.is_last_for_node {
                        outsets.bottom = LayoutUnit::zero();
                    }
                } else if direction.is_flipped_blocks() {
                    if !child.is_first_for_node {
                        outsets.right = LayoutUnit::zero();
                    }
                    if !child.is_last_for_node {
                        outsets.left = LayoutUnit::zero();
                    }
                } else {
                    if !child.is_first_for_node {
                        outsets.left = LayoutUnit::zero();
                    }
                    if !child.is_last_for_node {
                        outsets.right = LayoutUnit::zero();
                    }
                }
            }
            let left = content.x().max_of(-outsets.left);
            let top = content.y().max_of(-outsets.top);
            let right = content.right().min_of(child.size.width + outsets.right);
            let bottom = content.bottom().min_of(child.size.height + outsets.bottom);
            content = PhysicalRect::from_xywh(
                left,
                top,
                (right - left).clamp_negative_to_zero(),
                (bottom - top).clamp_negative_to_zero(),
            );
        } else if area.overflow_x != Overflow::Visible || paint_contained {
            content.offset.left = LayoutUnit::zero();
            content.size.width = child.size.width;
        }
        if (area.overflow_y != Overflow::Visible || paint_contained) && !applies_clip_margin {
            content.offset.top = LayoutUnit::zero();
            content.size.height = child.size.height;
        }
        rect = union(rect, content);
    }
    if owned && style.has_transform() {
        let used = crate::perspective::seen(child, style, eye);
        rect = crate::transform::transformed_overflow_rect(used.local_applied, rect);
    }
    rect
}

/// One physical client rectangle for retained scrolling and public scrollbar
/// geometry, including captioned-table used borders and owned continuations.
pub(crate) fn client_rect(fragment: &Fragment, gutters: BoxStrut) -> PhysicalRect {
    let border_box = fragment.border_box_rect();
    let border = ScrollArea::used_border(fragment);
    PhysicalRect::new(
        PhysicalOffset::new(
            border_box.x() + border.left + gutters.left,
            border_box.y() + border.top + gutters.top,
        ),
        PhysicalSize::new(
            (border_box.width() - border.inline_sum() - gutters.inline_sum())
                .clamp_negative_to_zero(),
            (border_box.height() - border.block_sum() - gutters.block_sum())
                .clamp_negative_to_zero(),
        ),
    )
}

pub(crate) fn populate(doc: &dyn LayoutDocument, fragment: &mut Fragment) {
    populate_with(doc, fragment, None, crate::retained::keeps_stages(doc));
}

/// `eye` is the perspective the fragment is in, in its own coordinates.
fn populate_with(
    doc: &dyn LayoutDocument,
    fragment: &mut Fragment,
    eye: Option<Perspective>,
    keeps: bool,
) {
    let eye = Perspective::for_children(doc, fragment, eye);
    // What an eye sees depends on more than the tree of the children.
    let settles = keeps && eye.is_none();
    fragment
        .children
        .settle(Stage::ScrollAreas, settles, |child| {
            let eye = eye.map(|eye| eye.from_child(scrollable_child_offset(child)));
            populate_with(doc, child, eye, keeps);
        });
    install_area(fragment, compute_area(doc, fragment, eye));
}

fn install_area(fragment: &mut Fragment, area: Option<ScrollArea>) {
    // Only the viewport can need a write to the extra geometry.
    if let (Some(mut viewport), Some(area)) = (fragment.viewport_scrollport, area) {
        viewport.content_rect = area.content_rect;
        fragment.viewport_scrollport = Some(viewport);
    }
    fragment.scroll_area = area;
}

fn compute_area(
    doc: &dyn LayoutDocument,
    fragment: &Fragment,
    eye: Option<Perspective>,
) -> Option<ScrollArea> {
    if let Some(mut viewport) = fragment.viewport_scrollport {
        viewport.content_rect = viewport_content_rect(
            doc,
            fragment,
            viewport.layout_box_rect,
            viewport.client_rect,
            viewport.negative_x,
            viewport.negative_y,
        );
        return Some(ScrollArea {
            client_rect: viewport.client_rect,
            content_rect: viewport.content_rect,
            contents_snap_origin: viewport.client_rect.offset,
            overflow_x: viewport.overflow_x,
            overflow_y: viewport.overflow_y,
            negative_x: viewport.negative_x,
            negative_y: viewport.negative_y,
            table_gutters: PhysicalSize::zero(),
            integer_offsets: false,
        });
    }
    if !fragment.owns_layout_box()
        || fragment.kind != FragmentKind::Box
        || matches!(fragment.table_part, Some(FragmentTablePart::GridDecoration))
    {
        return None;
    }
    let style = fragment.layout_style(&doc.node(fragment.node_id).style);
    let (overflow_x, overflow_y) = if fragment.anonymous_layout_box.is_some() {
        overflow_pair(style)
    } else {
        used_overflow_pair_with_layout(doc, fragment.node_id)
    };
    let (negative_x, negative_y) = directions(style);
    let border_box = fragment.border_box_rect();
    let gutters = fragment
        .element_scrollbars
        .map_or(BoxStrut::zero(), |bars| bars.insets);
    let client = client_rect(fragment, gutters);
    let mut content = client;
    let mut inflow = fragment.grid_tracks;
    // Only a box that scrolls has its padding after what is in the flow.
    let scrolls = is_scrollable_pair((overflow_x, overflow_y));
    let among_blocks = std::cell::OnceCell::new();
    for child in fragment
        .children
        .iter()
        .filter(|_| !is_replaced_layout_box(doc, fragment.node_id))
    {
        // This empty native paint helper has no counterpart among Chromium's
        // CSS table children. The wrapper, captions, rows and cells own the
        // real extents; the grid border contributes separately when collapsed.
        if matches!(child.table_part, Some(FragmentTablePart::GridDecoration)) {
            continue;
        }
        let offset = scrollable_child_offset(child);
        let eye = eye.map(|eye| eye.from_child(offset));
        let mut child_rect = propagated(doc, child, eye);
        child_rect.offset.left = child_rect.offset.left + offset.left;
        child_rect.offset.top = child_rect.offset.top + offset.top;
        // What lies wholly before the start of a box that scrolls can't be
        // reached. Any other box counts how far it goes the other way, but
        // the rest of a box in a later column still holds the children of the
        // earlier ones, above its start.
        let reached = reachable(child_rect, client, negative_x, negative_y);
        let clips = scrolls || !fragment.is_first_for_node;
        if has_area(if clips { reached } else { child_rect }) {
            content = union(content, reached);
        }
        if scrolls
            && fragment.grid_tracks.is_none()
            && (child.node_id.is_none()
                || !doc
                    .node(child.node_id)
                    .style
                    .position
                    .is_absolutely_positioned())
        {
            let bounds = in_flow_bounds(doc, fragment, child, offset, || {
                *among_blocks.get_or_init(|| holds_blocks(doc, fragment))
            });
            inflow = Some(inflow.map_or(bounds, |current| union(current, bounds)));
        }
    }
    if let Some((left, right, height)) =
        crate::text_control::textarea_extent(doc.source_document(), fragment)
    {
        // The editor box fills the content width; its lines may overflow it.
        let padding = ScrollArea::used_padding(fragment);
        let height = LayoutUnit::from_f32(height);
        let editor = PhysicalRect::from_xywh(
            client.x(),
            client.y(),
            client.width(),
            height + padding.top + padding.bottom,
        );
        let left = LayoutUnit::from_f32(left);
        let lines = PhysicalRect::from_xywh(
            client.x() + padding.left + left,
            client.y() + padding.top,
            LayoutUnit::from_f32(right) - left,
            height,
        );
        content = union(content, reachable(editor, client, negative_x, negative_y));
        content = union(content, reachable(lines, client, negative_x, negative_y));
    }
    if scrolls {
        if let Some(inflow) = inflow {
            let padding = PhysicalRect::from_xywh(
                inflow.x() - fragment.padding.left,
                inflow.y() - fragment.padding.top,
                inflow.width() + fragment.padding.left + fragment.padding.right,
                inflow.height() + fragment.padding.top + fragment.padding.bottom,
            );
            content = union(content, reachable(padding, client, negative_x, negative_y));
        }
    }
    // ScrollableOverflowCalculator::AddTableSelfRect includes the table's
    // own box when its borders are collapsed. Separated borders are excluded.
    if fragment.owns_element_box()
        && matches!(style.display, Display::Table | Display::InlineTable)
        && style.border_collapse == BorderCollapse::Collapse
    {
        content = union(
            content,
            reachable(border_box, client, negative_x, negative_y),
        );
    }
    Some(ScrollArea {
        client_rect: client,
        content_rect: content,
        contents_snap_origin: PhysicalOffset::new(
            client.x() - border_box.x(),
            client.y() - border_box.y(),
        ),
        overflow_x,
        overflow_y,
        negative_x,
        negative_y,
        table_gutters: if style.display.is_table_wrapper() {
            PhysicalSize::new(gutters.inline_sum(), gutters.block_sum())
        } else {
            PhysicalSize::zero()
        },
        integer_offsets: true,
    })
}

/// Recompute viewport overflow from its actual principal layout rectangle and
/// current descendants. The later restored outside size includes gutters and
/// is not a substitute for that original own size/padding contribution.
pub(crate) fn viewport_content_rect(
    doc: &dyn LayoutDocument,
    fragment: &Fragment,
    layout_box_rect: PhysicalRect,
    client: PhysicalRect,
    negative_x: bool,
    negative_y: bool,
) -> PhysicalRect {
    let mut content = union(
        client,
        reachable(layout_box_rect, client, negative_x, negative_y),
    );
    let root = doc.root();
    let root_establishes_transform_containing_block =
        doc.node(root).style.has_transform_containing_block();
    let eye = Perspective::for_children(doc, fragment, None);
    for child in &fragment.children {
        // Chromium ScrollableOverflowCalculator::AddChild excludes a fixed
        // direct child of the view. Resolve that ownership from the actual
        // positioned metadata; a fixed box in a transformed CB still contributes
        // through its ordinary ancestor, and unresolved/helper boxes remain.
        if child.owns_element_box() {
            let style = child.layout_style(&doc.node(child.node_id).style);
            if child.is_fixed_to_viewport(style, root, root_establishes_transform_containing_block)
            {
                continue;
            }
        }
        let offset = scrollable_child_offset(child);
        let eye = eye.map(|eye| eye.from_child(offset));
        let mut rect = propagated(doc, child, eye);
        rect.offset.left = rect.offset.left + offset.left;
        rect.offset.top = rect.offset.top + offset.top;
        content = union(content, reachable(rect, client, negative_x, negative_y));
    }
    content
}

/// Dependencies discovered while refreshing retained transform overflow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetainedOverflowUpdate {
    pub transforms_changed: bool,
    pub ranges_changed: bool,
    /// Actual scrollbar space or conservative projective geometry requires
    /// layout. Ordinary two-dimensional transform updates retain box sizing.
    pub requires_layout: bool,
}

/// Refresh the owned transform and scroll geometry without measuring boxes.
/// Blink147 RecalcScrollableOverflowNG uses the existing fragment tree; an auto
/// scrollbar existence change schedules layout before publishing dimensions.
pub fn refresh_fragment_overflow(
    document: &Document,
    fragment: &mut Fragment,
) -> RetainedOverflowUpdate {
    let mut update = RetainedOverflowUpdate::default();
    refresh(document, Target::Unique(fragment), None, None, &mut update);
    update
}

// A layout and its cached measurements can share thousands of fragments.
// Read those lists in place. Only a changed result needs a private copy,
// and a list already private to this tree can be updated directly.
enum Target<'a> {
    Unique(&'a mut Fragment),
    Shared(&'a Fragment),
    Changed(Box<Fragment>),
}

impl Target<'_> {
    fn read(&self) -> &Fragment {
        match self {
            Self::Unique(f) => f,
            Self::Shared(f) => f,
            Self::Changed(f) => f,
        }
    }

    // Keep the large fragment copy off the recursive stack.
    #[inline(never)]
    fn edit(&mut self) -> &mut Fragment {
        if let Self::Shared(original) = self {
            *self = Self::Changed(Box::new((**original).clone()));
        }
        match self {
            Self::Unique(f) => f,
            Self::Changed(f) => f,
            Self::Shared(_) => unreachable!(),
        }
    }

    #[inline(never)]
    fn replace(&mut self, index: usize, fragment: &mut Fragment) {
        std::mem::swap(&mut self.edit().children[index], fragment);
    }

    fn private_children(&mut self) -> Option<&mut [Fragment]> {
        match self {
            Self::Unique(f) => f.children.private_for_overflow(),
            Self::Changed(f) => f.children.private_for_overflow(),
            Self::Shared(_) => None,
        }
    }
}

// Only allocate a new transform if the resolved value has changed.
fn refresh_transform(
    document: &Document,
    target: &mut Target<'_>,
    eye: Option<Perspective>,
    update: &mut RetainedOverflowUpdate,
) {
    let fragment = target.read();
    if fragment.owns_element_box() {
        let style = &document.node(fragment.node_id).style;
        let resolved = style
            .has_transform()
            .then(|| crate::perspective::seen(fragment, style, eye));
        if fragment.resolved_transform.as_deref() != resolved.as_ref() {
            update.transforms_changed = true;
            let old = fragment.resolved_transform.as_deref();
            if [old, resolved.as_ref()]
                .into_iter()
                .flatten()
                .any(|used| !used.local_applied.is_2d())
                || style
                    .native_transform
                    .as_ref()
                    .is_some_and(div_style::transform_contains_3d)
            {
                update.requires_layout = true;
            }
            target.edit().resolved_transform = resolved.map(std::sync::Arc::new);
        }
    } else if fragment.resolved_transform.is_some() {
        target.edit().resolved_transform = None;
    }
}

// Transforms read the parent on the way down. Scroll areas read the
// updated children on the way back up. They use different child offsets.
fn refresh(
    document: &Document,
    mut target: Target<'_>,
    transform_eye: Option<Perspective>,
    scroll_eye: Option<Perspective>,
    update: &mut RetainedOverflowUpdate,
) -> Option<Box<Fragment>> {
    refresh_transform(document, &mut target, transform_eye, update);
    let fragment = target.read();
    let transform_eye = Perspective::for_children(document, fragment, transform_eye);
    let scroll_eye = Perspective::for_children(document, fragment, scroll_eye);
    if !fragment.children.is_empty() {
        if let Some(children) = target.private_children() {
            for child in children {
                let transform = transform_eye.map(|eye| eye.from_child(child.offset));
                let scroll = scroll_eye.map(|eye| eye.from_child(scrollable_child_offset(child)));
                refresh(document, Target::Unique(child), transform, scroll, update);
            }
        } else {
            for index in 0..target.read().children.len() {
                let child = &target.read().children[index];
                let transform = transform_eye.map(|eye| eye.from_child(child.offset));
                let scroll = scroll_eye.map(|eye| eye.from_child(scrollable_child_offset(child)));
                if let Some(mut changed) =
                    refresh(document, Target::Shared(child), transform, scroll, update)
                {
                    target.replace(index, &mut changed);
                }
            }
        }
    }

    let fragment = target.read();
    let area = compute_area(document, fragment, scroll_eye);
    let resized = area != fragment.scroll_area;
    update.ranges_changed |= resized;
    if resized
        || fragment
            .viewport_scrollport
            .zip(area)
            .is_some_and(|(port, area)| port.content_rect != area.content_rect)
    {
        install_area(target.edit(), area);
    }
    let fragment = target.read();
    update.requires_layout |= crate::scrollbars::retained_requires_layout(document, fragment);
    if let Some(viewport) = fragment.viewport_scrollport {
        let enabled = viewport.scrollbar_thickness > LayoutUnit::zero();
        let horizontal = enabled
            && (viewport.overflow_x == Overflow::Scroll
                || viewport.overflow_x == Overflow::Auto
                    && (viewport.content_rect.x() < viewport.client_rect.x()
                        || viewport.content_rect.right() > viewport.client_rect.right()));
        let vertical = enabled
            && (viewport.overflow_y == Overflow::Scroll
                || viewport.overflow_y == Overflow::Auto
                    && (viewport.content_rect.y() < viewport.client_rect.y()
                        || viewport.content_rect.bottom() > viewport.client_rect.bottom()));
        update.requires_layout |=
            (horizontal, vertical) != (viewport.horizontal_scrollbar, viewport.vertical_scrollbar);
    }

    match target {
        Target::Changed(fragment) => Some(fragment),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FragmentBoxOwnership;
    use div_geometry::Length;
    use div_style::{TransformList, TransformOperation};

    thread_local! {
        /// The children that `holds_blocks` looked at.
        pub(super) static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn an_ordinary_line_needs_no_additional_geometry() {
        let mut doc = Document::new();
        let block = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(block, |style| style.display = Display::Block);
        doc.append_child(doc.root(), block);
        let text = doc.create_node(ElementTag::Text);
        doc.node_mut(text).text = Some("Line".into());
        doc.append_child(block, text);
        let size = LayoutUnit::from_i32(400);
        let space = crate::ConstraintSpace::for_root(size, size);
        let mut result = crate::block_layout(&doc, block, &space);
        populate(&doc, &mut result);
        fn check(fragment: &Fragment) -> bool {
            assert!(fragment.details.is_none(), "{:?}", fragment.kind);
            let mut has_text = fragment.shape_result.is_some();
            for child in fragment.children.iter() {
                has_text |= check(child);
            }
            has_text
        }
        assert!(check(&result));
    }

    #[test]
    fn the_lines_of_a_box_are_looked_over_once() {
        const LINES: i32 = 2000;
        let mut doc = Document::new();
        let block = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), block);
        for (overflow, most) in [(Overflow::Visible, 0), (Overflow::Auto, LINES as usize)] {
            doc.update_resolved_style(block, |style| {
                style.display = Display::Block;
                (style.overflow_x, style.overflow_y) = (overflow, overflow);
            });
            let size =
                |height| PhysicalSize::new(LayoutUnit::from_i32(100), LayoutUnit::from_i32(height));
            let mut fragment = Fragment::new_box(block, size(50));
            for line in 0..LINES {
                let mut child = Fragment::new_box(div_dom::NodeId::NONE, size(10));
                child.offset.top = LayoutUnit::from_i32(line * 10);
                fragment.children.push(child);
            }
            LOOKED_AT.set(0);
            populate(&doc, &mut fragment);
            assert!(LOOKED_AT.get() <= most, "{overflow:?}: {}", LOOKED_AT.get());
            let content = fragment.scroll_area.unwrap().content_rect;
            assert_eq!(content.bottom(), LayoutUnit::from_i32(LINES * 10));
        }
    }

    /// A child 50px nearer than the eye's 100px plane looks twice as large
    /// around the middle, so 50px of it stick out on each side. Chromium 147
    /// gives `scrollWidth` and `scrollHeight` 150 for the same page.
    #[test]
    fn a_layout_scrolls_to_what_perspective_enlarges() {
        let mut doc = Document::new();
        let scroller = doc.create_node(ElementTag::Div);
        let child = doc.create_node(ElementTag::Div);
        let root = doc.root();
        doc.append_child(root, scroller);
        doc.append_child(scroller, child);
        for node in [scroller, child] {
            doc.update_resolved_style(node, |style| {
                style.display = Display::Block;
                (style.width, style.height) = (Length::px(100.0), Length::px(100.0));
            });
        }
        doc.update_resolved_style(scroller, |style| {
            (style.overflow_x, style.overflow_y) = (Overflow::Hidden, Overflow::Hidden);
            style.perspective = Length::px(100.0);
        });
        doc.update_resolved_style(child, |style| {
            let nearer = TransformOperation::Translate3d(
                Length::zero().into(),
                Length::zero().into(),
                Length::px(50.0).into(),
            );
            style.native_transform = Some(TransformList(vec![nearer]));
        });
        let viewport = LayoutUnit::from_i32(400);
        let space = crate::ConstraintSpace::for_root(viewport, viewport);
        let mut fragment = crate::block_layout(&doc, root, &space);
        crate::finalize_fragment_transforms(&doc, &mut fragment);
        fn area(fragment: &Fragment, node: div_dom::NodeId) -> Option<ScrollArea> {
            let own = fragment.scroll_area.filter(|_| fragment.node_id == node);
            own.or_else(|| fragment.children.iter().find_map(|child| area(child, node)))
        }
        let content = area(&fragment, scroller).unwrap().content_rect;
        assert_eq!(
            (content.right(), content.bottom()),
            (LayoutUnit::from_i32(150), LayoutUnit::from_i32(150))
        );
        assert_eq!(
            refresh_fragment_overflow(&doc, &mut fragment),
            RetainedOverflowUpdate::default()
        );
    }

    #[test]
    fn refresh_only_detaches_lists_on_a_changed_path() {
        let mut doc = Document::new();
        let owner = doc.create_node(ElementTag::Div);
        let size = PhysicalSize::new(LayoutUnit::from_i32(100), LayoutUnit::from_i32(50));
        let mut root = Fragment::new_box(owner, size);
        for _ in 0..2 {
            let parent = doc.create_node(ElementTag::Div);
            let leaf = doc.create_node(ElementTag::Div);
            doc.append_child(owner, parent);
            doc.append_child(parent, leaf);
            let mut child = Fragment::new_box(parent, size);
            child.children.push(Fragment::new_box(leaf, size));
            root.children.push(child);
        }
        populate(&doc, &mut root);
        crate::finalize_fragment_transforms(&doc, &mut root);
        let cached = root.clone();
        assert_eq!(
            refresh_fragment_overflow(&doc, &mut root),
            RetainedOverflowUpdate::default()
        );
        assert!(root.children.shares_with(&cached.children));
        let changed = root.children[1].children[0].node_id;
        doc.update_resolved_style(changed, |style| {
            style.native_transform = Some(TransformList(vec![TransformOperation::Scale(4., 4.)]));
        });
        let mut fresh = root.clone();
        crate::finalize_fragment_transforms(&doc, &mut fresh);
        populate(&doc, &mut fresh);
        let update = refresh_fragment_overflow(&doc, &mut root);
        assert!(update.transforms_changed && update.ranges_changed);
        assert_eq!(root.scroll_area, fresh.scroll_area);
        assert_eq!(root.children[1].scroll_area, fresh.children[1].scroll_area);
        assert!(root.children[0]
            .children
            .shares_with(&cached.children[0].children));
        assert!(!root.children[1]
            .children
            .shares_with(&cached.children[1].children));
        assert!(cached.children[1].children[0].resolved_transform.is_none());
        assert_eq!(
            root.children[1].children[0].resolved_transform,
            fresh.children[1].children[0].resolved_transform
        );
        assert_eq!(
            refresh_fragment_overflow(&doc, &mut root),
            RetainedOverflowUpdate::default()
        );
    }

    #[test]
    fn shared_viewport_rechecks_scrollbars_and_perspective_on_each_update() {
        let mut doc = Document::new();
        let root = doc.root();
        let child = doc.create_node(ElementTag::Div);
        doc.append_child(root, child);
        doc.update_resolved_style(root, |style| style.perspective = Length::px(100.0));
        let lu = LayoutUnit::from_i32;
        let size = PhysicalSize::new(lu(100), lu(100));
        let mut viewport = Fragment::new_box(root, size);
        let rect = viewport.border_box_rect();
        viewport.viewport_scrollport = Some(crate::fragment::ViewportScrollport {
            layout_box_rect: rect,
            client_rect: rect,
            content_rect: rect,
            horizontal_scrollbar: false,
            vertical_scrollbar: false,
            scrollbar_thickness: lu(15),
            overlay_scrollbars: false,
            overflow_x: Overflow::Auto,
            overflow_y: Overflow::Auto,
            negative_x: false,
            negative_y: false,
        });
        viewport.children.push(Fragment::new_box(child, size));
        populate(&doc, &mut viewport);
        let cached = viewport.clone();
        let mut expected = viewport.clone();
        for distance in [Some(50.0), Some(20.0), None] {
            doc.update_resolved_style(child, |style| {
                style.native_transform = distance.map(|z| {
                    TransformList(vec![TransformOperation::Translate3d(
                        Length::zero().into(),
                        Length::zero().into(),
                        Length::px(z).into(),
                    )])
                });
            });
            crate::finalize_fragment_transforms(&doc, &mut expected);
            populate(&doc, &mut expected);
            let update = refresh_fragment_overflow(&doc, &mut viewport);
            assert!(update.transforms_changed && update.ranges_changed && update.requires_layout);
            assert_eq!(
                viewport.children[0].resolved_transform,
                expected.children[0].resolved_transform
            );
            assert_eq!(viewport.viewport_scrollport, expected.viewport_scrollport);
            assert_eq!(viewport.scroll_area, expected.scroll_area);
            assert_eq!(
                refresh_fragment_overflow(&doc, &mut viewport),
                RetainedOverflowUpdate {
                    requires_layout: distance.is_some(),
                    ..RetainedOverflowUpdate::default()
                }
            );
            assert_eq!(cached.viewport_scrollport.unwrap().content_rect, rect);
            assert!(cached.children[0].resolved_transform.is_none());
        }
    }

    #[test]
    fn retained_refresh_traverses_borrowed_helpers_without_duplicate_transforms() {
        let mut doc = Document::new();
        let owner = doc.create_node(ElementTag::Div);
        let child = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(owner, |style| {
            style.display = Display::Block;
            style.overflow_x = Overflow::Hidden;
            style.overflow_y = Overflow::Hidden;
        });
        doc.update_resolved_style(child, |style| style.display = Display::Block);
        let lu = LayoutUnit::from_i32;
        let mut fragment = Fragment::new_box(owner, PhysicalSize::new(lu(200), lu(150)));
        let mut helper = Fragment::new_box(owner, PhysicalSize::new(lu(100), lu(50)));
        helper.box_ownership = FragmentBoxOwnership::LayoutHelper;
        helper
            .children
            .push(Fragment::new_box(child, PhysicalSize::new(lu(100), lu(50))));
        fragment.children.push(helper);
        populate(&doc, &mut fragment);
        crate::finalize_fragment_transforms(&doc, &mut fragment);
        doc.update_resolved_style(child, |style| {
            style.native_transform = Some(div_style::TransformList(vec![
                div_style::TransformOperation::Scale(4.0, 4.0),
            ]));
        });
        let update = refresh_fragment_overflow(&doc, &mut fragment);
        assert!(update.transforms_changed && update.ranges_changed);
        assert!(!update.requires_layout);
        assert_eq!(fragment.scroll_area.unwrap().content_rect.width(), lu(250));
        assert!(fragment.children[0].scroll_area.is_none());
        assert_eq!(
            refresh_fragment_overflow(&doc, &mut fragment),
            RetainedOverflowUpdate::default()
        );
    }

    #[test]
    fn legal_bounds_snap_each_size_and_retain_the_fractional_rtl_origin() {
        let lu = LayoutUnit::from_f32;
        let rect = |x, width| PhysicalRect::from_xywh(lu(x), lu(0.0), lu(width), lu(80.75));
        for (client, content, expected_ltr, expected_rtl) in [
            (100.75, 180.25, (0.0, 79.0), (-79.0, 0.0)),
            (100.25, 180.75, (0.0, 81.0), (-80.0, 1.0)),
        ] {
            let mut area = ScrollArea {
                client_rect: rect(0.0, client),
                content_rect: PhysicalRect::from_xywh(lu(0.0), lu(0.0), lu(content), lu(160.25)),
                contents_snap_origin: PhysicalOffset::zero(),
                overflow_x: Overflow::Auto,
                overflow_y: Overflow::Auto,
                negative_x: false,
                negative_y: false,
                table_gutters: PhysicalSize::zero(),
                integer_offsets: true,
            };
            assert_eq!(area.limits(), (expected_ltr, (0.0, 79.0)));
            assert_eq!(area.clamp_offset(1e6, 1e6), (expected_ltr.1 as f32, 79.0));
            area.negative_x = true;
            area.content_rect.offset.left = lu(client - content);
            assert_eq!(area.limits(), (expected_rtl, (0.0, 79.0)));
            assert_eq!(area.clamp_offset(-1e6, -1e6), (expected_rtl.0 as f32, 0.0));
            assert_eq!(area.clamp_offset(1e6, 1e6), (expected_rtl.1 as f32, 79.0));
            area.overflow_x = Overflow::Clip;
            assert_eq!(area.limits().0, (0.0, 0.0));
        }
    }

    #[test]
    fn content_snapping_phase_excludes_the_principal_box_origin() {
        let lu = LayoutUnit::from_f32;
        let mut area = ScrollArea {
            client_rect: PhysicalRect::from_xywh(lu(23.5), lu(11.0), lu(100.25), lu(80.0)),
            content_rect: PhysicalRect::from_xywh(lu(23.5), lu(11.0), lu(180.75), lu(160.0)),
            contents_snap_origin: PhysicalOffset::new(lu(0.5), lu(0.0)),
            overflow_x: Overflow::Auto,
            overflow_y: Overflow::Auto,
            negative_x: false,
            negative_y: false,
            table_gutters: PhysicalSize::zero(),
            integer_offsets: true,
        };
        // Actual ClientLeft=.5 snaps180.75 to180; the caption/box position23
        // is not an additional content-size phase.
        assert_eq!(area.limits(), ((0.0, 80.0), (0.0, 80.0)));
        area.client_rect.offset.left = lu(49.5);
        area.content_rect.offset.left = lu(49.5);
        assert_eq!(area.limits(), ((0.0, 80.0), (0.0, 80.0)));
        area.contents_snap_origin.left = lu(0.0);
        assert_eq!(area.limits().0, (0.0, 81.0));
    }

    #[test]
    fn borrowed_style_helper_does_not_hide_native_ancestor_scroll_extent() {
        let mut doc = Document::new();
        let owner = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(owner, |style| {
            style.display = Display::Block;
            style.overflow_x = Overflow::Hidden;
            style.overflow_y = Overflow::Hidden;
        });
        let mut parent = Fragment::new_box(
            owner,
            PhysicalSize::new(LayoutUnit::from_i32(30), LayoutUnit::from_i32(10)),
        );
        let mut helper = Fragment::new_box(
            owner,
            PhysicalSize::new(LayoutUnit::from_i32(20), LayoutUnit::from_i32(10)),
        );
        helper.box_ownership = FragmentBoxOwnership::LayoutHelper;
        helper.children.push(Fragment::new_box(
            NodeId::NONE,
            PhysicalSize::new(LayoutUnit::from_i32(100), LayoutUnit::from_i32(10)),
        ));
        parent.children.push(helper);
        populate(&doc, &mut parent);
        assert!(parent.children[0].scroll_area.is_none());
        let area = parent.scroll_area.unwrap();
        assert_eq!(area.content_rect.width(), LayoutUnit::from_i32(100));
        assert_eq!(area.limits(), ((0.0, 70.0), (0.0, 0.0)));
    }
    #[test]
    fn continuation_used_edges_exclude_sides_without_mutating_source_or_clone_edges() {
        let mut doc = Document::new();
        let node = doc.create_node(ElementTag::Div);
        let lu = LayoutUnit::from_i32;
        let border = BoxStrut::new(lu(11), lu(13), lu(17), lu(19));
        let padding = BoxStrut::new(lu(3), lu(5), lu(7), lu(9));
        for mode in [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
        ] {
            for (first, last) in [(true, false), (false, false), (false, true), (true, true)] {
                let mut part = Fragment::new_box(node, PhysicalSize::new(lu(100), lu(80)));
                part.border = border;
                part.padding = padding;
                part.is_first_for_node = first;
                part.is_last_for_node = last;
                part.fragmentation_writing_direction =
                    Some(doc.node(node).style.direction.writing_direction(mode));
                let expected = |source: BoxStrut| match mode {
                    WritingMode::HorizontalTb => BoxStrut::new(
                        if first { source.top } else { lu(0) },
                        source.right,
                        if last { source.bottom } else { lu(0) },
                        source.left,
                    ),
                    WritingMode::VerticalRl => BoxStrut::new(
                        source.top,
                        if first { source.right } else { lu(0) },
                        source.bottom,
                        if last { source.left } else { lu(0) },
                    ),
                    WritingMode::VerticalLr => BoxStrut::new(
                        source.top,
                        if last { source.right } else { lu(0) },
                        source.bottom,
                        if first { source.left } else { lu(0) },
                    ),
                    _ => unreachable!(),
                };
                assert_eq!(ScrollArea::used_border(&part), expected(border));
                assert_eq!(ScrollArea::used_padding(&part), expected(padding));
                assert_eq!(ScrollArea::source_border(&part), border);
                assert_eq!(ScrollArea::source_padding(&part), padding);
                assert_eq!(part.border, border);
                assert_eq!(part.padding, padding);
                // Borrowed helpers do not acquire the source element's slice
                // policy; their stored structural edges remain authoritative.
                part.box_ownership = FragmentBoxOwnership::LayoutHelper;
                assert_eq!(ScrollArea::used_border(&part), border);
                assert_eq!(ScrollArea::used_padding(&part), padding);
                part.box_ownership = FragmentBoxOwnership::AuthoredElement;
                part.is_inline_box_fragment = true;
                assert_eq!(ScrollArea::used_border(&part), border);
                assert_eq!(ScrollArea::used_padding(&part), padding);
            }
        }
    }
}

// Public entry points retain the original native Document signatures.
pub fn used_overflow_pair(doc: &Document, node: NodeId) -> (Overflow, Overflow) {
    used_overflow_pair_with_layout(doc, node)
}

#[cfg(test)]
mod viewport_fixed_metadata_guards {
    use super::*;

    #[test]
    fn missing_positioned_metadata_is_not_a_viewport_fixed_proof() {
        let mut doc = Document::new();
        let root = doc.root();
        let fixed = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(fixed, |style| {
            style.display = Display::Block;
            style.position = div_style::Position::Fixed;
        });
        let lu = LayoutUnit::from_i32;
        let mut fragment = Fragment::new_box(root, PhysicalSize::new(lu(785), lu(600)));
        let child = Fragment::new_box(fixed, PhysicalSize::new(lu(800), lu(50)));
        assert!(child.owns_element_box());
        assert!(child.positioned_fragmentation.is_none());
        assert!(!child.is_fixed_to_viewport(&doc.node(fixed).style, root, false));
        fragment.children.push(child);
        let client = PhysicalRect::new(PhysicalOffset::zero(), fragment.size);
        let content = viewport_content_rect(&doc, &fragment, client, client, false, false);
        assert_eq!(content.size, PhysicalSize::new(lu(800), lu(600)));
        // An ordinary helper may borrow the same Fixed style. It also keeps
        // its retained extent without acquiring authored viewport ownership.
        fragment.children[0].box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
        let content = viewport_content_rect(&doc, &fragment, client, client, false, false);
        assert_eq!(content.size, PhysicalSize::new(lu(800), lu(600)));
    }
}
