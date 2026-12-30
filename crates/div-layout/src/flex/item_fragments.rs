//! Storage for positioned flex items.

use super::FlexItem;
use crate::Fragment;

/// Each item belongs to one line. Collapsed items participate in sizing
/// but produce no child here. A short row can otherwise keep several
/// spare fragment slots for the lifetime of the layout.
pub(super) fn for_items(items: &[FlexItem]) -> Vec<Fragment> {
    Vec::with_capacity(items.iter().filter(|item| !item.is_collapsed).count())
}

#[cfg(test)]
mod tests {
    use crate::{flex::flex_layout, ConstraintSpace};
    use div_dom::{Document, ElementTag};
    use div_geometry::{LayoutUnit, Length};
    use div_style::{Display, FlexWrap, Visibility};

    #[test]
    fn rows_reserve_only_the_fragments_they_emit() {
        let mut doc = Document::new();
        let row = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), row);
        doc.update_resolved_style(row, |style| {
            style.display = Display::Flex;
            style.width = Length::px(50.0);
            style.flex_wrap = FlexWrap::Wrap;
        });
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(100), LayoutUnit::from_i32(100));
        let mut expected = Vec::new();
        for collapsed in [true, false, false, true, false, false, false] {
            let child = doc.create_node(ElementTag::Div);
            doc.append_child(row, child);
            doc.update_resolved_style(child, |style| {
                style.display = Display::Block;
                style.width = Length::px(25.0);
                style.height = Length::px(10.0);
                if collapsed {
                    style.visibility = Visibility::Collapse;
                }
            });
            if !collapsed {
                expected.push(child);
            }
            let result = flex_layout(&doc, row, &space);
            assert_eq!(result.children.capacity(), expected.len());
            assert!(result
                .children
                .iter()
                .map(|f| f.node_id)
                .eq(expected.iter().copied()));
        }
    }
}
