//! The fallback select painter reads text from the DOM, even for replaced
//! controls where layout has no option fragments to paint.

use div_dom::{Document, ElementTag, NodeId};
use div_style::Display;

pub(super) fn first(doc: &Document, select: NodeId, list_box: bool) -> Option<&str> {
    doc.children(select)
        .filter(|&id| matches!(doc.node(id).tag, ElementTag::Option | ElementTag::OptGroup))
        .find_map(|id| descendant_text(doc, id, list_box))
}

fn descendant_text(doc: &Document, id: NodeId, list_box: bool) -> Option<&str> {
    let node = doc.node(id);
    // A hidden group suppresses its whole subtree, including block options.
    // A closed drop-down can still show the label of a hidden choice.
    if list_box && node.style.display == Display::None {
        return None;
    }
    node.text.as_deref().or_else(|| {
        doc.children(id)
            .find_map(|child| descendant_text(doc, child, list_box))
    })
}
