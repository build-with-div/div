//! The places where a page ends early, so that the lower padding of a box
//! stays with what is above it.
//!
//! A box finds such a place when it has been fitted, and is then fitted again.
//! What the boxes in it found stays known, for the same place in the flow, so
//! that they are not fitted again and again for each box around them.

use std::collections::BTreeMap;

use div_geometry::LayoutUnit;

/// The index of each box on the way to a box, among its parent's children.
pub(super) type Path = Vec<usize>;

#[derive(Default)]
pub(super) struct Wanted {
    /// The boxes that start a page, and for whom: how deep the box is that
    /// asked for it, and where it started in the flow.
    places: BTreeMap<Path, Vec<(usize, LayoutUnit)>>,
    /// Where the boxes start that are being fitted, from the root on.
    starts: Vec<LayoutUnit>,
}

impl Wanted {
    /// The box at `path` is fitted from `top` on.
    pub(super) fn start(&mut self, path: &[usize], top: LayoutUnit) {
        self.starts.truncate(path.len());
        self.starts.push(top);
    }

    /// Whether one of the `depth` outermost boxes that are being fitted asked.
    fn is_asked(&self, owners: &[(usize, LayoutUnit)], depth: usize) -> bool {
        owners
            .iter()
            .any(|&(owner, top)| owner < depth && self.starts.get(owner) == Some(&top))
    }

    /// Whether the box at `path` starts a page.
    pub(super) fn has(&self, path: &[usize]) -> bool {
        let owners = self.places.get(path);
        owners.is_some_and(|owners| self.is_asked(owners, path.len()))
    }

    /// Whether the box at `path` or one in it starts a page for a box around
    /// it.
    pub(super) fn is_in(&self, path: &[usize]) -> bool {
        if self.places.is_empty() {
            return false;
        }
        self.places
            .range(path.to_vec()..)
            .take_while(|(place, _)| place.starts_with(path))
            .any(|(_, owners)| self.is_asked(owners, path.len()))
    }

    /// Let the box at `place` start a page, for the box at `path`. Returns
    /// whether it did not before.
    pub(super) fn add(&mut self, path: &[usize], place: Path) -> bool {
        let owners = self.places.get(&place);
        if owners.is_some_and(|owners| self.is_asked(owners, path.len() + 1)) {
            return false;
        }
        let owner = (path.len(), self.starts[path.len()]);
        self.places.entry(place).or_default().push(owner);
        true
    }
}
