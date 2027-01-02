//! Physical scrollbar space, separate from authored border and padding.

use crate::layout_context::LayoutDocument;
use crate::{block::block_layout_contents, ConstraintSpace, Fragment};
#[cfg(test)]
use div_dom::Document;
use div_dom::{NodeId, ScrollBarLook};
use div_geometry::{BoxStrut, LayoutUnit, PhysicalRect};
use div_style::{ComputedStyle, Display, Overflow, ScrollbarWidth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementScrollbars {
    pub insets: BoxStrut,
    pub horizontal: bool,
    pub vertical: bool,
    pub thickness: LayoutUnit,
    /// Whether the bars lie over the content and have no insets.
    pub overlay: bool,
}

impl ElementScrollbars {
    pub fn client_rect(self, fragment: &Fragment) -> PhysicalRect {
        crate::scroll_area::client_rect(fragment, self.insets)
    }
}

/// The thickness of a scrollbar under a root zoom: 15 CSS pixels, or 10 when
/// thin, and on a Mac 11 when thin, and 16 and 14 over the content (ledger
/// F0087), in whole device pixels: the nearest, and on a Mac the one below.
pub fn scrollbar_thickness(look: ScrollBarLook, width: ScrollbarWidth, zoom: f64) -> LayoutUnit {
    let css_pixels = match (width, look) {
        (ScrollbarWidth::None, _) => 0.0,
        (ScrollbarWidth::Auto, ScrollBarLook::MacOverlay) => 16.0,
        (ScrollbarWidth::Auto, _) => 15.0,
        (ScrollbarWidth::Thin, ScrollBarLook::Fluent) => 10.0,
        (ScrollbarWidth::Thin, ScrollBarLook::MacClassic) => 11.0,
        (ScrollbarWidth::Thin, ScrollBarLook::MacOverlay) => 14.0,
    };
    let pixels = css_pixels * zoom;
    LayoutUnit::from_i32(match look {
        ScrollBarLook::Fluent => pixels.round(),
        // At 125% Chrome's bars on a Mac are 18 and 13 device pixels wide.
        ScrollBarLook::MacClassic | ScrollBarLook::MacOverlay => pixels.floor(),
    } as i32)
}

fn geometry(
    style: &ComputedStyle,
    source: &div_dom::Document,
    horizontal: bool,
    vertical: bool,
) -> ElementScrollbars {
    let look = source.scroll_bar_look();
    let thickness = scrollbar_thickness(look, style.scrollbar_width, source.zoom());
    if look.is_overlay() {
        return ElementScrollbars {
            insets: BoxStrut::zero(),
            horizontal,
            vertical,
            thickness,
            overlay: true,
        };
    }
    let stable = style.scrollbar_gutter.is_stable();
    let direction = style.direction.writing_direction(style.writing_mode);
    let (overflow_x, overflow_y) = crate::scroll_area::overflow_pair(style);
    let reserves = |overflow| {
        matches!(
            overflow,
            Overflow::Hidden | Overflow::Auto | Overflow::Scroll
        )
    };
    let stable_vertical = stable && direction.is_horizontal() && reserves(overflow_y);
    let stable_horizontal = stable && !direction.is_horizontal() && reserves(overflow_x);
    let mut insets = BoxStrut::zero();
    if vertical || stable_vertical {
        if direction.is_horizontal() && direction.is_rtl() {
            insets.left = thickness;
        } else {
            insets.right = thickness;
        }
        if stable_vertical && style.scrollbar_gutter.both_edges() {
            insets.left = thickness;
            insets.right = thickness;
        }
    }
    if horizontal || stable_horizontal {
        insets.bottom = thickness;
        if stable_horizontal && style.scrollbar_gutter.both_edges() {
            insets.top = thickness;
        }
    }
    ElementScrollbars {
        insets,
        horizontal,
        vertical,
        thickness,
        overlay: false,
    }
}

/// Reserved space belongs to this element, not its descendants. A parent's
/// layout can carry the same constraint space through several algorithms.
pub(crate) fn for_node(space: &ConstraintSpace, node: NodeId) -> Option<ElementScrollbars> {
    space
        .element_scrollbars
        .filter(|(owner, _)| *owner == node)
        .map(|(_, scrollbars)| scrollbars)
}

/// The scrollbar space an element's intrinsic sizes count: its fixed and
/// stable gutters, and its auto vertical scrollbar when its content is taller
/// than its fixed height limit (see [`predicted_axis`]). Other auto
/// scrollbars are discovered by the shared layout loop below.
pub(crate) fn intrinsic_insets(doc: &dyn LayoutDocument, node: NodeId) -> BoxStrut {
    if PREDICTING.with(|nodes| nodes.borrow().contains(&node))
        || predicted_axis(doc, node).is_none()
    {
        return fixed_insets(doc, node);
    }
    let sizes = crate::intrinsic_sizing::compute_intrinsic_block_sizes_with_layout(doc, node);
    with_auto_vertical_scrollbar(doc, node, sizes.max_content_block_size)
}

thread_local! {
    /// Elements whose own intrinsic sizes are being computed. Their
    /// predicted scrollbar is added once, at the end of that computation.
    static PREDICTING: std::cell::RefCell<Vec<NodeId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The fixed/stable contribution available before measuring the contents.
fn fixed_insets(doc: &dyn LayoutDocument, node: NodeId) -> BoxStrut {
    let item = doc.node(node);
    let style = &item.style;
    if crate::scroll_area::is_replaced_layout_box(doc, node)
        || style.display.is_table_wrapper()
        || !crate::scroll_area::is_scroll_container(doc, node)
    {
        return BoxStrut::zero();
    }
    let (overflow_x, overflow_y) = crate::scroll_area::overflow_pair(style);
    let enabled = style.scrollbar_width != ScrollbarWidth::None;
    geometry(
        style,
        doc.source_document(),
        enabled && overflow_x == Overflow::Scroll,
        enabled && overflow_y == Overflow::Scroll,
    )
    .insets
}

/// The fixed border-box limit of an element's height, when an auto vertical
/// scrollbar may appear beside its content: a block or flex container in a
/// horizontal writing mode that scrolls with `overflow-y: auto`, whose
/// `height` or `max-height` is a fixed length. The pinned Chrome then sizes
/// the element with that scrollbar beside its content (record
/// docs/progress/2026-12-26-auto-scrollbar-fit-content.md). Vertical writing
/// modes take their inline size from another path and are a named gap there.
fn predicted_axis(doc: &dyn LayoutDocument, node: NodeId) -> Option<LayoutUnit> {
    let style = &doc.node(node).style;
    if style.scrollbar_width == ScrollbarWidth::None
        || !style.writing_mode.is_horizontal()
        || !matches!(
            style.display,
            Display::Block
                | Display::InlineBlock
                | Display::FlowRoot
                | Display::ListItem
                | Display::Flex
                | Display::InlineFlex
        )
        || crate::scroll_area::is_replaced_layout_box(doc, node)
        || !crate::scroll_area::is_scroll_container(doc, node)
        || crate::scroll_area::overflow_pair(style).1 != Overflow::Auto
    {
        return None;
    }
    let fixed = |length: &div_style::Length| {
        length
            .is_fixed()
            .then(|| LayoutUnit::from_f32(length.value()))
    };
    let limit = match (fixed(&style.height), fixed(&style.max_height)) {
        (Some(a), Some(b)) => a.min_of(b),
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => return None,
    };
    if style.box_sizing == div_style::BoxSizing::BorderBox {
        return Some(limit);
    }
    let border = crate::block::resolve_border(style);
    let padding = crate::block::resolve_padding(style, LayoutUnit::zero());
    Some(limit + border.top + border.bottom + padding.top + padding.bottom)
}

/// [`fixed_insets`] plus the auto vertical scrollbar when the content's
/// max-content height (border box, fixed gutters included) exceeds the
/// element's height limit.
fn with_auto_vertical_scrollbar(
    doc: &dyn LayoutDocument,
    node: NodeId,
    max_content_height: LayoutUnit,
) -> BoxStrut {
    let fixed = fixed_insets(doc, node);
    let Some(limit) = predicted_axis(doc, node) else {
        return fixed;
    };
    if max_content_height <= limit {
        return fixed;
    }
    let style = &doc.node(node).style;
    let overflow_x = crate::scroll_area::overflow_pair(style).0;
    geometry(
        style,
        doc.source_document(),
        overflow_x == Overflow::Scroll,
        true,
    )
    .insets
}

/// Run an element's own intrinsic-size computation, which counts only its
/// fixed gutters, then add its predicted auto vertical scrollbar.
pub(crate) fn with_predicted_vertical_scrollbar(
    doc: &dyn LayoutDocument,
    node: NodeId,
    compute: impl FnOnce() -> crate::intrinsic_sizing::IntrinsicSizes,
) -> crate::intrinsic_sizing::IntrinsicSizes {
    if predicted_axis(doc, node).is_none() {
        return compute();
    }
    PREDICTING.with(|nodes| nodes.borrow_mut().push(node));
    let mut sizes = compute();
    PREDICTING.with(|nodes| nodes.borrow_mut().pop());
    let fixed = fixed_insets(doc, node);
    let with_bar = with_auto_vertical_scrollbar(doc, node, sizes.max_content_block_size);
    let width = (with_bar.left + with_bar.right) - (fixed.left + fixed.right);
    let height = (with_bar.top + with_bar.bottom) - (fixed.top + fixed.bottom);
    sizes.min_content_inline_size = sizes.min_content_inline_size + width;
    sizes.max_content_inline_size = sizes.max_content_inline_size + width;
    sizes.min_content_block_size = sizes.min_content_block_size + height;
    sizes.max_content_block_size = sizes.max_content_block_size + height;
    sizes
}

/// Intrinsic sizing includes fixed/stable gutters. A later auto-scrollbar
/// pass replaces that contribution with its actual reserved space.
pub(crate) fn intrinsic_sizes_for_layout(
    doc: &dyn LayoutDocument,
    node: NodeId,
    space: &ConstraintSpace,
    mut sizes: crate::intrinsic_sizing::IntrinsicSizes,
) -> crate::intrinsic_sizing::IntrinsicSizes {
    let Some(scrollbars) = for_node(space, node) else {
        return sizes;
    };
    let direction = doc
        .node(node)
        .style
        .direction
        .writing_direction(doc.node(node).style.writing_mode);
    let initial = intrinsic_insets(doc, node).to_logical(direction);
    let actual = scrollbars.insets.to_logical(direction);
    let inline_delta = actual.inline_sum() - initial.inline_sum();
    let block_delta = actual.block_sum() - initial.block_sum();
    sizes.min_content_inline_size = sizes.min_content_inline_size + inline_delta;
    sizes.max_content_inline_size = sizes.max_content_inline_size + inline_delta;
    sizes.min_content_block_size = sizes.min_content_block_size + block_delta;
    sizes.max_content_block_size = sizes.max_content_block_size + block_delta;
    sizes
}

pub(crate) fn layout(doc: &dyn LayoutDocument, node: NodeId, space: &ConstraintSpace) -> Fragment {
    let item = doc.node(node);
    let style = &item.style;
    let viewport_source = crate::scroll_area::viewport_defining_element(doc);
    let replaced = crate::scroll_area::is_replaced_layout_box(doc, node)
        && !crate::scroll_area::scrolls_own_text(doc, node);
    // Stable gutters are available on replaced boxes too, although those
    // boxes never own actual scrollbars. Table boxes use adjusted overflow;
    // their track sizing and fragment placement consume different edge struts.
    if !matches!(
        style.display,
        Display::Block
            | Display::InlineBlock
            | Display::FlowRoot
            | Display::ListItem
            | Display::Flex
            | Display::InlineFlex
            | Display::Grid
            | Display::InlineGrid
            | Display::Table
            | Display::InlineTable
            | Display::TableCell
            | Display::TableCaption
    ) && !replaced
        || Some(node) == viewport_source
        || (!crate::scroll_area::is_scroll_container(doc, node) && !replaced)
    {
        let mut fragment = block_layout_contents(doc, node, space);
        crate::opacity_groups::regroup(doc, &mut fragment);
        crate::layout_context::retain_layout_box(doc, node, &mut fragment);
        return fragment;
    }
    let (overflow_x, overflow_y) = crate::scroll_area::overflow_pair(style);
    let enabled = style.scrollbar_width != ScrollbarWidth::None && !replaced;
    let mut horizontal = enabled && overflow_x == Overflow::Scroll;
    let mut vertical = enabled && overflow_y == Overflow::Scroll;
    let source = doc.source_document();
    let mut scrollbars = geometry(style, source, horizontal, vertical);
    loop {
        let mut current = space.clone();
        current.element_scrollbars = Some((node, scrollbars));
        let mut fragment = block_layout_contents(doc, node, &current);
        crate::opacity_groups::regroup(doc, &mut fragment);
        crate::layout_context::retain_layout_box(doc, node, &mut fragment);
        fragment.element_scrollbars = Some(scrollbars);
        // LayoutBox clamps a left gutter to the physical content width. The
        // right gutter remains its theme thickness, even in a narrow box.
        let left = scrollbars.insets.left.min_of(
            (crate::scroll_area::client_rect(&fragment, BoxStrut::zero()).width()
                - crate::ScrollArea::used_padding(&fragment).inline_sum())
            .clamp_negative_to_zero(),
        );
        if left != scrollbars.insets.left {
            scrollbars.insets.left = left;
            continue;
        }
        crate::scroll_area::populate(doc, &mut fragment);
        let area = fragment.scroll_area.expect("element scroll geometry");
        let (x, y) = area.limits();
        let next_horizontal = horizontal || enabled && overflow_x == Overflow::Auto && x.0 != x.1;
        let next_vertical = vertical || enabled && overflow_y == Overflow::Auto && y.0 != y.1;
        if (horizontal, vertical) == (next_horizontal, next_vertical) {
            return fragment;
        }
        horizontal = next_horizontal;
        vertical = next_vertical;
        scrollbars = geometry(style, source, horizontal, vertical);
    }
}

/// The same actual existence policy used after layout, now evaluated against
/// refreshed transform overflow. A changed gutter needs real child sizing.
pub(crate) fn retained_requires_layout(doc: &dyn LayoutDocument, fragment: &Fragment) -> bool {
    let Some(current) = fragment.element_scrollbars else {
        return false;
    };
    let Some(area) = fragment.scroll_area else {
        return false;
    };
    let style = fragment.layout_style(&doc.node(fragment.node_id).style);
    let enabled = style.scrollbar_width != ScrollbarWidth::None
        && (!crate::scroll_area::is_replaced_layout_box(doc, fragment.node_id)
            || crate::scroll_area::scrolls_own_text(doc, fragment.node_id));
    let (x, y) = area.limits();
    let horizontal = enabled
        && (area.overflow_x == Overflow::Scroll || area.overflow_x == Overflow::Auto && x.0 != x.1);
    let vertical = enabled
        && (area.overflow_y == Overflow::Scroll || area.overflow_y == Overflow::Auto && y.0 != y.1);
    let mut next = geometry(style, doc.source_document(), horizontal, vertical);
    next.insets.left = next.insets.left.min_of(
        (crate::scroll_area::client_rect(fragment, BoxStrut::zero()).width()
            - crate::ScrollArea::used_padding(fragment).inline_sum())
        .clamp_negative_to_zero(),
    );
    next != current
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::{Length, PhysicalSize};
    use div_style::{
        FlexDirection, GridTrackBreadth, GridTrackComponent, GridTrackList, GridTrackSize,
    };

    // Public algorithm consumers must get the same actual percentage basis as
    // the retained-document entry point, rather than bypassing gutter layout.
    #[test]
    fn public_flex_and_grid_entries_reserve_classic_gutters_once() {
        for display in [Display::Flex, Display::Grid] {
            let mut doc = Document::new();
            let container = doc.create_node(ElementTag::Div);
            let child = doc.create_node(ElementTag::Div);
            let track = GridTrackList::Tracks(vec![GridTrackComponent::Track(
                GridTrackSize::Breadth(GridTrackBreadth::Length(Length::percent(100.0))),
            )]);
            doc.node_mut(container).style.update_derived(|style| {
                style.display = display;
                style.width = Length::px(100.0);
                style.height = Length::px(80.0);
                style.overflow_x = Overflow::Scroll;
                style.overflow_y = Overflow::Scroll;
                style.flex_direction = FlexDirection::Column;
                style.grid_template_columns = track.clone();
                style.grid_template_rows = track.clone();
            });
            doc.node_mut(child).style.update_derived(|style| {
                style.display = Display::Block;
                style.width = Length::percent(100.0);
                style.height = Length::percent(100.0);
                style.min_width = Length::px(0.0);
                style.min_height = Length::px(0.0);
                style.flex_shrink = 0.0;
            });
            doc.append_child(container, child);
            let space =
                ConstraintSpace::for_root(LayoutUnit::from_i32(320), LayoutUnit::from_i32(240));
            let direct = if display == Display::Flex {
                crate::flex::flex_layout(&doc, container, &space)
            } else {
                crate::grid::grid_layout_with_layout(&doc, container, &space)
            };
            let retained = crate::block::block_layout_with_layout(&doc, container, &space);
            for fragment in [&direct, &retained] {
                assert_eq!(
                    fragment.size,
                    PhysicalSize::new(LayoutUnit::from_i32(100), LayoutUnit::from_i32(80))
                );
                assert_eq!(
                    fragment.content_size(),
                    PhysicalSize::new(LayoutUnit::from_i32(85), LayoutUnit::from_i32(65))
                );
                let actual = fragment
                    .children
                    .iter()
                    .find(|fragment| fragment.node_id == child)
                    .unwrap();
                assert_eq!(actual.size, fragment.content_size());
                assert_eq!(fragment.padding, BoxStrut::zero());
            }
        }
    }
}
