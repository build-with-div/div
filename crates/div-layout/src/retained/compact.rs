//! Repeated boxes can have the same geometry under several constraints.
//! Keep each node and its own child list apart from that geometry.

use crate::{pass_cache::SpaceKey, ConstraintSpace};
use std::sync::Arc;

use div_dom::NodeId;
use div_geometry::{BoxStrut, LayoutUnit, MarginStrut, PhysicalOffset, PhysicalSize};

use crate::fragment::{FragmentBoxOwnership, FragmentKind, TextRunOrientation};
use crate::{Fragment, FragmentChildren, ScrollArea};

pub(super) enum Saved {
    Ordinary {
        node: NodeId,
        children: FragmentChildren,
        geometry: Arc<Geometry>,
    },
    Full(Box<Fragment>),
}

impl Saved {
    pub(super) fn restore(&self) -> Fragment {
        match self {
            Self::Full(fragment) => (**fragment).clone(),
            Self::Ordinary {
                node,
                children,
                geometry: g,
            } => Fragment {
                children: children.clone(),
                offset: g.offset,
                padding: g.padding,
                border: g.border,
                margin: g.margin,
                scroll_area: g.scroll_area,
                has_overflow_clip: g.has_overflow_clip,
                block_axis_clip_only: g.block_axis_clip_only,
                inline_axis_clip_only: g.inline_axis_clip_only,
                end_margin_strut: g.end_margin_strut,
                start_margin_strut: g.start_margin_strut,
                first_baseline: g.first_baseline,
                last_baseline: g.last_baseline,
                ..Fragment::new_box(*node, g.size)
            },
        }
    }
}

/// Only exact values fit here. No element handles, heap references or
/// floating point comparisons are needed for an ordinary box.
#[derive(PartialEq, Eq)]
pub(super) struct Geometry {
    offset: PhysicalOffset,
    size: PhysicalSize,
    padding: BoxStrut,
    border: BoxStrut,
    margin: BoxStrut,
    scroll_area: Option<ScrollArea>,
    has_overflow_clip: bool,
    block_axis_clip_only: bool,
    inline_axis_clip_only: bool,
    end_margin_strut: MarginStrut,
    start_margin_strut: MarginStrut,
    first_baseline: Option<LayoutUnit>,
    last_baseline: Option<LayoutUnit>,
}

enum Content<'a> {
    Box,
    Text {
        text: &'a str,
        start: usize,
        source: NodeId,
        style: &'a div_style::ComputedStyle,
        shape: &'a div_text::ShapeResult,
    },
}

impl Geometry {
    fn of(fragment: &Fragment) -> Option<Self> {
        let (geometry, Content::Box, 0) = Self::parts(fragment)? else {
            return None;
        };
        Some(geometry)
    }

    fn parts(fragment: &Fragment) -> Option<(Self, Content<'_>, u32)> {
        // Match every field. A new one needs a decision here. Fall
        // back to the complete fragment for anything not reconstructed
        // by new_box or supplied explicitly when the result is read.
        let Fragment {
            node_id: _,
            children: _,
            kind,
            box_ownership: FragmentBoxOwnership::AuthoredElement,
            details: None,
            offset,
            size,
            padding,
            border,
            margin,
            resolved_transform: None,
            shape_result,
            text_content,
            text_start,
            text_run_orientation: TextRunOrientation::Horizontal,
            inherited_style,
            text_style_source,
            is_line_clamp_marker: false,
            baseline_offset,
            element_scrollbars: None,
            scroll_area,
            has_overflow_clip,
            block_axis_clip_only,
            inline_axis_clip_only,
            column_block_start_ink_overflow,
            column_block_end_ink_overflow,
            promoted_transform_uses_fragment_decoration: false,
            decoration_limit_preserves_inline_coverage: false,
            skip_box_decoration: false,
            ignore_border_radius: false,
            paint_border_after_children: false,
            collapsed_table_border_participant: false,
            is_hidden_for_paint: false,
            table_row_span: 1,
            paint_zero_block_outline: false,
            is_block_end_decoration_marker: false,
            fills_fragmentainer_block_end_decoration: false,
            oof_candidates,
            end_margin_strut,
            start_margin_strut,
            first_baseline,
            last_baseline,
            is_first_for_node: true,
            is_last_for_node: true,
            is_inline_box_fragment: false,
            float_resolved_bfc: false,
        } = fragment
        else {
            return None;
        };
        if *column_block_start_ink_overflow != LayoutUnit::zero()
            || *column_block_end_ink_overflow != LayoutUnit::zero()
            || !oof_candidates.is_empty()
        {
            return None;
        }
        let content = match (kind, shape_result, text_content, inherited_style) {
            (FragmentKind::Box, None, None, None)
                if *text_start == 0 && text_style_source.is_none() =>
            {
                Content::Box
            }
            (FragmentKind::Text, Some(shape), Some(text), Some(style)) => Content::Text {
                text,
                start: *text_start,
                source: *text_style_source,
                style,
                shape,
            },
            _ => return None,
        };
        Some((
            Self {
                offset: *offset,
                size: *size,
                padding: *padding,
                border: *border,
                margin: *margin,
                scroll_area: *scroll_area,
                has_overflow_clip: *has_overflow_clip,
                block_axis_clip_only: *block_axis_clip_only,
                inline_axis_clip_only: *inline_axis_clip_only,
                end_margin_strut: *end_margin_strut,
                start_margin_strut: *start_margin_strut,
                first_baseline: *first_baseline,
                last_baseline: *last_baseline,
            },
            content,
            baseline_offset.to_bits(),
        ))
    }
}

// A flex item can be measured in several widths. A single run often
// fits all of them, even when the width of the line box changes. Look
// only in the last two results for this node. Both the old and new
// lines have already had their scroll areas and transforms resolved.
pub(super) fn share_line(fragment: &mut Fragment, layouts: &[super::KeptLayout]) {
    if layouts.is_empty() || fragment.children.len() != 1 {
        return;
    }
    let line = &fragment.children[0];
    let [run] = line.children.as_slice() else {
        return;
    };
    if !line.node_id.is_none() || !run.children.is_empty() {
        return;
    }
    let Some((
        a,
        Content::Text {
            text,
            start,
            source,
            style,
            shape,
        },
        baseline,
    )) = Geometry::parts(run)
    else {
        return;
    };
    if text.len() > 1024 {
        return;
    }
    for kept in layouts.iter().rev().take(2) {
        let Saved::Ordinary { children, .. } = &kept.fragment else {
            continue;
        };
        let [old] = children.as_slice() else { continue };
        if !old.node_id.is_none() {
            continue;
        }
        let [other] = old.children.as_slice() else {
            continue;
        };
        if !other.children.is_empty() || run.node_id != other.node_id {
            continue;
        }
        let Some((
            b,
            Content::Text {
                text: t,
                start: i,
                source: s,
                style: st,
                shape: sh,
            },
            base,
        )) = Geometry::parts(other)
        else {
            continue;
        };
        // Shared immutable inputs prove exact identity, including the
        // floating point data inside shaping and computed style.
        if a != b
            || baseline != base
            || start != i
            || source != s
            || text != t
            || !std::ptr::eq(shape, sh)
            || !std::ptr::eq(&**style, &**st)
        {
            continue;
        }
        if matches!((Geometry::parts(line),Geometry::parts(old)),
            (Some((x,Content::Box,p)),Some((y,Content::Box,q))) if x==y && p==q)
        {
            fragment.children = children.clone();
        } else if !line.children.shares_with(&old.children) {
            fragment.children[0].children = old.children.clone();
        }
        return;
    }
}

/// One candidate per size bucket, and only while laying out this pass.
/// A collision can lose a sharing opportunity, never change a result.
#[derive(Default)]
pub(super) struct Boxes {
    shapes: Vec<Option<Arc<Geometry>>>,
    spaces: Vec<Option<Arc<SpaceKey>>>,
}

impl Boxes {
    pub(super) fn save(&mut self, fragment: &Fragment) -> Saved {
        let Some(box_geometry) = Geometry::of(fragment) else {
            return Saved::Full(Box::new(fragment.clone()));
        };
        const SLOTS: usize = 128;
        if self.shapes.is_empty() {
            self.shapes.resize_with(SLOTS, || None);
        }
        let size = box_geometry.size;
        let index = (size.width.raw() as u32)
            .wrapping_mul(0x9e37_79b1)
            .wrapping_add(
                (size.height.raw() as u32)
                    .rotate_left(13)
                    .wrapping_mul(0x85eb_ca77),
            );
        let bucket = &mut self.shapes[(index >> 25) as usize];
        let geometry = match bucket {
            Some(recent) if **recent == box_geometry => Arc::clone(recent),
            entry => {
                let new = Arc::new(box_geometry);
                *entry = Some(Arc::clone(&new));
                new
            }
        };
        Saved::Ordinary {
            node: fragment.node_id,
            children: fragment.children.clone(),
            geometry,
        }
    }

    pub(super) fn clear(&mut self) {
        self.shapes.clear();
        self.spaces.clear();
    }

    // Repeated siblings usually receive the same constraints. The
    // dimensions pick a candidate. Always check the complete key.
    pub(super) fn space(&mut self, key: SpaceKey, space: &ConstraintSpace) -> Arc<SpaceKey> {
        if space.exclusion_space.is_some()
            || space.element_scrollbars.is_some()
            || space.element_used_border.is_some()
            || space.table_cell.is_some()
            || key.is_fragmented()
        {
            return Arc::new(key);
        }
        if self.spaces.is_empty() {
            self.spaces.resize_with(128, || None)
        }
        let w = space.available_inline_size.raw() as u32;
        let h = space.available_block_size.raw() as u32;
        let flags = u32::from(space.is_fixed_inline_size)
            | u32::from(space.is_fixed_block_size) << 1
            | u32::from(space.stretch_inline_size) << 2
            | u32::from(space.stretch_block_size) << 3;
        let candidate = w.wrapping_mul(0x9e37_79b1)
            ^ h.wrapping_mul(0x85eb_ca77)
            ^ flags.wrapping_mul(0x27d4_eb2d);
        match &mut self.spaces[(candidate >> 25) as usize] {
            Some(previous) if **previous == key => Arc::clone(previous),
            bucket => {
                let next = Arc::new(key);
                *bucket = Some(Arc::clone(&next));
                next
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};

    fn same(a: &Saved, b: &Saved) -> bool {
        matches!((a,b),(Saved::Ordinary{geometry:a,..},Saved::Ordinary{geometry:b,..})if Arc::ptr_eq(a,b))
    }

    #[test]
    fn equal_spaces_share_but_other_constraints_still_matter() {
        let mut boxes = Boxes::default();
        let mut space =
            ConstraintSpace::for_root(LayoutUnit::from_i32(320), LayoutUnit::from_i32(200));
        let key = |space: &ConstraintSpace| SpaceKey::with_fragmentation(space).unwrap();
        let first = boxes.space(key(&space), &space);
        let reused = boxes.space(key(&space), &space);
        assert!(Arc::ptr_eq(&first, &reused));
        space.needs_first_baseline = !space.needs_first_baseline;
        let next = boxes.space(key(&space), &space);
        assert!(!Arc::ptr_eq(&first, &next));
        assert!(*next == key(&space));
        boxes.clear();
        assert!(!Arc::ptr_eq(&next, &boxes.space(key(&space), &space)));
    }

    #[test]
    fn saved_boxes_share_only_equal_geometry() {
        let mut document = Document::new();
        let mut cache = Boxes::default();
        let mut make =
            || Fragment::new_box(document.create_node(ElementTag::Div), PhysicalSize::zero());
        let mut a = make();
        a.children.push(make());
        let mut b = make();
        b.children.push(make());
        let first = cache.save(&a);
        let second = cache.save(&b);
        assert!(same(&first, &second));
        b.children.clear();
        b.first_baseline = Some(LayoutUnit::zero());
        let third = cache.save(&b);
        assert!(!same(&first, &third));
        cache.clear();
        let f = first.restore();
        let s = second.restore();
        let t = third.restore();
        assert!(f.children.shares_with(&a.children));
        assert!(!f.children.shares_with(&s.children));
        assert_ne!(f.node_id, s.node_id);
        assert_eq!(s.node_id, t.node_id);
        assert_ne!(f.children[0].node_id, s.children[0].node_id);
        assert_eq!(s.first_baseline, None);
        assert_eq!(t.first_baseline, Some(LayoutUnit::zero()));
        assert!(t.children.is_empty());
    }

    #[test]
    fn special_geometry_keeps_every_field() {
        let mut cache = Boxes::default();
        let mut f = Fragment::new_box(NodeId::NONE, PhysicalSize::zero());
        f.baseline_offset = -0.0;
        let saved = cache.save(&f);
        assert!(matches!(saved, Saved::Full(_)));
        assert_eq!(
            saved.restore().baseline_offset.to_bits(),
            (-0.0f32).to_bits()
        );
        f.baseline_offset = 0.;
        f.decoration_clip_rects
            .push(div_geometry::PhysicalRect::default());
        let saved = cache.save(&f);
        f.decoration_clip_rects.clear();
        assert!(matches!(saved, Saved::Full(_)));
        assert_eq!(saved.restore().decoration_clip_rects.len(), 1);
    }

    #[test]
    fn repeated_measurements_share_only_an_exact_line_or_run() {
        let new = || Fragment::new_box(NodeId::NONE, PhysicalSize::zero());
        let make_shape = || Arc::new(div_text::ShapeResult::empty(div_text::TextDirection::Ltr));
        let mut run = new();
        run.kind = FragmentKind::Text;
        run.text_content = Some("A".into());
        run.shape_result = Some(make_shape());
        run.inherited_style = Some(Arc::new(div_style::ComputedStyle::initial()));
        run.baseline_offset = 9.;
        let mut cache = Boxes::default();
        let make = |run: Fragment| {
            let mut block = new();
            let mut line = new();
            line.baseline_offset = 10.;
            line.children = vec![run].into();
            block.children = vec![line].into();
            block
        };
        let original = make(run.clone());
        let layouts = [super::super::KeptLayout {
            space: Arc::new(
                super::super::SpaceKey::with_fragmentation(&crate::ConstraintSpace::for_root(
                    LayoutUnit::from_i32(400),
                    LayoutUnit::from_i32(300),
                ))
                .unwrap(),
            ),
            used: 1,
            fragment: cache.save(&original),
        }];
        let mut block = make(run.clone());
        assert!(!block.children.shares_with(&original.children));
        share_line(&mut block, &layouts);
        assert!(block.children.shares_with(&original.children));
        let mut wide = make(run.clone());
        wide.children[0].size.width = LayoutUnit::from_i32(420);
        share_line(&mut wide, &layouts);
        assert!(!wide.children.shares_with(&block.children));
        assert!(wide.children[0]
            .children
            .shares_with(&block.children[0].children));
        wide.children[0].children[0].text_start = 10;
        assert_eq!(block.children[0].children[0].text_start, 0);
        for n in 0..7 {
            let mut other = run.clone();
            match n {
                0 => other.text_start = 1,
                1 => other.text_content = Some("B".into()),
                2 => other.baseline_offset = 8.,
                3 => other.shape_result = Some(make_shape()),
                4 => other.is_hidden_for_paint = true,
                5 => other.inherited_style = None,
                _ => other
                    .decoration_clip_rects
                    .push(div_geometry::PhysicalRect::default()),
            }
            let mut different = make(other);
            share_line(&mut different, &layouts);
            assert!(!different.children[0]
                .children
                .shares_with(&block.children[0].children));
        }
    }
}
