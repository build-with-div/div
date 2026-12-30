//! When every child stays in its ordinary paint phase (CSS 2.2, Appendix E).
//! Inspect the current styles on the tree being recorded. In particular, a
//! change of opacity or z-index need not produce a new layout.

use div_dom::Document;
use div_geometry::PhysicalOffset;
use div_layout::{Fragment, FragmentKind};
use div_style::{ColumnSpan, Position};

/// None of the descendant searches for stacking entries can find one.
/// Columns have separate collection rules, and a projected copy may have
/// to paint with its producer even when its position is static.
pub(super) fn ordinary(children: &[Fragment], doc: &Document) -> bool {
    fn check(children: &[Fragment], doc: &Document, depth: usize) -> bool {
        children.iter().all(|child| {
            if depth == 0
                || child.authored_projection.is_some()
                || !matches!(child.kind, FragmentKind::Box | FragmentKind::Text)
            {
                return false;
            }
            if !child.node_id.is_none() {
                let style = &doc.node(child.node_id).style;
                if style.position != Position::Static
                    || style.z_index.is_some()
                    || style.opacity < 1.0
                {
                    return false;
                }
            }
            child.children.is_empty() || check(&child.children, doc, depth - 1)
        })
    }
    // Bound the extra visits to a fragment when checking nested containers.
    check(children, doc, 12)
}

/// Paint ordinary children in sequence if they need no separate passes.
pub(super) fn paint_in_sequence(
    canvas: &super::Canvas,
    children: &[Fragment],
    doc: &Document,
    offset: PhysicalOffset,
    owner: Option<&Fragment>,
    items: bool,
) -> bool {
    if !can_paint_in_sequence(children, doc, owner, items) {
        return false;
    }
    for child in children {
        super::paint_fragment_tracked(canvas, child, doc, offset);
    }
    true
}

fn can_paint_in_sequence(
    children: &[Fragment],
    doc: &Document,
    owner: Option<&Fragment>,
    items: bool,
) -> bool {
    if doc.forced_colors.is_some()
        || owner.is_some_and(|f| f.table_part.is_some() || f.collapsed_table_border_data.is_some())
    {
        return false;
    }
    children.iter().all(|child| {
        if child.node_id.is_none() {
            return true;
        }
        // Only flex and grid items are atomic here. Other boxes may need
        // to paint their backgrounds before preceding siblings' text.
        if !items && child.kind == FragmentKind::Box {
            return false;
        }
        let style = &doc.node(child.node_id).style;
        !style.display.is_table_wrapper() && style.column_span != ColumnSpan::All
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::PhysicalSize;

    #[test]
    fn stacking_changes_inside_an_unchanged_fragment_tree() {
        let mut doc = Document::new();
        let parent = doc.create_node(ElementTag::Div);
        let item = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), parent);
        doc.append_child(parent, item);
        let mut fragments = [Fragment::new_box(parent, PhysicalSize::zero())];
        fragments[0]
            .children
            .push(Fragment::new_box(item, PhysicalSize::zero()));
        assert!(ordinary(&fragments, &doc));
        for level in [-1, 0, 1] {
            doc.update_resolved_style(item, |style| style.z_index = Some(level));
            assert!(!ordinary(&fragments, &doc));
        }
        doc.update_resolved_style(item, |style| {
            style.z_index = None;
            style.opacity = 0.5;
        });
        assert!(!ordinary(&fragments, &doc));
        doc.update_resolved_style(item, |style| {
            style.opacity = 1.0;
            style.position = Position::Relative;
        });
        assert!(!ordinary(&fragments, &doc));
        doc.update_resolved_style(item, |style| style.position = Position::Static);
        assert!(ordinary(&fragments, &doc));
        fragments[0].children[0].kind = FragmentKind::ColumnBox;
        assert!(!ordinary(&fragments, &doc));
    }

    #[test]
    fn block_decoration_and_spanner_outlines_keep_their_phases() {
        let mut doc = Document::new();
        let item = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), item);
        let children = [Fragment::new_box(item, PhysicalSize::zero())];
        assert!(ordinary(&children, &doc));
        assert!(can_paint_in_sequence(&children, &doc, None, true));
        assert!(!can_paint_in_sequence(&children, &doc, None, false));
        doc.update_resolved_style(item, |style| style.column_span = ColumnSpan::All);
        assert!(!can_paint_in_sequence(&children, &doc, None, true));
    }
}
