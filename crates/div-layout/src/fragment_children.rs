//! The child fragments of a fragment, shared until one side changes them.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

use crate::fragment_facts::Facts;
use crate::slice_contents::Contents;
use crate::{AnonymousLayoutBox, Fragment};

/// The children of a [`Fragment`]. It is used like the `Vec<Fragment>` it
/// holds. Cloning one shares the list: the retained results of a layout and
/// the tree built from them have the same children until either is changed,
/// and only then is the changed list copied, one level deep.
#[derive(Clone)]
pub struct FragmentChildren(Arc<List>);

#[derive(Default)]
struct List {
    fragments: Vec<Fragment>,
    /// The [`Stage`]s that have gone over the list and everything below it,
    /// and would find nothing to change.
    settled: u8,
    /// Whether a fieldset's content box is among the fragments or below
    /// them: 0 until someone asks, then 1 for no and 2 for yes.
    fieldset_content: AtomicU8,
    /// What is in the fragments and below them, once someone has asked. Each
    /// piece of a box in columns asks for it.
    contents: OnceLock<Option<Contents>>,
    /// What few lists hold. None of it is changed by a [`Stage`].
    facts: Facts,
}

impl Clone for List {
    fn clone(&self) -> Self {
        Self {
            fragments: self.fragments.clone(),
            settled: self.settled,
            fieldset_content: AtomicU8::new(self.fieldset_content.load(Ordering::Relaxed)),
            contents: self.contents.clone(),
            facts: self.facts.clone(),
        }
    }
}

/// A stage of layout that gives every fragment a value that depends only on
/// the fragment, on those below it and on the document.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Stage {
    ScrollAreas = 1,
    Transforms = 2,
}

impl FragmentChildren {
    /// No children.
    pub fn new() -> Self {
        thread_local! {
            static EMPTY: Arc<List> = Arc::default();
        }
        Self(EMPTY.with(Arc::clone))
    }

    /// The list on its own, copied if it is shared.
    pub fn into_vec(self) -> Vec<Fragment> {
        Arc::unwrap_or_clone(self.0).fragments
    }

    // The overflow pass only changes transforms and scroll areas. As in
    // settle, leave its other facts intact. A shared list is read first.
    pub(crate) fn private_for_overflow(&mut self) -> Option<&mut [Fragment]> {
        let list = Arc::get_mut(&mut self.0)?;
        list.contents = OnceLock::new();
        list.settled = 0;
        Some(&mut list.fragments)
    }

    /// Whether both are the same list, not only equal ones.
    pub fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Whether a fieldset's content box is among the children or below them.
    pub(crate) fn contain_fieldset_content(&self) -> bool {
        let found = &self.0.fieldset_content;
        match found.load(Ordering::Relaxed) {
            0 => {
                let contained = self.iter().any(|child| {
                    matches!(
                        child.anonymous_layout_box,
                        Some(AnonymousLayoutBox::FieldsetContent { .. })
                    ) || child.children.contain_fieldset_content()
                });
                found.store(1 + u8::from(contained), Ordering::Relaxed);
                contained
            }
            known => known == 2,
        }
    }

    pub(crate) fn facts(&self) -> &Facts {
        &self.0.facts
    }

    /// What is in the children together, or none without children.
    pub(crate) fn contents(&self) -> Option<Contents> {
        *self.0.contents.get_or_init(|| {
            self.iter()
                .map(|child| Contents::of(child).moved_by(child.offset.top))
                .reduce(Contents::and)
        })
    }

    /// Like `retain`, but leaves a shared list alone if all stay in it, and
    /// does not copy what goes.
    pub(crate) fn keep(&mut self, stays: impl Fn(&Fragment) -> bool) {
        if !self.iter().all(&stays) {
            *self = self.iter().filter(|child| stays(child)).cloned().collect();
        }
    }

    /// Lets `stage` go over the children. With `keeps` it leaves out a list
    /// it has been over since the last change in it, and notes that for this
    /// one. A caller sets `keeps` only where the document gives each node
    /// the styles it had then.
    pub(crate) fn settle(
        &mut self,
        stage: Stage,
        keeps: bool,
        mut each: impl FnMut(&mut Fragment),
    ) {
        let stage = stage as u8;
        if self.is_empty() || keeps && self.0.settled & stage != 0 {
            return;
        }
        // The stages change different fields, and none reads what a later
        // one sets.
        let list = Arc::make_mut(&mut self.0);
        list.contents = OnceLock::new();
        list.fragments.iter_mut().for_each(&mut each);
        if keeps {
            list.settled |= stage;
        } else {
            list.settled = 0;
        }
    }
}

impl Default for FragmentChildren {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FragmentChildren {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fragments.fmt(f)
    }
}

impl Deref for FragmentChildren {
    type Target = Vec<Fragment>;

    #[inline]
    fn deref(&self) -> &Vec<Fragment> {
        &self.0.fragments
    }
}

impl DerefMut for FragmentChildren {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vec<Fragment> {
        let list = Arc::make_mut(&mut self.0);
        list.settled = 0;
        *list.fieldset_content.get_mut() = 0;
        list.contents = OnceLock::new();
        list.facts.forget();
        &mut list.fragments
    }
}

impl From<Vec<Fragment>> for FragmentChildren {
    fn from(children: Vec<Fragment>) -> Self {
        // Reuse the same list as new() for empty collections. A
        // caller that reserved space keeps the supplied buffer.
        if children.capacity() == 0 {
            return Self::new();
        }
        Self(Arc::new(List {
            fragments: children,
            ..List::default()
        }))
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

#[test]
fn collecting_no_children_keeps_the_shared_empty_list() {
    let mut a: FragmentChildren = std::iter::empty().collect();
    let b = FragmentChildren::new();
    assert!(a.shares_with(&b));
    let spare = FragmentChildren::from(Vec::with_capacity(8));
    assert!(spare.capacity() >= 8);
    assert!(!spare.shares_with(&b));
    a.push(Fragment::new_box(
        div_dom::NodeId::NONE,
        div_geometry::PhysicalSize::zero(),
    ));
    assert!(b.is_empty());
    assert!(!a.shares_with(&b));
}
