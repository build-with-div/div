//! Keep item fragments in the order in which the grid will paint them.
//! Ordinary items contribute to the final baseline groups before subgrids
//! can be laid out. Both passes use the same grid item indices.

use super::GridItem;
use crate::Fragment;
use div_geometry::LogicalBoxStrut;

pub(super) struct ItemFragments {
    children: Vec<Fragment>,
    measured: Vec<(usize, LogicalBoxStrut)>,
}

impl ItemFragments {
    pub(super) fn new(count: usize) -> Self {
        Self {
            children: Vec::with_capacity(count),
            measured: Vec::with_capacity(count),
        }
    }

    pub(super) fn push(&mut self, index: usize, child: Fragment, margins: LogicalBoxStrut) {
        self.children.push(child);
        self.measured.push((index, margins));
    }

    pub(super) fn measured<'a>(
        &'a self,
        items: &'a [GridItem],
    ) -> impl Iterator<Item = (&'a GridItem, &'a Fragment, LogicalBoxStrut)> {
        self.measured
            .iter()
            .zip(&self.children)
            .map(|(&(index, margins), child)| (&items[index], child, margins))
    }

    /// Without subgrids the original vector becomes the container's child
    /// list. Otherwise merge the deferred items into the gaps in one pass.
    pub(super) fn finish(
        self,
        items: &[GridItem],
        mut subgrid: impl FnMut(&GridItem) -> Fragment,
    ) -> Vec<Fragment> {
        if self.children.len() == items.len() {
            return self.children;
        }
        let mut indices = self.measured.into_iter().map(|(i, _)| i).peekable();
        let mut children = self.children.into_iter();
        items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                if indices.next_if_eq(&i).is_some() {
                    children.next().expect("each measured item has a fragment")
                } else {
                    subgrid(item)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};
    use div_geometry::PhysicalSize;

    #[test]
    fn subgrids_fill_their_own_slots_after_baseline_measurement() {
        let mut doc = Document::new();
        let mut items: Vec<_> = (0..5)
            .map(|source_index| GridItem {
                node_id: doc.create_node(ElementTag::Div),
                source_index,
                column_start: 0,
                column_span: 1,
                row_start: source_index,
                row_span: 1,
            })
            .collect();
        items.swap(1, 4);
        let child = |item: &GridItem| Fragment::new_box(item.node_id, PhysicalSize::zero());
        for deferred in 0..(1 << items.len()) {
            let mut laid_out = ItemFragments::new(items.len());
            let mut expected = Vec::new();
            for (index, item) in items.iter().enumerate() {
                if deferred & (1 << index) == 0 {
                    laid_out.push(index, child(item), LogicalBoxStrut::default());
                    expected.push(item.node_id);
                }
            }
            let measured: Vec<_> = laid_out
                .measured(&items)
                .map(|(item, fragment, _)| {
                    assert_eq!(item.node_id, fragment.node_id);
                    item.node_id
                })
                .collect();
            assert_eq!(measured, expected);
            let original = laid_out.children.as_ptr();
            let mut built = 0;
            let children = laid_out.finish(&items, |item| {
                built += 1;
                child(item)
            });
            assert_eq!(built, items.len() - expected.len());
            assert!(children
                .iter()
                .map(|f| f.node_id)
                .eq(items.iter().map(|i| i.node_id)));
            if deferred == 0 {
                assert_eq!(children.as_ptr(), original);
            }
        }
    }
}
