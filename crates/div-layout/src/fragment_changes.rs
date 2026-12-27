//! Changes to a few fragments of a finished tree.
//!
//! Most of a tree is shared with the kept results of its boxes, and getting
//! at a child mutably copies the list it is in. A pass that changes few
//! fragments therefore looks for them first, in the shared tree, and then
//! goes only to those.

use crate::Fragment;

/// The changes a pass over a tree found, and where it is in that tree.
pub(crate) struct FragmentChanges<T> {
    /// The index of the child to go to at each level.
    path: Vec<usize>,
    found: Vec<(Vec<usize>, T)>,
}

impl<T> FragmentChanges<T> {
    pub(crate) fn new() -> Self {
        Self {
            path: Vec::new(),
            found: Vec::new(),
        }
    }

    /// The changes `change` returns for `root` and the fragments below it,
    /// each asked before its children.
    pub(crate) fn find(root: &Fragment, mut change: impl FnMut(&Fragment) -> Option<T>) -> Self {
        fn visit<T>(
            changes: &mut FragmentChanges<T>,
            fragment: &Fragment,
            change: &mut impl FnMut(&Fragment) -> Option<T>,
        ) {
            if let Some(found) = change(fragment) {
                changes.add(found);
            }
            changes.each_child(fragment, |changes, child| visit(changes, child, change));
        }
        let mut changes = Self::new();
        visit(&mut changes, root, &mut change);
        changes
    }

    /// Notes a change of the fragment the walk is at.
    pub(crate) fn add(&mut self, change: T) {
        self.found.push((self.path.clone(), change));
    }

    /// Walks on to each child of `fragment`, the one the walk is at.
    pub(crate) fn each_child(
        &mut self,
        fragment: &Fragment,
        mut visit: impl FnMut(&mut Self, &Fragment),
    ) {
        for (index, child) in fragment.children.iter().enumerate() {
            self.path.push(index);
            visit(self, child);
            self.path.pop();
        }
    }

    /// Makes the changes in the tree they were found in.
    pub(crate) fn apply(self, root: &mut Fragment, mut apply: impl FnMut(&mut Fragment, T)) {
        for (path, change) in self.found {
            let mut fragment = &mut *root;
            for index in path {
                fragment = &mut fragment.children[index];
            }
            apply(fragment, change);
        }
    }
}
