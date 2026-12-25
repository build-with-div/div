//! The child fragments of a fragment, shared until one side changes them.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use crate::Fragment;

/// The children of a [`Fragment`]. It is used like the `Vec<Fragment>` it
/// holds. Cloning one shares the list: the retained results of a layout and
/// the tree built from them have the same children until either is changed,
/// and only then is the changed list copied, one level deep.
#[derive(Clone)]
pub struct FragmentChildren(Arc<Vec<Fragment>>);

impl FragmentChildren {
    /// No children.
    pub fn new() -> Self {
        thread_local! {
            static EMPTY: Arc<Vec<Fragment>> = Arc::new(Vec::new());
        }
        Self(EMPTY.with(Arc::clone))
    }

    /// The list on its own, copied if it is shared.
    pub fn into_vec(self) -> Vec<Fragment> {
        Arc::unwrap_or_clone(self.0)
    }

    /// Whether both are the same list, not only equal ones.
    pub fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Default for FragmentChildren {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FragmentChildren {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl Deref for FragmentChildren {
    type Target = Vec<Fragment>;

    #[inline]
    fn deref(&self) -> &Vec<Fragment> {
        &self.0
    }
}

impl DerefMut for FragmentChildren {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vec<Fragment> {
        Arc::make_mut(&mut self.0)
    }
}

impl From<Vec<Fragment>> for FragmentChildren {
    fn from(children: Vec<Fragment>) -> Self {
        Self(Arc::new(children))
    }
}

impl From<FragmentChildren> for Vec<Fragment> {
    fn from(children: FragmentChildren) -> Self {
        children.into_vec()
    }
}

impl FromIterator<Fragment> for FragmentChildren {
    fn from_iter<I: IntoIterator<Item = Fragment>>(children: I) -> Self {
        Vec::from_iter(children).into()
    }
}

impl IntoIterator for FragmentChildren {
    type Item = Fragment;
    type IntoIter = std::vec::IntoIter<Fragment>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a> IntoIterator for &'a FragmentChildren {
    type Item = &'a Fragment;
    type IntoIter = std::slice::Iter<'a, Fragment>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut FragmentChildren {
    type Item = &'a mut Fragment;
    type IntoIter = std::slice::IterMut<'a, Fragment>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}
