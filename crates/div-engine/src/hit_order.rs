//! The order in which boxes lie on each other, for hit testing.
//!
//! A positioned box or a stacking context is a layer. It is ordered in the
//! nearest stacking context around it, by `z-index` and then by the order of
//! the document, no matter which box lays it out (CSS 2.2, appendix E).

use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::Arc;

use div_dom::{Document, NodeId};
use div_paint::paint_order;
use div_style::Position;

/// One place in a stacking context: the `z-index`, whether it is a layer
/// (layers with `z-index: 0` are above the content), and the rank among the
/// layers of that index.
type Place = (i32, bool, usize);

const OWN_BOX: Place = (i32::MIN, false, 0);
const CONTENT: Place = (0, false, 0);

/// The layer that a fragment is in.
#[derive(Clone)]
pub(crate) struct Layer {
    /// The places from the root to the stacking context around the fragment.
    context: Arc<[Place]>,
    /// The places from the root to the layer itself.
    own: Arc<[Place]>,
    /// The key of the boxes that the layer holds, its own box aside.
    content: Arc<[Place]>,
}

fn with(places: &[Place], last: Place) -> Arc<[Place]> {
    places.iter().copied().chain([last]).collect()
}

impl Layer {
    pub(crate) fn root() -> Self {
        let root: Arc<[Place]> = Arc::new([]);
        Layer {
            context: root.clone(),
            own: root,
            content: with(&[], CONTENT),
        }
    }

    fn inside(&self, place: Place, is_context: bool) -> Self {
        let own = with(&self.context, place);
        Layer {
            context: if is_context {
                own.clone()
            } else {
                self.context.clone()
            },
            content: with(&own, CONTENT),
            own,
        }
    }

    /// The layer of the box of `node`, a child of a box in this layer. The
    /// second value tells whether the box starts it.
    pub(crate) fn of_box(&self, node: NodeId, doc: &Document, ranks: &SourceRanks) -> (Self, bool) {
        let style = &doc.node(node).style;
        let in_top_layer = doc.top_layer().iter().any(|entry| entry.node == node);
        let is_context = in_top_layer
            || paint_order::has_stacking_effect(style)
            || paint_order::is_item_with_z_index(node, doc)
            || matches!(style.position, Position::Fixed | Position::Sticky)
            || (style.position != Position::Static && style.z_index.is_some());
        if !is_context && style.position == Position::Static {
            return (self.clone(), false);
        }
        // `z-index` has no effect on a box that is neither positioned nor an
        // item of a flex container or a grid.
        let ordered =
            style.position != Position::Static || paint_order::is_item_with_z_index(node, doc);
        let z = style.z_index.filter(|_| ordered).unwrap_or(0);
        let rank = ranks.of(node);
        (self.inside((z, true, rank), is_context), true)
    }

    /// The layer of a child in a 3D scene, whose children come by depth.
    pub(crate) fn in_scene(&self, index: usize) -> Self {
        self.inside((0, true, index), true)
    }

    /// The key of a box: boxes with greater keys lie above.
    pub(crate) fn key(&self, starts_layer: bool) -> Arc<[Place]> {
        if starts_layer {
            with(&self.own, OWN_BOX)
        } else {
            self.content.clone()
        }
    }
}

/// The position of every node in the document, with the items of flex
/// containers and grids in their `order`. They are counted when a box starts
/// a layer, which few pages' boxes do.
pub(crate) struct SourceRanks<'a> {
    doc: &'a Document,
    ranks: OnceCell<HashMap<NodeId, usize>>,
}

impl<'a> SourceRanks<'a> {
    pub(crate) fn new(doc: &'a Document) -> Self {
        SourceRanks {
            doc,
            ranks: OnceCell::new(),
        }
    }

    fn of(&self, node: NodeId) -> usize {
        let ranks = self.ranks.get_or_init(|| {
            let mut ranks = HashMap::with_capacity(self.doc.node_count());
            let mut pending = vec![self.doc.root()];
            while let Some(node) = pending.pop() {
                ranks.insert(node, ranks.len());
                let children = paint_order::source_children(self.doc, node);
                pending.extend(children.into_iter().rev());
            }
            ranks
        });
        ranks.get(&node).copied().unwrap_or(usize::MAX)
    }
}
