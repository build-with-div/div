//! Leaves the parts of a fragment tree out that a frame cannot show.
//!
//! A scroller of 5,000 rows shows thirty. The painter goes over a tree
//! several times, so before it starts, the children of a block, flex or grid
//! box that lie outside of the clip around them are taken out of a copy of
//! the tree. Only the lists on the way to what is left out are copied.
//!
//! A child goes only if everything that paints for it is known to be outside:
//! boxes with their outlines and shadows, and text with the largest glyph of
//! its fonts. Where an effect can move or spread ink, the child stays.

use std::collections::HashMap;
use std::sync::Arc;

use div_dom::Document;
use div_geometry::{LayoutUnit, PhysicalOffset};
use div_layout::{Fragment, FragmentKind};
use div_style::{BorderStyle, ComputedStyle, Display, Overflow, Position, TextDecorationThickness};
use div_text::FontPlatformData;

mod memory;
pub(crate) use memory::InkMemory;

/// Lists shorter than this are left as they are.
const SHORT: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Area {
    const ALL: Self = Self {
        left: f32::NEG_INFINITY,
        top: f32::NEG_INFINITY,
        right: f32::INFINITY,
        bottom: f32::INFINITY,
    };

    fn and(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// Both, and what is between them.
    fn with(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn moved(self, by: PhysicalOffset) -> Self {
        let (x, y) = (by.left.to_f32(), by.top.to_f32());
        Self {
            left: self.left + x,
            top: self.top + y,
            right: self.right + x,
            bottom: self.bottom + y,
        }
    }

    fn grown(self, by: f32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }

    fn touches(self, other: Self) -> bool {
        self.left <= other.right
            && other.left <= self.right
            && self.top <= other.bottom
            && other.top <= self.bottom
    }
}

/// The tree without what the viewport and its scrollers cut off, or `None`
/// if nothing can go.
pub(crate) fn without_offscreen(
    doc: &Document,
    fragment: &Fragment,
    width: f32,
    height: f32,
    memory: &mut InkMemory,
) -> Option<Fragment> {
    let mut walk = Walk {
        doc,
        glyphs: HashMap::new(),
        memory,
    };
    let viewport = Area {
        left: 0.0,
        top: 0.0,
        right: width,
        bottom: height,
    };
    // A pixel at each edge for rounding and smoothing.
    walk.left_over(fragment, fragment.offset, viewport.grown(2.0))
}

struct Walk<'a> {
    doc: &'a Document,
    /// How far a glyph of a font can reach from its origin.
    glyphs: HashMap<*const FontPlatformData, Option<f32>>,
    memory: &'a mut InkMemory,
}

fn plus(offset: PhysicalOffset, by: PhysicalOffset) -> PhysicalOffset {
    PhysicalOffset::new(offset.left + by.left, offset.top + by.top)
}

fn box_area(fragment: &Fragment, at: PhysicalOffset) -> Area {
    let own = fragment.border_box_rect();
    let (width, height) = (fragment.size.width, fragment.size.height);
    Area {
        left: (at.left + own.x()).to_f32().min(at.left.to_f32()),
        top: (at.top + own.y()).to_f32().min(at.top.to_f32()),
        right: (at.left + own.right())
            .to_f32()
            .max((at.left + width).to_f32()),
        bottom: (at.top + own.bottom())
            .to_f32()
            .max((at.top + height).to_f32()),
    }
}

/// Whether the box moves or spreads what is painted in it.
fn moves_ink(style: &ComputedStyle) -> bool {
    style.has_transform() || spreads_ink(style)
}

fn spreads_ink(style: &ComputedStyle) -> bool {
    style.will_change_transform
        || style.filter_blur > 0.0
        || style.has_compositing_effect()
        || style.preserves_3d()
}

/// Whether the fragment is an ordinary box, whole and in one piece.
fn is_whole(fragment: &Fragment) -> bool {
    fragment.promoted_transform_ancestors.is_empty()
        && fragment.authored_projection.is_none()
        && fragment.multicol_fragmentation.is_none()
        && fragment.positioned_fragmentation.is_none()
        && fragment.decoration_slice.is_none()
        && fragment.break_token.is_none()
        && fragment.is_first_for_node
        && fragment.is_last_for_node
}

impl<'a> Walk<'a> {
    fn style(&self, fragment: &Fragment) -> Option<&'a ComputedStyle> {
        let doc = self.doc;
        (!fragment.node_id.is_none()).then(|| &doc.node(fragment.node_id).style)
    }

    /// `fragment` without the children that `clip` cuts off, if there are any.
    fn left_over(
        &mut self,
        fragment: &Fragment,
        at: PhysicalOffset,
        clip: Area,
    ) -> Option<Fragment> {
        if fragment.children.is_empty()
            || !matches!(fragment.kind, FragmentKind::Box | FragmentKind::Viewport)
            || fragment.table_part.is_some()
            || !is_whole(fragment)
        {
            return None;
        }
        let doc = self.doc;
        let node = if fragment.node_id.is_none() {
            doc.root()
        } else {
            fragment.node_id
        };
        let style = &doc.node(node).style;
        let owns = !fragment.node_id.is_none() && fragment.owns_element_box();
        let mut clip = clip;
        let mut scrolled = PhysicalOffset::zero();
        if owns {
            if moves_ink(style) {
                clip = Area::ALL;
            }
            if fragment.owns_scroll_box() {
                let node = doc.node(fragment.node_id);
                scrolled = PhysicalOffset::new(
                    div_geometry::LayoutUnit::from_f32(-node.scroll_left),
                    div_geometry::LayoutUnit::from_f32(-node.scroll_top),
                );
                let clips = |overflow| !matches!(overflow, Overflow::Visible | Overflow::Clip);
                if fragment.kind == FragmentKind::Box
                    && fragment
                        .scroll_area
                        .is_some_and(|area| clips(area.overflow_x) && clips(area.overflow_y))
                {
                    let (x, y, width, height) = crate::painter::compute_clip_rect(fragment, at);
                    let inner = Area {
                        left: x,
                        top: y,
                        right: x + width,
                        bottom: y + height,
                    };
                    clip = clip.and(inner.grown(2.0));
                }
            }
        }
        let children = fragment.children.len();
        let droppable = owns
            && children >= SHORT
            && matches!(
                style.display,
                Display::Block
                    | Display::FlowRoot
                    | Display::ListItem
                    | Display::Flex
                    | Display::InlineFlex
                    | Display::Grid
                    | Display::InlineGrid
                    | Display::InlineBlock
            );
        let mut kept: Option<Vec<Fragment>> = None;
        let mut outline_bottom: Option<LayoutUnit> = None;
        for (index, child) in fragment.children.iter().enumerate() {
            let fixed = child.ignores_root_scroll(doc);
            let place = plus(at, child.offset);
            let place = if fixed { place } else { plus(place, scrolled) };
            let outside = droppable
                && !fixed
                && child.kind == FragmentKind::Box
                && child.owns_element_box()
                && !box_area(child, place).touches(clip)
                && self
                    .ink_of_row(child, place)
                    .is_some_and(|ink| !ink.touches(clip));
            // In paint_children_with_stacking_order a solid outline can
            // move to the end of the in-flow phase when a later sibling
            // touches it. Preserve that sibling even if its own ink is off
            // screen. The painter compares layout positions, before any
            // transforms, including with negative margins and overlaps.
            let gone = outside && outline_bottom.is_none_or(|edge| child.offset.top > edge);
            if droppable && !outside && child.kind == FragmentKind::Box {
                if let Some(style) = self.style(child) {
                    if style.outline_style == BorderStyle::Solid && style.has_outline() {
                        let outset = LayoutUnit::from_i32(
                            (style.effective_outline_width() + style.outline_offset).max(0),
                        );
                        let bottom = child.offset.top + child.size.height + outset;
                        outline_bottom = Some(outline_bottom.map_or(bottom, |old| old.max(bottom)));
                    }
                }
            }
            let changed = if gone {
                None
            } else {
                self.left_over(child, place, clip)
            };
            if kept.is_none() && (gone || changed.is_some()) {
                let mut list = Vec::with_capacity(children.min(index + 64));
                list.extend(fragment.children[..index].iter().cloned());
                kept = Some(list);
            }
            if let Some(kept) = kept.as_mut().filter(|_| !gone) {
                kept.push(changed.unwrap_or_else(|| child.clone()));
            }
        }
        kept.map(|kept| {
            let mut copy = fragment.clone();
            copy.children = kept.into();
            copy
        })
    }

    /// An area that holds everything `fragment` paints, if that is known.
    fn ink(&mut self, fragment: &Fragment, at: PhysicalOffset) -> Option<Area> {
        let (own, clips) = self.own_ink(fragment, at)?;
        if clips {
            return Some(own);
        }
        let mut ink = own;
        for child in &fragment.children {
            ink = ink.with(self.ink(child, plus(at, child.offset))?);
        }
        Some(ink)
    }

    /// The same for the box of a node that has no other one. What is in it
    /// is looked up. That is moved as `f32`, which the pixels around each
    /// area and around the clip allow for.
    fn ink_of_row(&mut self, fragment: &Fragment, at: PhysicalOffset) -> Option<Area> {
        let (own, clips) = self.own_ink(fragment, at)?;
        if clips || fragment.children.is_empty() {
            return Some(own);
        }
        let mut memory = std::mem::take(self.memory);
        let inside = memory.children(fragment, || {
            let mut children = fragment.children.iter();
            let first = children.next()?;
            children.try_fold(self.ink(first, first.offset)?, |ink, child| {
                Some(ink.with(self.ink(child, child.offset)?))
            })
        });
        *self.memory = memory;
        Some(own.with(inside?.moved(at)))
    }

    /// What `fragment` itself paints, without its children, and whether it
    /// clips them to that.
    fn own_ink(&mut self, fragment: &Fragment, at: PhysicalOffset) -> Option<(Area, bool)> {
        if !is_whole(fragment) || !fragment.decoration_clip_rects.is_empty() {
            return None;
        }
        let mut spread = 1.0_f32;
        let mut clips = false;
        match fragment.kind {
            FragmentKind::Text => spread += self.text_reach(fragment)?,
            FragmentKind::Box => {
                if let Some(style) = self.style(fragment) {
                    if spreads_ink(style)
                        || style.has_mask()
                        || style.border_image.is_some()
                        || matches!(style.position, Position::Fixed | Position::Sticky)
                        || div_layout::multicol::ColumnLayoutAlgorithm::from_style(style).is_some()
                        || fragment.table_part.is_some()
                        || fragment.collapsed_table_border_data.is_some()
                        || !fragment.collapsed_border_segments.is_empty()
                    {
                        return None;
                    }
                    for shadow in &style.box_shadow {
                        spread = spread.max(
                            shadow.offset_x.abs().max(shadow.offset_y.abs())
                                + shadow.spread_radius.max(0.0)
                                + 2.0 * shadow.blur_radius,
                        );
                    }
                    let outline = style.outline_width.max(0) + style.outline_offset.max(0);
                    spread = spread.max(outline as f32 + 4.0);
                    let node = self.doc.node(fragment.node_id);
                    if node.browser_control.is_some() || style.native_control_text {
                        // Rings and arrows that a system look draws around
                        // and over the edge.
                        spread += 16.0;
                    }
                    if node.replaced.is_some() {
                        // An object can be larger than its box, and each axis
                        // cuts it off on its own.
                        if [style.overflow_x, style.overflow_y].contains(&Overflow::Visible) {
                            return None;
                        }
                        let (_, margin) = crate::replaced_clip::used_clip_margin(node.tag, style);
                        spread = spread.max(margin + 1.0);
                    }
                    clips = fragment.owns_scroll_box()
                        && fragment.scroll_area.is_some_and(|area| {
                            let clips = |way| !matches!(way, Overflow::Visible | Overflow::Clip);
                            clips(area.overflow_x) && clips(area.overflow_y)
                        });
                    if style.has_transform() {
                        // A translated clip contains everything the row paints
                        // inside it. Include both the old and the moved box
                        // with the same allowance for shadows and outlines.
                        // With visible overflow we'd have to move every
                        // descendant's ink too, so keep the whole row.
                        if !clips || !fragment.owns_element_box() {
                            return None;
                        }
                        let used = fragment.resolved_transform.as_deref()?;
                        let axis = used.local_applied.axis_2d?;
                        let [dx, dy] = axis.translation;
                        if used.projection.is_some()
                            || axis.scale != [1.0, 1.0]
                            || !dx.is_finite()
                            || !dy.is_finite()
                        {
                            return None;
                        }
                        spread += dx.abs().max(dy.abs());
                    }
                }
            }
            _ => return None,
        }
        Some((box_area(fragment, at).grown(spread), clips))
    }

    /// How far the ink of a text reaches from its box: its glyphs, lines,
    /// marks and shadows.
    fn text_reach(&mut self, fragment: &Fragment) -> Option<f32> {
        let kept = fragment.inherited_style.as_deref();
        let style = if fragment.text_style_source.is_none() {
            kept
        } else {
            let doc = self.doc;
            Some(&doc.node(fragment.text_style_source).style)
        }
        .or_else(|| self.style(fragment))?;
        let offset = style.text_underline_offset;
        let mut glyphs = 0.0_f32;
        for run in &fragment.shape_result.as_ref()?.runs {
            let glyph = *self
                .glyphs
                .entry(Arc::as_ptr(&run.font_data))
                .or_insert_with(|| glyph_reach(&run.font_data));
            let mut moved = 0.0_f32;
            for (x, y) in &run.offsets {
                moved = moved.max(x.abs()).max(y.abs());
            }
            glyphs = glyphs.max(glyph? + moved);
        }
        // Two sizes hold emphasis marks, slanted letters and lines.
        let mut reach = 2.0 * style.font_size + glyphs;
        if let TextDecorationThickness::Length(thickness) = style.text_decoration_thickness {
            reach += thickness.abs();
        }
        for length in [offset, style.text_stroke_width] {
            if length.is_fixed() {
                reach += length.value().abs();
            } else if !length.is_auto() {
                return None;
            }
        }
        for shadow in &style.text_shadow {
            reach += shadow.offset_x.abs().max(shadow.offset_y.abs()) + 2.0 * shadow.blur_radius;
        }
        Some(reach)
    }
}

/// The farthest any glyph of the font reaches from its origin.
fn glyph_reach(font: &FontPlatformData) -> Option<f32> {
    let (_, metrics) = font.sk_font().metrics();
    let ends = [metrics.top, metrics.bottom, metrics.x_min, metrics.x_max];
    let reach = ends.iter().fold(0.0_f32, |reach, end| reach.max(end.abs()));
    (reach > 0.0 && reach.is_finite()).then_some(reach)
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::{Length, ViewportMetrics};
    use div_style::{LengthValue, TransformList, TransformOperation};

    #[test]
    fn clipped_translations_outside_the_viewport_can_be_left_out() {
        let mut doc = Document::new();
        let list = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(list, |style| style.display = Display::Block);
        doc.append_child(doc.root(), list);
        let mut rows = Vec::new();
        for i in 0..40 {
            let row = doc.create_node(ElementTag::Div);
            doc.append_child(list, row);
            doc.update_resolved_style(row, |style| {
                style.display = Display::Block;
                style.height = Length::px(32.);
                style.outline_width = 3;
                if i != 17 {
                    style.overflow_x = Overflow::Hidden;
                    style.overflow_y = Overflow::Hidden;
                }
                let transform = match i {
                    20 => {
                        TransformOperation::Translate(LengthValue::px(0.), LengthValue::px(-640.))
                    }
                    25 => TransformOperation::Scale(2., 1.),
                    _ => TransformOperation::Translate(LengthValue::px(1.), LengthValue::px(0.)),
                };
                style.native_transform = Some(TransformList(vec![transform]));
            });
            rows.push(row);
        }
        let viewport = ViewportMetrics::from_logical_size(320., 120., 1.).unwrap();
        let (tree, _) = crate::render::record_document(&doc, viewport).unwrap();
        let shown = without_offscreen(&doc, &tree, 320., 120., &mut InkMemory::default()).unwrap();
        let included: Vec<_> = shown.children[0]
            .children
            .iter()
            .map(|f| f.node_id)
            .collect();
        // The fifth row starts at 128. Its allowance for an outline,
        // translation and rounding still reaches the edge at 120.
        assert_eq!(
            included,
            [rows[0], rows[1], rows[2], rows[3], rows[4], rows[17], rows[20], rows[25]]
        );
        assert_eq!(tree.children[0].children.len(), 40);
    }
}
