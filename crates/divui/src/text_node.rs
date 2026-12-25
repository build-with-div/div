//! Mutable text-node handles.
//!
//! A [`TextNode`] is a handle, as an [`Element`](crate::Element) is: the
//! document owns the node, and dropping the handle never removes it. Remove
//! a node with [`TextNode::remove`].

use crate::document::{Document, DocumentInner};
use crate::style::Error;
use div_engine::{NodeHandle, WeakNode};
use std::rc::{Rc, Weak};

/// A handle to a text node in a retained document, like DOM `Text`.
#[derive(Clone)]
pub struct TextNode {
    pub(crate) document: Document,
    pub(crate) handle: NodeHandle,
}

impl std::fmt::Debug for TextNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextNode")
            .field("document", &self.handle.document_id())
            .field("index", &self.handle.index())
            .field("generation", &self.handle.generation())
            .finish()
    }
}

/// A non-owning reference to a text node and its document.
#[derive(Clone)]
pub struct WeakTextNode {
    document: Weak<DocumentInner>,
    handle: WeakNode,
}

impl WeakTextNode {
    /// Recover the text node if both it and the document still exist.
    pub fn upgrade(&self) -> Option<TextNode> {
        let inner = self.document.upgrade()?;
        let document = Document { inner };
        let handle = document
            .with_engine(|engine| self.handle.upgrade(engine))
            .ok()?
            .ok()?;
        Some(TextNode::from_handle(document, handle))
    }
}

impl TextNode {
    pub(crate) fn from_handle(document: Document, handle: NodeHandle) -> Self {
        Self { document, handle }
    }

    /// Return a weak handle that does not keep the document alive.
    pub fn downgrade(&self) -> WeakTextNode {
        WeakTextNode {
            document: Rc::downgrade(&self.document.inner),
            handle: self.handle.downgrade(),
        }
    }

    /// Replace this node's text, like setting DOM `CharacterData.data`.
    pub fn set_data(&self, data: &str) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_text(self.handle, data.to_owned()))
    }

    /// Copy this node's current text.
    pub fn data(&self) -> Result<String, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.text_data(self.handle).map(str::to_owned))??)
    }

    /// Return the containing element, or `None` when the node is detached.
    pub fn parent(&self) -> Result<Option<crate::Element>, Error> {
        let parent = self
            .document
            .with_engine(|engine| engine.parent(self.handle))??;
        Ok(parent.map(|handle| crate::Element::from_handle(self.document.clone(), handle)))
    }

    /// Detach this text node while keeping its handle and data for later
    /// reattachment. The document owns it until it is removed.
    pub fn detach(&mut self) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.detach(self.handle))
    }

    /// Remove this text node from the document and invalidate its handles.
    pub fn remove(self) -> Result<(), Error> {
        self.document.remove_node(self.handle)
    }
}
