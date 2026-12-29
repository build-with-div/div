//! Nodes: elements and text, walked and edited alike.
//!
//! A [`Node`] is an [`Element`] or a [`TextNode`], as the DOM's `Node` is.
//! Element's own [`first_child`](Element::first_child) and
//! [`next_sibling`](Element::next_sibling) skip text; the methods here see
//! every child.
//!
//! ```
//! use div::prelude::*;
//!
//! let document = Document::new(200, 100)?;
//! let line = Element::create(&document, "p")?;
//! document.body().append_child(&line)?;
//! let bold = Element::create(&document, "b")?;
//! line.append_text_node("one two")?;
//! line.append_node(&bold)?;
//!
//! // Put a text node before the first child, itself text.
//! let start = document.create_text_node("start ")?;
//! line.insert_node_before(&start, line.first_child_node()?.as_ref())?;
//!
//! let kinds: Vec<_> = line
//!     .child_nodes()?
//!     .iter()
//!     .map(|node| node.node_name())
//!     .collect::<Result<_, _>>()?;
//! assert_eq!(kinds, ["#text", "#text", "B"]);
//! # Ok::<(), Error>(())
//! ```
//!
//! # Errors
//!
//! Edits check their operands as the DOM Standard's pre-insertion, replace,
//! pre-remove and pre-move validity do, in its order, and change nothing when
//! a check fails. The DOM's `HierarchyRequestError` is
//! [`EngineError::Cycle`] for a node that would contain itself and
//! [`EngineError::Hierarchy`] otherwise; its `NotFoundError` is
//! [`EngineError::InvalidSibling`]. A node of another document is refused
//! with [`EngineError::WrongDocument`], where the DOM would adopt it, and the
//! document's `html` and `body` stay in place
//! ([`EngineError::RootRemoval`]).

use crate::document::Document;
use crate::element::Element;
use crate::style::Error;
use crate::text_node::TextNode;
use div_dom::ElementTag;
use div_engine::{Engine, EngineError, NodeHandle};
use std::rc::Rc;

/// The kind of a [`Node`]. Its discriminant is the DOM's `Node.nodeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum NodeType {
    /// `Node.ELEMENT_NODE`.
    Element = 1,
    /// `Node.TEXT_NODE`.
    Text = 3,
}

/// An element or a text node.
///
/// Like the handles it holds, a `Node` does not own the node: the document
/// does, until [`Node::remove`].
#[derive(Debug, Clone)]
pub enum Node {
    /// An element.
    Element(Element),
    /// A text node.
    Text(TextNode),
}

impl From<Element> for Node {
    fn from(element: Element) -> Self {
        Self::Element(element)
    }
}

impl From<TextNode> for Node {
    fn from(text: TextNode) -> Self {
        Self::Text(text)
    }
}

impl From<&Element> for Node {
    fn from(element: &Element) -> Self {
        Self::Element(element.clone())
    }
}

impl From<&TextNode> for Node {
    fn from(text: &TextNode) -> Self {
        Self::Text(text.clone())
    }
}

impl From<&Node> for Node {
    fn from(node: &Node) -> Self {
        node.clone()
    }
}

/// One of the engine's constant-time links from a node to another.
type Link = fn(&Engine, NodeHandle) -> Result<Option<NodeHandle>, EngineError>;

impl Node {
    pub(crate) fn document(&self) -> &Document {
        match self {
            Self::Element(element) => &element.document,
            Self::Text(text) => &text.document,
        }
    }

    pub(crate) fn handle(&self) -> NodeHandle {
        match self {
            Self::Element(element) => element.handle,
            Self::Text(text) => text.handle,
        }
    }

    pub(crate) fn from_handle(
        document: &Document,
        engine: &Engine,
        handle: NodeHandle,
    ) -> Result<Self, Error> {
        let document = document.clone();
        Ok(if engine.element_tag(handle)? == ElementTag::Text {
            Self::Text(TextNode::from_handle(document, handle))
        } else {
            Self::Element(Element::from_handle(document, handle))
        })
    }

    fn follow(&self, link: Link) -> Result<Option<Node>, Error> {
        follow(self.document(), self.handle(), link)
    }

    /// Whether this is an element or text (DOM `Node.nodeType`).
    pub fn node_type(&self) -> NodeType {
        match self {
            Self::Element(_) => NodeType::Element,
            Self::Text(_) => NodeType::Text,
        }
    }

    /// The node's name (DOM `Node.nodeName`): `#text` for text, and an
    /// element's [own](Element::node_name) otherwise.
    pub fn node_name(&self) -> Result<String, Error> {
        match self {
            Self::Element(element) => element.node_name(),
            Self::Text(text) => {
                text.document
                    .with_engine(|engine| engine.element_tag(text.handle))??;
                Ok("#text".to_owned())
            }
        }
    }

    /// The element, when this node is one.
    pub fn as_element(&self) -> Option<&Element> {
        match self {
            Self::Element(element) => Some(element),
            Self::Text(_) => None,
        }
    }

    /// The text node, when this node is one.
    pub fn as_text(&self) -> Option<&TextNode> {
        match self {
            Self::Element(_) => None,
            Self::Text(text) => Some(text),
        }
    }

    /// The parent element (DOM `parentElement`): `None` for a detached node,
    /// and for `html`, whose parent is the document.
    pub fn parent(&self) -> Result<Option<Element>, Error> {
        match self {
            Self::Element(element) => element.parent(),
            Self::Text(text) => text.parent(),
        }
    }

    /// The first child, element or text. Text has none.
    pub fn first_child(&self) -> Result<Option<Node>, Error> {
        self.follow(Engine::first_child)
    }

    /// The last child, element or text. Text has none.
    pub fn last_child(&self) -> Result<Option<Node>, Error> {
        self.follow(Engine::last_child)
    }

    /// The node after this one under the same parent. Its cost does not
    /// depend on the number of siblings.
    pub fn next_sibling(&self) -> Result<Option<Node>, Error> {
        self.follow(Engine::next_sibling)
    }

    /// The node before this one under the same parent. Its cost does not
    /// depend on the number of siblings.
    pub fn previous_sibling(&self) -> Result<Option<Node>, Error> {
        self.follow(Engine::previous_sibling)
    }

    /// The children in order, elements and text. The list is a copy: later
    /// edits do not change it, where the DOM's `childNodes` is live.
    pub fn child_nodes(&self) -> Result<Vec<Node>, Error> {
        let document = self.document();
        document.with_engine(|engine| {
            engine
                .child_nodes(self.handle())?
                .into_iter()
                .map(|handle| Self::from_handle(document, engine, handle))
                .collect()
        })?
    }

    /// Whether `other` is this node or one of its descendants (DOM
    /// `Node.contains`). A node of another document is never contained.
    /// Detached trees answer the same way, and the query runs no layout.
    /// Either node being removed is a `StaleHandle` error.
    pub fn contains(&self, other: &Node) -> Result<bool, Error> {
        let handle = self.handle();
        if !self.shares_document(other)? {
            return Ok(false);
        }
        self.document().with_engine(|engine| {
            let mut node = Some(other.handle());
            while let Some(current) = node {
                if current == handle {
                    return Ok(true);
                }
                node = engine.parent(current)?;
            }
            Ok(false)
        })?
    }

    /// Whether both handles are for the same node (DOM `Node.isSameNode`).
    /// Either node being removed is a `StaleHandle` error.
    pub fn is_same_node(&self, other: &Node) -> Result<bool, Error> {
        Ok(self.shares_document(other)? && self.handle() == other.handle())
    }

    /// Whether two live nodes belong to one document.
    fn shares_document(&self, other: &Node) -> Result<bool, Error> {
        for node in [self, other] {
            node.document()
                .with_engine(|engine| engine.element_tag(node.handle()))??;
        }
        Ok(Rc::ptr_eq(
            &self.document().inner.engine,
            &other.document().inner.engine,
        ))
    }

    /// Whether the node is in the document (DOM `Node.isConnected`).
    pub fn is_connected(&self) -> Result<bool, Error> {
        Ok(self
            .document()
            .with_engine(|engine| engine.is_connected(self.handle()))??)
    }

    /// Take the node out of its parent and keep it, with its descendants,
    /// for a later insertion (DOM `ChildNode.remove`). A detached node stays
    /// as it is.
    pub fn detach(&self) -> Result<(), Error> {
        self.document().detach_node(self.handle())
    }

    /// Destroy the node and its descendants. Their handles become stale.
    /// The DOM has no equivalent; there a script's last reference frees them.
    pub fn remove(self) -> Result<(), Error> {
        self.document().remove_node(self.handle())
    }
}

fn follow(document: &Document, handle: NodeHandle, link: Link) -> Result<Option<Node>, Error> {
    document.with_engine(|engine| {
        link(engine, handle)?
            .map(|handle| Node::from_handle(document, engine, handle))
            .transpose()
    })?
}

/// The closest element from `start` on, itself included, along `link`.
pub(crate) fn element_along(
    document: &Document,
    start: Option<NodeHandle>,
    link: Link,
) -> Result<Option<Element>, Error> {
    let found = document.with_engine(|engine| {
        let mut node = start;
        while let Some(handle) = node {
            if engine.is_authored_element(handle)? {
                return Ok(Some(handle));
            }
            node = link(engine, handle)?;
        }
        Ok::<_, EngineError>(None)
    })??;
    Ok(found.map(|handle| Element::from_handle(document.clone(), handle)))
}

/// An element's children as nodes.
///
/// Edits check their operands as the DOM Standard does, and change nothing
/// when a check fails: [`EngineError::Cycle`] for a node that would contain
/// itself, [`EngineError::Hierarchy`] for a node that can't be there, and
/// [`EngineError::InvalidSibling`] for a sibling that is no child. A node of
/// another document is refused with [`EngineError::WrongDocument`].
impl Element {
    /// The children in order, elements and text. See [`Node::child_nodes`].
    pub fn child_nodes(&self) -> Result<Vec<Node>, Error> {
        Node::from(self).child_nodes()
    }

    /// The first child, element or text (DOM `Node.firstChild`).
    pub fn first_child_node(&self) -> Result<Option<Node>, Error> {
        follow(&self.document, self.handle, Engine::first_child)
    }

    /// The last child, element or text (DOM `Node.lastChild`).
    pub fn last_child_node(&self) -> Result<Option<Node>, Error> {
        follow(&self.document, self.handle, Engine::last_child)
    }

    /// The node after this element, element or text (DOM `Node.nextSibling`).
    pub fn next_sibling_node(&self) -> Result<Option<Node>, Error> {
        follow(&self.document, self.handle, Engine::next_sibling)
    }

    /// The node before this element, element or text (DOM
    /// `Node.previousSibling`).
    pub fn previous_sibling_node(&self) -> Result<Option<Node>, Error> {
        follow(&self.document, self.handle, Engine::previous_sibling)
    }

    /// The handles of an edit's operands, which must be of this document.
    fn operands(&self, node: &Node, child: Option<&Node>) -> Result<NodeHandle, Error> {
        for operand in [Some(node), child].into_iter().flatten() {
            if !Rc::ptr_eq(&self.document.inner, &operand.document().inner) {
                return Err(EngineError::WrongDocument.into());
            }
        }
        Ok(node.handle())
    }

    /// Insert `node` before `child`, one of this element's child nodes, or
    /// at the end for `None` (DOM `Node.insertBefore`).
    ///
    /// A node that already has a parent is removed from it first, even when
    /// its place does not change: focus inside it is lost, with `blur` and
    /// `focusout`, and scroll offsets inside it return to zero.
    /// [`Element::move_before`] keeps them.
    pub fn insert_node_before(
        &self,
        node: impl Into<Node>,
        child: Option<&Node>,
    ) -> Result<(), Error> {
        let node = self.operands(&node.into(), child)?;
        self.document
            .insert_node(self.handle, node, child.map(Node::handle))
    }

    /// Insert `node` after the last child (DOM `Node.appendChild`), as
    /// [`Element::insert_node_before`] with `None`.
    pub fn append_node(&self, node: impl Into<Node>) -> Result<(), Error> {
        self.insert_node_before(node, None)
    }

    /// Put `node` in the place of `child`, one of this element's child
    /// nodes (DOM `Node.replaceChild`). `child` is detached and can be
    /// inserted again; [`Node::remove`] destroys it.
    pub fn replace_child(&self, node: impl Into<Node>, child: &Node) -> Result<(), Error> {
        let node = self.operands(&node.into(), Some(child))?;
        self.document
            .replace_node(self.handle, node, child.handle())
    }

    /// Take `child`, one of this element's child nodes, out of the tree and
    /// keep it for a later insertion (DOM `Node.removeChild`).
    /// [`Element::remove_child`] destroys the child instead.
    pub fn detach_child(&self, child: &Node) -> Result<(), Error> {
        let handle = self.operands(child, None)?;
        let parent = self
            .document
            .with_engine(|engine| engine.parent(handle))??;
        if parent != Some(self.handle) {
            return Err(EngineError::InvalidSibling.into());
        }
        self.document.detach_node(handle)
    }

    /// Move `node` before `child`, one of this element's child nodes, or to
    /// the end for `None`, and keep its state (DOM `ParentNode.moveBefore`).
    ///
    /// Focus, scroll offsets, running animations and an open modal dialog
    /// inside `node` stay as they are, and no focus event is sent. A focused
    /// element moved to a place where it cannot have focus loses it at the
    /// next frame. Both this element and `node` must be in the document, or
    /// both in the same detached tree; otherwise the move is refused with
    /// [`EngineError::Hierarchy`].
    pub fn move_before(&self, node: impl Into<Node>, child: Option<&Node>) -> Result<(), Error> {
        let node = self.operands(&node.into(), child)?;
        self.document.validate_document_root_move(node)?;
        let from = self.document.with_engine(|engine| engine.parent(node))??;
        self.document.with_engine_mut(|engine| {
            engine.move_before(self.handle, node, child.map(Node::handle))
        })?;
        self.document.follow_picture_move(from, self.handle, node)
    }
}

impl Document {
    /// Insert a node whose operands are of this document. Focus leaves the
    /// moved tree first, while it still has its old parent, and its callbacks
    /// can change the operands, so the engine checks them again.
    fn insert_node(
        &self,
        parent: NodeHandle,
        node: NodeHandle,
        before: Option<NodeHandle>,
    ) -> Result<(), Error> {
        self.validate_document_root_move(node)?;
        self.with_engine(|engine| engine.validate_node_insertion(parent, node, before))??;
        match before {
            Some(before) => self.insert_element_before(parent, node, before),
            None => self.append_element_child(parent, node),
        }
    }

    fn replace_node(
        &self,
        parent: NodeHandle,
        node: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        self.validate_document_root_move(node)?;
        self.validate_document_root_move(child)?;
        self.with_engine(|engine| engine.validate_node_insertion(parent, node, Some(child)))??;
        self.blur_subtree_before_move(child)?;
        self.blur_subtree_before_move(node)?;
        let from = self.with_engine(|engine| engine.parent(node))??;
        self.with_engine_mut(|engine| engine.replace_child(parent, node, child))?;
        if node != child {
            self.follow_picture_child(parent, child)?;
        }
        self.follow_insertion(from, parent, node)?;
        self.settle_focus_eligibility()
    }
}
