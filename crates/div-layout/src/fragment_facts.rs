//! What few trees of fragments hold.
//!
//! The stages over a finished tree look for boxes in columns, for tables, for
//! sticky boxes and so on. Most pages have none of them, or have them in one
//! place, and the tree of a large page is long to go through. So each list of
//! children remembers whether one of these is in it or below it. The lists
//! are shared with the kept results of the boxes, so after a small change
//! only the lists that are new are looked through.

use std::sync::atomic::{AtomicU16, Ordering};

use crate::layout_context::LayoutDocument;
use crate::{Fragment, FragmentTablePart};

/// Something a fragment can have. It depends on the fragment alone, or on
/// what a node's style was when its box was laid out.
#[derive(Clone, Copy)]
#[repr(u16)]
pub(crate) enum Fact {
    /// A piece of a box that a column or a page broke.
    Piece = 1,
    /// Rectangles in the coordinates of a source box.
    SourceCoordinates = 2,
    /// A table's box.
    Table = 4,
    /// A record of the box it was projected from.
    Projection = 8,
    /// A sticky box, or one that was placed as such.
    Sticky = 16,
}

/// The facts a list of fragments was asked for, and those that hold.
#[derive(Default)]
pub(crate) struct Facts(AtomicU16);

/// Where the bits of the facts that hold start.
const HOLDS: u16 = 8;

impl Clone for Facts {
    fn clone(&self) -> Self {
        Self(AtomicU16::new(self.0.load(Ordering::Relaxed)))
    }
}

impl Facts {
    /// Whether `fact` holds, which `look` finds out the first time.
    pub(crate) fn ask(&self, fact: Fact, look: impl FnOnce() -> bool) -> bool {
        let fact = fact as u16;
        let facts = self.0.load(Ordering::Relaxed);
        if facts & fact != 0 {
            return facts >> HOLDS & fact != 0;
        }
        let holds = look();
        let found = fact | if holds { fact << HOLDS } else { 0 };
        self.0.fetch_or(found, Ordering::Relaxed);
        holds
    }

    /// Forgets all of them: the list is about to change.
    pub(crate) fn forget(&mut self) {
        *self.0.get_mut() = 0;
    }
}

/// Whether `has` is true of `fragment` or of one below it. `has` must be the
/// same for every question about `fact`.
fn holds(fragment: &Fragment, fact: Fact, has: &impl Fn(&Fragment) -> bool) -> bool {
    has(fragment)
        || fragment.children.facts().ask(fact, || {
            fragment
                .children
                .iter()
                .any(|child| holds(child, fact, has))
        })
}

/// Whether the tree has a piece of a broken box.
pub(crate) fn has_pieces(fragment: &Fragment) -> bool {
    holds(fragment, Fact::Piece, &is_piece)
}

fn is_piece(fragment: &Fragment) -> bool {
    let geometry = &fragment.box_geometry;
    geometry.is_some_and(|geometry| geometry.continuation_record)
}

/// Whether any box in the tree can have rectangles in the coordinates of a
/// source box: only pieces and boxes with promoted ancestors do.
pub fn has_source_coordinates(fragment: &Fragment) -> bool {
    holds(fragment, Fact::SourceCoordinates, &|fragment| {
        is_piece(fragment) || !fragment.promoted_transform_ancestors.is_empty()
    })
}

/// Whether the tree has the box of a table.
pub(crate) fn has_tables(fragment: &Fragment) -> bool {
    holds(fragment, Fact::Table, &|fragment| {
        fragment.table_part == Some(FragmentTablePart::Table)
    })
}

/// Whether the tree has a record of an authored projection.
pub fn has_projections(fragment: &Fragment) -> bool {
    holds(fragment, Fact::Projection, &|fragment| {
        fragment.authored_projection.is_some()
    })
}

/// Whether the tree has a box that is sticky or was placed as such.
pub(crate) fn has_sticky_box(doc: &dyn LayoutDocument, fragment: &Fragment) -> bool {
    use div_style::Position;
    fn is_sticky(doc: &dyn LayoutDocument, fragment: &Fragment) -> bool {
        fragment.sticky_timeline_geometry.is_some()
            || (!fragment.node_id.is_none()
                && doc.node(fragment.node_id).style.position == Position::Sticky)
    }
    fn look(doc: &dyn LayoutDocument, fragment: &Fragment) -> bool {
        is_sticky(doc, fragment) || fragment.children.iter().any(|child| look(doc, child))
    }
    // A position that changes makes the lists around its box new, as for the
    // stages of [`crate::fragment_children::Stage`].
    if crate::retained::keeps_stages(doc) {
        holds(fragment, Fact::Sticky, &|fragment| is_sticky(doc, fragment))
    } else {
        look(doc, fragment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FragmentBoxGeometry;
    use div_dom::{Document, ElementTag, NodeId};
    use div_geometry::PhysicalSize;

    fn tree(document: &mut Document, depth: usize) -> Fragment {
        let node = document.create_node(ElementTag::Div);
        let mut fragment = Fragment::new_box(node, PhysicalSize::zero());
        if depth > 0 {
            for _ in 0..2 {
                let child = tree(document, depth - 1);
                fragment.children.push(child);
            }
        }
        fragment
    }

    /// Every way to change a list goes through its `DerefMut`.
    #[test]
    fn a_list_that_changes_is_looked_through_again() {
        let mut root = tree(&mut Document::new(), 3);
        let mut captured = root.children[0].clone();
        crate::fragment_geometry::capture_source(
            &mut captured,
            div_geometry::WritingDirectionMode::horizontal_ltr(),
        );
        let geometry = captured.box_geometry.expect("a captured box");
        assert!(!has_tables(&root) && !has_pieces(&root) && !has_source_coordinates(&root));

        let deep = &mut root.children[1].children[0].children[1];
        deep.table_part = Some(FragmentTablePart::Table);
        assert!(has_tables(&root) && !has_pieces(&root));
        assert!(!has_tables(&root.children[0]) && has_tables(&root.children[1]));

        let kept = root.clone();
        let deep = &mut root.children[1].children[0].children[1];
        deep.table_part = None;
        deep.box_geometry = Some(FragmentBoxGeometry {
            continuation_record: true,
            ..geometry
        });
        assert!(!has_tables(&root) && has_pieces(&root) && has_source_coordinates(&root));
        assert!(has_tables(&kept) && !has_pieces(&kept));

        root.children.iter_mut().for_each(|child| {
            child.children = Default::default();
        });
        assert!(!has_pieces(&root) && !has_source_coordinates(&root));
        root.box_geometry = Some(FragmentBoxGeometry {
            continuation_record: true,
            ..geometry
        });
        assert!(has_pieces(&root));
    }

    #[test]
    fn a_sticky_box_is_found_with_and_without_kept_results() {
        let mut document = Document::new();
        let root = tree(&mut document, 2);
        let leaf: NodeId = root.children[1].children[1].node_id;
        assert!(!has_sticky_box(&document, &root));
        document.update_resolved_style(leaf, |style| {
            style.position = div_style::Position::Sticky;
        });
        assert!(has_sticky_box(&document, &root));
        assert!(!has_sticky_box(&document, &root.children[0]));
    }

    /// A page whose rows become sticky, broken by columns, tables or none of
    /// them, one after the other. In tests [`crate::LayoutCache::layout`]
    /// compares the tree with that of a layout that keeps nothing, so a list
    /// that remembered too much would show.
    #[test]
    fn kept_lists_follow_what_their_boxes_become() {
        use div_geometry::Length;
        use div_style::{Display, Overflow, Position};

        let mut document = Document::new();
        let root = document.root();
        let mut add = |parent: NodeId, height: f32| {
            let node = document.create_node(ElementTag::Div);
            document.append_child(parent, node);
            document.update_resolved_style(node, |style| {
                style.display = Display::Block;
                style.height = Length::px(height);
            });
            node
        };
        let scroller = add(root, 100.0);
        let rows: Vec<_> = (0..4).map(|_| add(scroller, 60.0)).collect();
        let cells: Vec<_> = rows.iter().map(|row| add(*row, 20.0)).collect();
        let leaves: Vec<_> = cells.iter().map(|cell| add(*cell, 10.0)).collect();
        document.update_resolved_style(scroller, |style| {
            style.overflow_x = Overflow::Auto;
            style.overflow_y = Overflow::Auto;
        });

        let space = crate::ConstraintSpace::for_root(
            div_geometry::LayoutUnit::from_i32(300),
            div_geometry::LayoutUnit::from_i32(200),
        );
        let mut cache = crate::LayoutCache::default();
        // The same looked up in every box of the tree.
        fn all<'a>(fragment: &'a Fragment, found: &mut Vec<&'a Fragment>) {
            found.push(fragment);
            for child in &fragment.children {
                all(child, found);
            }
        }
        let mut layout = |document: &mut Document| {
            // Twice: the second one returns the tree of the first.
            cache.layout(document, &space);
            let root = cache.layout(document, &space);
            let facts = [
                has_sticky_box(document, &root),
                has_pieces(&root),
                has_tables(&root),
            ];
            let mut boxes = Vec::new();
            all(&root, &mut boxes);
            let any = |is: &dyn Fn(&Fragment) -> bool| boxes.iter().any(|fragment| is(fragment));
            let looked_up = [
                any(&|fragment| fragment.sticky_timeline_geometry.is_some()),
                any(&is_piece),
                any(&|fragment| fragment.table_part == Some(FragmentTablePart::Table)),
            ];
            assert_eq!(facts, looked_up);
            facts
        };
        assert_eq!(layout(&mut document), [false, false, false]);
        for node in [rows[1], cells[2], leaves[0]] {
            let mut change = |sticky: bool, columns: bool, table: bool| {
                document.update_resolved_style(node, |style| {
                    style.position = if sticky {
                        Position::Sticky
                    } else {
                        Position::Static
                    };
                    style.top = if sticky {
                        Length::px(5.0)
                    } else {
                        Length::auto()
                    };
                    style.display = if table {
                        Display::Table
                    } else {
                        Display::Block
                    };
                });
                document.update_resolved_style(scroller, |style| {
                    style.column_count = columns.then_some(2);
                });
                // Taller than the columns, so that they break it.
                document.update_resolved_style(rows[3], |style| {
                    style.height = Length::px(if columns { 150.0 } else { 60.0 });
                });
                document.node_mut(scroller).scroll_top = if sticky { 30.0 } else { 0.0 };
                assert_eq!(layout(&mut document), [sticky, columns, table], "{node:?}");
            };
            for only in 0..3 {
                change(only == 0, only == 1, only == 2);
                change(false, false, false);
            }
        }
    }
}
