//! What the boxes of a long list can paint, from one frame to the next.
//!
//! To leave the rows of a list out that a frame cannot show, all that is in
//! them has to be gone over once. A scrolled frame, or one in which another
//! row changed, finds what was worked out before.

use div_dom::{Document, NodeId};
use div_geometry::{RasterConfiguration, ViewportMetrics};
use div_layout::{Fragment, FragmentChildren};

use super::Area;
use crate::RecordingChanges;

/// What the children of a box can paint, or `None` where that is not known.
/// It counts from the corner of the box.
struct Remembered {
    /// The list it was worked out for. While it is kept here a change makes
    /// it another list.
    children: FragmentChildren,
    ink: Option<Area>,
}

/// The ink of the children of boxes, by the node of the box.
#[derive(Default)]
pub(crate) struct InkMemory {
    surface: Option<(ViewportMetrics, RasterConfiguration)>,
    boxes: Vec<Option<Remembered>>,
}

impl InkMemory {
    /// Before each recording: forgets what `changes` can have altered since
    /// the last one. A box paints what its own style and those of the nodes
    /// in it say, so the boxes around a changed node go.
    pub(crate) fn follow(
        &mut self,
        doc: &Document,
        viewport: ViewportMetrics,
        changes: &RecordingChanges,
    ) {
        let surface = Some((viewport, doc.raster_configuration()));
        let nodes = match changes {
            RecordingChanges::Nodes(nodes) if self.surface == surface => nodes,
            _ => {
                self.boxes.clear();
                self.surface = surface;
                return;
            }
        };
        if self.boxes.is_empty() {
            return;
        }
        for &node in nodes {
            let mut around = node;
            while !around.is_none() {
                if let Some(remembered) = self.boxes.get_mut(around.index()) {
                    *remembered = None;
                }
                around = doc.node(around).parent;
            }
        }
    }

    /// The ink of the children of `fragment`, which `look` works out if this
    /// list of them is a new one.
    pub(super) fn children(
        &mut self,
        fragment: &Fragment,
        look: impl FnOnce() -> Option<Area>,
    ) -> Option<Area> {
        let node: NodeId = fragment.node_id;
        if self.boxes.len() <= node.index() {
            self.boxes.resize_with(node.index() + 1, || None);
        }
        let place = &mut self.boxes[node.index()];
        if let Some(remembered) = place {
            if remembered.children.shares_with(&fragment.children) {
                if div_layout::CHECKS_KEPT_RESULTS {
                    assert_eq!(remembered.ink, look(), "the ink in {node:?} changed unseen");
                }
                return remembered.ink;
            }
        }
        let ink = look();
        *place = Some(Remembered {
            children: fragment.children.clone(),
            ink,
        });
        ink
    }
}

#[cfg(test)]
mod tests {
    use div_dom::ElementTag;

    use super::*;

    #[test]
    fn a_change_forgets_the_boxes_around_it_and_a_new_window_all() {
        let mut doc = Document::new();
        let root = doc.root();
        let mut add = |parent| {
            let node = doc.create_node(ElementTag::Div);
            doc.append_child(parent, node);
            node
        };
        let list = add(root);
        let (row, other) = (add(list), add(list));
        let inner = add(row);

        let viewport = |width| ViewportMetrics::from_logical_size(width, 100.0, 1.0).unwrap();
        let mut memory = InkMemory::default();
        let known = |memory: &InkMemory| {
            [list, row, other, inner].map(|node| {
                let place = memory.boxes.get(node.index());
                place.is_some_and(Option::is_some)
            })
        };
        let fill = |memory: &mut InkMemory| {
            for node in [list, row, other, inner] {
                let mut fragment = Fragment::new_box(node, Default::default());
                fragment.children = vec![fragment.clone()].into();
                assert_eq!(memory.children(&fragment, || None), None);
            }
        };

        // The first recording knows of no window yet.
        memory.follow(&doc, viewport(100.0), &RecordingChanges::Nodes(vec![]));
        fill(&mut memory);
        memory.follow(&doc, viewport(100.0), &RecordingChanges::Nodes(vec![inner]));
        assert_eq!(known(&memory), [false, false, true, false]);
        fill(&mut memory);
        memory.follow(&doc, viewport(100.0), &RecordingChanges::Nodes(vec![other]));
        assert_eq!(known(&memory), [false, true, false, true]);
        memory.follow(&doc, viewport(120.0), &RecordingChanges::Nodes(vec![]));
        assert_eq!(known(&memory), [false; 4]);
        fill(&mut memory);
        let reason = crate::FullRecordReason::Structure;
        memory.follow(&doc, viewport(120.0), &RecordingChanges::Unknown(reason));
        assert_eq!(known(&memory), [false; 4]);
    }
}
