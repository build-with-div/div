//! View node types and the [`IntoView`] trait.
//!
//! These types form the intermediate representation between the `view!`
//! macro output and the live DOM.

use crate::element::Element;
use crate::region::Region;
use crate::text_node::TextNode;
use crate::view_traversal::Root;

/// A renderable node in the UI tree.
///
/// `view!` makes its elements at once. A view that is not mounted by the time
/// the scope that built it ends is removed with that scope. Built with no
/// current scope, as in an event listener, it stays until its document goes:
/// mount it, or remove it with [`Element::remove`].
pub enum ViewNode {
    /// A DOM element (possibly with children already appended).
    Element(Element),
    /// A static text string.
    Text(String),
    /// Multiple sibling nodes.
    Fragment(Vec<ViewNode>),
    /// A text node, for text that changes.
    TextNode(TextNode),
    /// Content that changes, as `Show` and `For` return it: its nodes sit
    /// straight in the parent, with an empty text node behind them.
    Region(Region),
    /// Nothing — used for conditional rendering.
    Empty,
    /// Deferred mount action — a closure that runs with the parent element
    /// during [`mount_view`]. Inside changing content the parent is a
    /// temporary one, whose children then go to their place.
    MountFn(Box<dyn FnOnce(&Element)>),
}

/// Trait for anything that can be converted into a [`ViewNode`].
pub trait IntoView {
    /// Convert this value into a renderable view node.
    fn into_view(self) -> ViewNode;
}

impl IntoView for ViewNode {
    fn into_view(self) -> ViewNode {
        self
    }
}

impl IntoView for &str {
    fn into_view(self) -> ViewNode {
        ViewNode::Text(self.to_string())
    }
}

impl IntoView for String {
    fn into_view(self) -> ViewNode {
        ViewNode::Text(self)
    }
}

impl IntoView for Element {
    fn into_view(self) -> ViewNode {
        ViewNode::Element(self)
    }
}

impl IntoView for TextNode {
    fn into_view(self) -> ViewNode {
        ViewNode::TextNode(self)
    }
}

impl<T: IntoView> IntoView for Vec<T> {
    fn into_view(self) -> ViewNode {
        ViewNode::Fragment(self.into_iter().map(IntoView::into_view).collect())
    }
}

impl<T: IntoView> IntoView for Option<T> {
    fn into_view(self) -> ViewNode {
        match self {
            Some(v) => v.into_view(),
            None => ViewNode::Empty,
        }
    }
}

/// Run a component in a reactive scope of its own, nested in the current
/// scope. `view!` calls every component through this, so the effects,
/// cleanups and context values the component creates belong to it, and
/// are disposed with the scope that rendered it. Children it builds with
/// [`Children::build`](crate::Children::build) are built in this scope, so
/// they see what it provides. A component rendered with no
/// current scope gets a root scope, so `provide_context` works in any
/// component body; that scope ends when the window closes.
#[doc(hidden)]
pub fn __component<V>(component: impl FnOnce() -> V) -> V {
    let mut view = None;
    let has_owner = crate::runtime::current_scope().is_some();
    let scope = crate::scope::create_scope(|| view = Some(component()));
    if !has_owner {
        if let Some(inner) = crate::context::current_document_weak().and_then(|it| it.upgrade()) {
            crate::Document { inner }.end_with_document(scope);
        }
    }
    view.expect("the component ran")
}

/// Attach an `on:` listener written on a component to the view it returned.
///
/// `view!` calls this for `<Component on:event=handler>`. The listener goes
/// on the component's root element, or on each top-level element of a
/// fragment, so events from inside the component bubble to it as they do to
/// a listener on that element. Of `Show`, `For` and other changing content
/// each top-level element gets it when it is shown; text there has no
/// element, so a click on it goes only to the parent. A view with no element
/// to receive it (only text, nothing, or dynamic text) panics naming the
/// component, rather than dropping the listener.
#[doc(hidden)]
pub fn __forward_listener(
    view: ViewNode,
    component: &str,
    event_type: &str,
    options: crate::ListenerOptions,
    handler: impl Fn(&crate::Event) + 'static,
) -> ViewNode {
    let roots = crate::view_traversal::roots(&view);
    assert!(
        !roots.is_empty(),
        "`<{component} on:{event_type}>`: `{component}` returns no element to \
         attach the listener to; give it a handler prop instead"
    );
    // Bound here: a region adds it to later elements from a scope of its own.
    let document = crate::context::current_document();
    let callback = crate::error_boundary::bind_listener(&document, std::rc::Rc::new(handler));
    let event_type = event_type.to_owned();
    let listen: crate::region::EachElement = std::rc::Rc::new(move |element: &Element| {
        element
            .document
            .add_bound_listener(element.handle, &event_type, options, callback.clone())
            .expect("forward a component listener");
    });
    for root in roots {
        match root {
            Root::Element(element) => listen(element),
            Root::Region(region) => region.for_each_element(listen.clone()),
        }
    }
    view
}

/// Mount a [`ViewNode`] as a child of `parent`.
///
/// Elements are appended and then "forgotten" (ownership transfers to the
/// DOM tree). Text nodes are appended as proper DOM `Text` nodes.
pub fn mount_view(parent: &Element, view: ViewNode) {
    crate::view_traversal::mount(parent, view);
}
