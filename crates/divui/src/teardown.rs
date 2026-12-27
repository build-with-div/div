//! Ending a window's document, and the views a scope built but nobody
//! mounted.
//!
//! A document owns its listeners and other callbacks, and a callback may own
//! an [`Element`](crate::Element) or a [`Document`], which keeps the document
//! alive: a cycle that reference counting does not free. A page in a browser
//! ends as a whole when its window closes, so an [`App`](crate::App) ends the
//! document it made in the same way.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use div_engine::NodeHandle;

use crate::document::DocumentInner;
use crate::region::Region;
use crate::runtime::{self, FirstPanic, ScopeId};
use crate::view_traversal::Root;
use crate::{Document, ViewNode};

/// What [`Lifetimes::detached`] holds before dead nodes are looked for.
const FIRST_PRUNE: usize = 64;

/// What a document keeps to end things in time.
#[derive(Default)]
pub(crate) struct Lifetimes {
    /// The scopes of components built with no current scope, for example in a
    /// listener. Nothing else disposes them.
    components: RefCell<Vec<ScopeId>>,
    /// The elements the app took out with [`Element::detach`] to use again,
    /// which their scope then leaves alone.
    ///
    /// [`Element::detach`]: crate::Element::detach
    detached: RefCell<Detached>,
}

#[derive(Default)]
struct Detached {
    nodes: HashSet<NodeHandle>,
    prune_at: usize,
}

impl Document {
    /// End the document: its effects, its callbacks and the content of its
    /// `body`. No event tells the page. The app's handles to it stay valid,
    /// on an empty document.
    ///
    /// Everything runs, also when something the app wrote panics while it is
    /// dropped; the first panic continues at the end.
    pub(crate) fn tear_down(&self) {
        let inner = &self.inner;
        let mut panics = FirstPanic::default();
        for scope in inner.lifetimes.components.take() {
            panics.run(|| runtime::dispose(scope));
        }
        panics.run(|| runtime::free_document_effects(inner));

        // Taken out first and dropped after the borrow: a capture's `Drop`
        // may use the document.
        let listeners = take(&inner.listeners);
        panics.run(|| runtime::drop_unowned(listeners));
        let queries = with(&inner.media_query_listeners, |all| all.take_listeners());
        panics.run(|| runtime::drop_unowned(queries));
        let frames = with(&inner.animation_frames, |all| all.take_callbacks());
        panics.run(|| runtime::drop_unowned(frames));
        let handlers = with(&inner.error_handlers, |all| all.take_handlers());
        panics.run(|| runtime::drop_unowned(handlers));
        let resets = self.take_reset_callbacks();
        panics.run(|| runtime::drop_unowned(resets));
        let error_view = take(&inner.error_view);
        panics.run(|| runtime::drop_unowned(error_view));
        let provider = take(&inner.resource_provider);
        panics.run(|| runtime::drop_unowned(provider));
        // A popup holds the page it is over.
        let popups = inner.native_popups.take_open();
        panics.run(|| runtime::drop_unowned(popups));

        panics.run(|| {
            let _ = self.body().remove_all_children();
        });
        panics.resume();
    }

    /// Dispose `scope`, of a component built with no current scope, when the
    /// document ends.
    pub(crate) fn end_with_document(&self, scope: ScopeId) {
        self.inner.lifetimes.components.borrow_mut().push(scope);
    }

    /// The app detached `node` to use it again.
    pub(crate) fn note_detached(&self, node: NodeHandle) {
        let mut detached = self.inner.lifetimes.detached.borrow_mut();
        if detached.nodes.len() >= detached.prune_at.max(FIRST_PRUNE) {
            detached
                .nodes
                .retain(|node| self.target_is_live(*node).unwrap_or(true));
            detached.prune_at = detached.nodes.len() * 2;
        }
        detached.nodes.insert(node);
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn detached_elements(&self) -> usize {
        self.inner.lifetimes.detached.borrow().nodes.len()
    }

    #[cfg(feature = "testing")]
    pub(crate) fn component_scopes(&self) -> usize {
        self.inner.lifetimes.components.borrow().len()
    }
}

fn with<T, R>(cell: &RefCell<T>, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    cell.try_borrow_mut().ok().map(|mut value| f(&mut value))
}

fn take<T: Default>(cell: &RefCell<T>) -> Option<T> {
    with(cell, std::mem::take)
}

/// A view that a scope built. When the scope goes, the view goes too, unless
/// it was mounted: then it belongs to its parent.
pub(crate) enum BuiltView {
    Node(Weak<DocumentInner>, NodeHandle),
    Region(Region),
}

impl BuiltView {
    /// Remove and destroy the view if it has no parent. A view that is gone
    /// is left alone, and so is an element the app has detached to use again.
    pub(crate) fn remove_unless_mounted(self) {
        let (document, node) = match self {
            Self::Node(document, node) => (document, node),
            Self::Region(region) => return region.remove_unless_mounted(),
        };
        let Some(inner) = document.upgrade() else {
            return;
        };
        let document = Document { inner };
        let alone = document.with_engine(|engine| matches!(engine.parent(node), Ok(None)));
        let lifetimes = &document.inner.lifetimes;
        if alone.unwrap_or(false) && !lifetimes.detached.borrow().nodes.contains(&node) {
            let _ = document.remove_node(node);
        }
    }
}

/// Give the top-level elements of a view that `view!` built to the current
/// scope, if there is one. `view!` calls this. A region belongs to the scope
/// it was made in, and dynamic text removes itself.
#[doc(hidden)]
pub fn __built(view: ViewNode) -> ViewNode {
    let own = |element: &crate::Element| {
        let document = Rc::downgrade(&element.document.inner);
        runtime::own_view(|| BuiltView::Node(document, element.handle));
    };
    match &view {
        ViewNode::Element(element) => own(element),
        ViewNode::Fragment(_) => {
            for root in crate::view_traversal::roots(&view) {
                if let Root::Element(element) = root {
                    own(element);
                }
            }
        }
        _ => {}
    }
    view
}

#[cfg(test)]
#[path = "teardown_tests.rs"]
mod tests;
