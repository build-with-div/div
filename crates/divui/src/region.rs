//! Content that changes, straight among the other children of its parent.
//!
//! [`Show`](crate::renderer::Show), [`For`](crate::renderer::For),
//! [`DynChild`](crate::renderer::DynChild), `ErrorBoundary` and `PresenceFor`
//! put no element around what they show, so `ul > li`, `:first-child` and
//! `li + li` match as if the rows were written there. A region is the place
//! of such content: it knows the nodes it shows, and an empty text node
//! behind them keeps the place when there are none. An empty text node has
//! no box, and no selector counts it
//! (`tests/fidelity/fixtures/list-rows-v1`).
//!
//! A region is made and filled before its parent exists, as every view is.
//! Until it is mounted its nodes have no parent.

use crate::document::{Document, DocumentInner};
use crate::element::Element;
use crate::runtime::{end_content, ScopeId};
use crate::teardown::BuiltView;
use crate::view_node::ViewNode;
use div_engine::NodeHandle;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::{Rc, Weak};

/// The place of changing content: what `Show`, `For` and their kind return
/// in [`ViewNode::Region`].
#[derive(Clone)]
pub struct Region(Rc<Inner>);

/// What to do with each top-level element a region shows, now and later.
pub(crate) type EachElement = Rc<dyn Fn(&Element)>;

struct Inner {
    document: Weak<DocumentInner>,
    /// The empty text node behind the content.
    end: NodeHandle,
    /// What is shown, in order: one content, or one for each row.
    contents: RefCell<Vec<Rc<Content>>>,
    each: RefCell<Vec<EachElement>>,
}

/// A node and the sibling it goes before.
type Place = (NodeHandle, Option<NodeHandle>);

/// The nodes of one view that was built for a region.
#[derive(Default)]
pub(crate) struct Content(Vec<Part>);

enum Part {
    Element(NodeHandle),
    Text(NodeHandle),
    Region(Region),
}

impl Content {
    /// Create the nodes of `view` that do not exist yet, with no parent.
    pub(crate) fn new(document: &Document, view: ViewNode) -> Self {
        let mut parts = Vec::new();
        crate::view_traversal::for_each_leaf(view, |leaf| {
            let part = match leaf {
                ViewNode::Element(element) => {
                    assert!(
                        Rc::ptr_eq(&document.inner, &element.document.inner),
                        "mount element: it belongs to another document"
                    );
                    document
                        .validate_document_root_move(element.handle)
                        .expect("mount element");
                    Part::Element(element.handle)
                }
                ViewNode::Text(text) => {
                    let node = document.create_text_node(&text).expect("mount text");
                    Part::Text(node.handle)
                }
                ViewNode::TextNode(node) => Part::Text(node.handle),
                ViewNode::Region(region) => Part::Region(region),
                ViewNode::MountFn(mount) => {
                    // It wants a parent: lend it one, and take what it made.
                    let stage = Element::create(document, "div").expect("mount action");
                    mount(&stage);
                    for node in stage.child_nodes().expect("mount action") {
                        node.detach().expect("mount action");
                        parts.push(match node {
                            crate::Node::Element(element) => Part::Element(element.handle),
                            crate::Node::Text(text) => Part::Text(text.handle),
                        });
                    }
                    stage.remove().expect("mount action");
                    return;
                }
                ViewNode::Fragment(_) | ViewNode::Empty => return,
            };
            parts.push(part);
        });
        Self(parts)
    }

    /// The nodes that still exist, in order.
    pub(crate) fn nodes(&self, document: &Document) -> Vec<NodeHandle> {
        let mut nodes = Vec::with_capacity(self.0.len());
        self.collect(&mut nodes);
        retain_existing(document, &mut nodes);
        nodes
    }

    /// Every node, also one that is gone.
    pub(crate) fn collect(&self, nodes: &mut Vec<NodeHandle>) {
        for part in &self.0 {
            match part {
                Part::Element(node) | Part::Text(node) => nodes.push(*node),
                Part::Region(region) => region.collect(nodes),
            }
        }
    }

    /// Put the nodes behind the children of `parent`.
    pub(crate) fn append_to(&self, parent: &Element) -> Result<(), crate::Error> {
        let nodes = self.nodes(&parent.document);
        let places: Vec<Place> = nodes.into_iter().map(|node| (node, None)).collect();
        parent.document.place_nodes(parent.handle, &places)
    }

    /// Whether the view had nodes and none of them exists any more.
    pub(crate) fn is_gone(&self, document: &Document) -> bool {
        !self.0.is_empty() && self.nodes(document).is_empty()
    }

    fn for_each_element(&self, document: &Document, each: &EachElement) {
        for part in &self.0 {
            match part {
                Part::Element(node) => each(&Element::from_handle(document.clone(), *node)),
                Part::Text(_) => {}
                Part::Region(region) => region.for_each_element(each.clone()),
            }
        }
    }
}

fn exists(document: &Document, node: NodeHandle) -> bool {
    document
        .with_engine(|engine| engine.parent(node).is_ok())
        .unwrap_or(false)
}

fn retain_existing(document: &Document, nodes: &mut Vec<NodeHandle>) {
    nodes.retain(|node| exists(document, *node));
}

impl Region {
    pub(crate) fn new(document: &Document) -> Self {
        let end = document.create_text_node("").expect("mark a region");
        let region = Self(Rc::new(Inner {
            document: Rc::downgrade(&document.inner),
            end: end.handle,
            contents: RefCell::default(),
            each: RefCell::default(),
        }));
        crate::runtime::own_view(|| BuiltView::Region(region.clone()));
        region
    }

    /// Remove and destroy the region and what it shows if it has no parent:
    /// the scope it was made in ends and nobody mounted it.
    pub(crate) fn remove_unless_mounted(&self) {
        let Some(document) = self.document() else {
            return;
        };
        if self.parent(&document).is_none() {
            let mut nodes = Vec::new();
            self.collect(&mut nodes);
            self.0.contents.take();
            retain_existing(&document, &mut nodes);
            let _ = document.remove_nodes(&nodes);
        }
    }

    /// The document, while the region is still in it.
    pub(crate) fn document(&self) -> Option<Document> {
        let inner = self.0.document.upgrade()?;
        let document = Document { inner };
        exists(&document, self.0.end).then_some(document)
    }

    /// The node the content is in, or `None` before it is mounted.
    pub(crate) fn parent(&self, document: &Document) -> Option<NodeHandle> {
        document
            .with_engine(|engine| engine.parent(self.0.end).ok().flatten())
            .ok()
            .flatten()
    }

    fn collect(&self, nodes: &mut Vec<NodeHandle>) {
        for content in self.0.contents.borrow().iter() {
            content.collect(nodes);
        }
        nodes.push(self.0.end);
    }

    /// Run `each` for every top-level element the region shows, and for
    /// those it will show.
    pub(crate) fn for_each_element(&self, each: EachElement) {
        if let Some(document) = self.document() {
            let contents = self.0.contents.borrow().clone();
            for content in contents {
                content.for_each_element(&document, &each);
            }
        }
        self.0.each.borrow_mut().push(each);
    }

    /// Take `content` up behind what is shown. [`Self::arrange`] then gives
    /// its nodes their place.
    pub(crate) fn add(&self, document: &Document, content: Rc<Content>) {
        let each = self.0.each.borrow().clone();
        for each in &each {
            content.for_each_element(document, each);
        }
        self.0.contents.borrow_mut().push(content);
    }

    /// Show `content`, and nothing else.
    pub(crate) fn show(&self, content: Content) {
        self.clear();
        let content = Rc::new(content);
        let Some(document) = self.document() else {
            // The region left while its content was built.
            if let Some(inner) = self.0.document.upgrade() {
                remove(&Document { inner }, &[content]).expect("drop content");
            }
            return;
        };
        self.add(&document, content.clone());
        self.arrange(&document, vec![(content, false)])
            .expect("show content");
    }

    /// End what is shown and the `scope` it was built in. The scope's signals
    /// still work in the last events of the elements that leave: a field that
    /// has the focus gets `change`, `blur` and `focusout`.
    ///
    /// Whoever owns the scope of a region's content ends both here. `For`
    /// removes its rows first and disposes their scopes afterwards, which
    /// keeps the same promise.
    pub(crate) fn end(&self, scope: Option<ScopeId>) {
        let contents = self.0.contents.borrow().clone();
        end_content(scope, || self.blur(&contents), || self.clear());
    }

    /// [`Self::end`] for one of several contents.
    pub(crate) fn end_one(&self, scope: ScopeId, content: Rc<Content>) {
        let contents = [content];
        end_content(
            Some(scope),
            || self.blur(&contents),
            || {
                if let Some(document) = self.document() {
                    self.remove(&document, &contents);
                }
            },
        );
    }

    /// Take the focus out of `contents`, with its events.
    fn blur(&self, contents: &[Rc<Content>]) {
        if let Some(document) = self.document() {
            document
                .blur_nodes(&nodes_of(&document, contents))
                .expect("take the focus out of leaving content");
        }
    }

    /// Remove and destroy what is shown.
    pub(crate) fn clear(&self) {
        let contents = self.0.contents.take();
        if let Some(document) = self.document() {
            remove(&document, &contents).expect("clear prior content");
        }
    }

    /// Remove and destroy some of the contents.
    pub(crate) fn remove(&self, document: &Document, gone: &[Rc<Content>]) {
        let which: HashSet<_> = gone.iter().map(Rc::as_ptr).collect();
        self.0
            .contents
            .borrow_mut()
            .retain(|shown| !which.contains(&Rc::as_ptr(shown)));
        remove(document, gone).expect("remove content");
    }

    /// Show `contents` in this order. One that is marked is known to be in
    /// place relative to the other marked ones, so its nodes stay, and with
    /// them the selection inside; the nodes of the others move there, which
    /// keeps focus, scroll offsets and animations.
    pub(crate) fn arrange(
        &self,
        document: &Document,
        contents: Vec<(Rc<Content>, bool)>,
    ) -> Result<(), crate::Error> {
        match self.plan(document, contents)? {
            Some((parent, places)) => document.place_nodes(parent, &places),
            None => Ok(()),
        }
    }

    /// [`Self::arrange`] while a panic unwinds: it runs no code of the app
    /// and does not panic.
    pub(crate) fn arrange_unwinding(&self, contents: Vec<(Rc<Content>, bool)>) {
        let Some(document) = self.document() else {
            return;
        };
        if let Ok(Some((parent, places))) = self.plan(&document, contents) {
            // The panic under way is what gets reported.
            let _ = document.with_engine_mut(|engine| engine.place_children(parent, &places));
        }
    }

    /// Take over the order, and list the nodes to place in the parent, the
    /// last first.
    fn plan(
        &self,
        document: &Document,
        contents: Vec<(Rc<Content>, bool)>,
    ) -> Result<Option<(NodeHandle, Vec<Place>)>, crate::Error> {
        let plan = self.parent(document).map(|parent| {
            let mut places = Vec::new();
            let mut next = self.0.end;
            for (content, stays) in contents.iter().rev() {
                for node in content.nodes(document).into_iter().rev() {
                    let in_place = *stays
                        && document.with_engine(|engine| engine.parent(node))?? == Some(parent);
                    if !in_place {
                        places.push((node, Some(next)));
                    }
                    next = node;
                }
            }
            Ok::<_, crate::Error>((parent, places))
        });
        let shown = contents.into_iter().map(|(content, _)| content).collect();
        self.0.contents.replace(shown);
        plan.transpose()
    }
}

fn nodes_of(document: &Document, contents: &[Rc<Content>]) -> Vec<NodeHandle> {
    contents
        .iter()
        .flat_map(|content| content.nodes(document))
        .collect()
}

fn remove(document: &Document, contents: &[Rc<Content>]) -> Result<(), crate::Error> {
    document.remove_nodes(&nodes_of(document, contents))
}
