//! Finding the elements that a selector list matches (DOM Standard,
//! "scope-match a selectors string").

use crate::{Engine, NodeHandle, SelectorMatchError};
use div_style::selector::Selector;

impl Engine {
    /// The first `limit` descendants of `root` that match `list`, in tree
    /// order. `:scope` means the element `scope`, or the root element without
    /// one.
    pub fn find_matching(
        &self,
        root: NodeHandle,
        list: &[Selector],
        scope: Option<NodeHandle>,
        limit: usize,
    ) -> Result<Vec<NodeHandle>, SelectorMatchError> {
        // Without them, `li + li` walks the whole list again for each row.
        let _places = self.sibling_index.keep();
        let mut found = Vec::new();
        let mut pending = self.children(root)?;
        pending.reverse();
        while let Some(node) = pending.pop() {
            if found.len() == limit {
                break;
            }
            if self.matches_scoped_selector_list(node, list, scope)? {
                found.push(node);
            }
            pending.extend(self.children(node)?.into_iter().rev());
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Engine, NodeHandle, ViewportMetrics};
    use div_dom::ElementTag;
    use div_style::selector::Selector;

    fn parsed(text: &str) -> Vec<Selector> {
        let (list, dropped) =
            div_style::selector_parser::parse_selector_list_forgiving(text, None).unwrap();
        assert!(dropped.is_empty());
        list
    }

    /// The tree may change between two searches, so nothing of the first may
    /// be left in the second.
    #[test]
    fn a_search_forgets_the_places_of_the_one_before() {
        let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let rows: Vec<NodeHandle> = (0..4)
            .map(|_| engine.create_native_element(ElementTag::Div).unwrap())
            .collect();
        for row in &rows[..3] {
            engine.append_child(root, *row).unwrap();
        }
        let odd = parsed(":nth-child(odd)");
        let find = |engine: &Engine, limit| engine.find_matching(root, &odd, None, limit).unwrap();
        assert_eq!(find(&engine, usize::MAX), [rows[0], rows[2]]);
        assert_eq!(find(&engine, 1), [rows[0]]);
        assert!(find(&engine, 0).is_empty());
        engine.insert_before(root, rows[3], rows[0]).unwrap();
        assert_eq!(find(&engine, usize::MAX), [rows[3], rows[1]]);
    }
}
