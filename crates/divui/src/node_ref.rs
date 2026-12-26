//! `ref={..}` in `view!`: reach an element the view made.

use crate::element::{Element, WeakElement};
use crate::{create_signal, Signal};

/// Names an element of a view, so that other code can reach it.
///
/// ```
/// use div::prelude::*;
///
/// # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
/// # app.mount(|| {
/// let field = create_node_ref();
/// view! {
///     <input ref={field} />
///     <button on:click={move |_| field.get().unwrap().focus().unwrap()}>"Edit"</button>
/// }
/// # }).unwrap();
/// ```
///
/// It is `Copy`, like a signal, and does not keep the element alive.
#[derive(Clone, Copy, Debug)]
pub struct NodeRef(Signal<Option<WeakElement>>);

impl NodeRef {
    /// A reference that names no element yet. The current scope owns it.
    pub fn new() -> Self {
        Self(create_signal(None))
    }

    /// The element, or `None` before the view made it and after it is gone.
    /// An effect that reads it runs again when the view sets it. That is
    /// when the element and its children exist, which is before they are in
    /// the document.
    pub fn get(&self) -> Option<Element> {
        self.0.get().and_then(|element| element.upgrade())
    }

    /// Make this name `element`.
    pub fn set(&self, element: &Element) {
        self.0.set(Some(element.downgrade()));
    }
}

impl Default for NodeRef {
    fn default() -> Self {
        Self::new()
    }
}

/// A [`NodeRef`] that names no element yet, as [`NodeRef::new`].
pub fn create_node_ref() -> NodeRef {
    NodeRef::new()
}

/// What `ref={..}` takes: a [`NodeRef`], or a closure called with the
/// element.
#[diagnostic::on_unimplemented(
    message = "`ref={{..}}` takes a `NodeRef` or a closure `|element: &Element| ..`",
    label = "not a `NodeRef`"
)]
pub trait ElementRef {
    /// Bind this ref target to the element created by the view.
    fn set_element(self, element: &Element);
}

impl ElementRef for NodeRef {
    fn set_element(self, element: &Element) {
        self.set(element);
    }
}

impl<F: FnOnce(&Element)> ElementRef for F {
    fn set_element(self, element: &Element) {
        self(element);
    }
}

/// For `view!`: a closure written in place, whose parameter type is then
/// known.
#[doc(hidden)]
pub fn __call_ref(element: &Element, callback: impl FnOnce(&Element)) {
    callback(element);
}

/// For `view!`: `ref=` on a component names the element it returns.
#[doc(hidden)]
pub fn __forward_ref(
    view: crate::ViewNode,
    component: &str,
    reference: impl ElementRef,
) -> crate::ViewNode {
    match &view {
        crate::ViewNode::Element(element) => reference.set_element(element),
        _ => panic!(
            "`<{component} ref=..>`: `{component}` does not return a single element; put its \
             content in one element, or give it a prop for the `NodeRef`"
        ),
    }
    view
}
