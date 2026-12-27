//! Finding elements with a CSS selector, as the DOM's `querySelector`,
//! `querySelectorAll`, `matches` and `closest` (DOM Standard, "scope-match a
//! selectors string").

use crate::{Document, Element, Error};
use div_engine::{Engine, NodeHandle, SelectorMatchError};
use div_style::selector::Selector;

const INVALID: Error = Error::InvalidArgument("the text is not a selector Div can match");

fn parse(text: &str) -> Result<Vec<Selector>, Error> {
    let (mut list, dropped) =
        div_style::selector_parser::parse_selector_list_forgiving(text, None)
            .map_err(|_| INVALID)?;
    if !dropped.is_empty() {
        return Err(INVALID);
    }
    // A pseudo-element is not an element, so nothing matches `p::before`.
    list.retain(|selector| selector.pseudo_element.is_none());
    Ok(list)
}

fn matched(
    engine: &Engine,
    node: NodeHandle,
    list: &[Selector],
    scope: Option<NodeHandle>,
) -> Result<bool, Error> {
    engine
        .matches_scoped_selector_list(node, list, scope)
        .map_err(|error| match error {
            SelectorMatchError::Engine(error) => error.into(),
            SelectorMatchError::UnsupportedPseudoClass(_) => INVALID,
        })
}

/// The first `limit` descendants of `root` that match, in tree order.
fn search(
    engine: &Engine,
    root: NodeHandle,
    list: &[Selector],
    scope: Option<NodeHandle>,
    limit: usize,
) -> Result<Vec<NodeHandle>, Error> {
    let mut found = Vec::new();
    let mut pending = engine.children(root)?;
    pending.reverse();
    while let Some(node) = pending.pop() {
        if matched(engine, node, list, scope)? {
            found.push(node);
            if found.len() == limit {
                break;
            }
        }
        pending.extend(engine.children(node)?.into_iter().rev());
    }
    Ok(found)
}

impl Element {
    fn search(&self, selectors: &str, limit: usize) -> Result<Vec<Element>, Error> {
        let list = parse(selectors)?;
        self.document
            .search(self.handle, &list, Some(self.handle), limit)
    }

    /// The first descendant that matches the selector list, in tree order, as
    /// the DOM's `Element.querySelector`. The whole document counts for the
    /// match: `"main p"` finds a `p` here even if `main` is an ancestor of
    /// this element. `:scope` means this element: `":scope > li"` finds its
    /// children only.
    ///
    /// ```no_run
    /// # use div::prelude::*;
    /// # fn example(form: &Element) -> Result<(), Box<dyn std::error::Error>> {
    /// if let Some(field) = form.query_selector("input:invalid, textarea:invalid")? {
    ///     field.focus()?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::InvalidArgument`] for text that is not a selector list, where
    /// the DOM throws a `SyntaxError`, and for a selector that Div does not
    /// implement.
    pub fn query_selector(&self, selectors: &str) -> Result<Option<Element>, Error> {
        Ok(self.search(selectors, 1)?.pop())
    }

    /// Every descendant that matches the selector list, in tree order, as the
    /// DOM's `Element.querySelectorAll`. The list does not change with the
    /// tree. Errors are those of [`Self::query_selector`].
    pub fn query_selector_all(&self, selectors: &str) -> Result<Vec<Element>, Error> {
        self.search(selectors, usize::MAX)
    }

    /// Whether this element matches the selector list, as the DOM's
    /// `Element.matches`. Errors are those of [`Self::query_selector`].
    pub fn matches(&self, selectors: &str) -> Result<bool, Error> {
        let list = parse(selectors)?;
        self.document
            .with_engine(|engine| matched(engine, self.handle, &list, Some(self.handle)))?
    }

    /// This element or its nearest ancestor that matches the selector list, as
    /// the DOM's `Element.closest`: the row that a click inside it belongs to.
    /// Errors are those of [`Self::query_selector`].
    ///
    /// ```no_run
    /// # use div::prelude::*;
    /// # fn example(event: &Event) -> Result<(), Box<dyn std::error::Error>> {
    /// let row = event.target().map(|target| target.closest("[data-row]")).transpose()?.flatten();
    /// # let _ = row;
    /// # Ok(())
    /// # }
    /// ```
    pub fn closest(&self, selectors: &str) -> Result<Option<Element>, Error> {
        let list = parse(selectors)?;
        let found = self.document.with_engine(|engine| {
            let mut current = Some(self.handle);
            while let Some(node) = current {
                if matched(engine, node, &list, Some(self.handle))? {
                    return Ok(Some(node));
                }
                current = engine.parent(node)?;
            }
            Ok::<_, Error>(None)
        })??;
        Ok(found.map(|handle| Element::from_handle(self.document.clone(), handle)))
    }
}

impl Document {
    fn search(
        &self,
        root: NodeHandle,
        list: &[Selector],
        scope: Option<NodeHandle>,
        limit: usize,
    ) -> Result<Vec<Element>, Error> {
        let found = self.with_engine(|engine| {
            // A stale handle is an error, not an empty tree.
            engine.is_connected(root)?;
            search(engine, root, list, scope, limit)
        })??;
        Ok(found
            .into_iter()
            .map(|handle| Element::from_handle(self.clone(), handle))
            .collect())
    }

    /// The first element of the document that matches the selector list, in
    /// tree order, as the DOM's `document.querySelector`. The window's own
    /// root box is not an element that a selector matches. Errors are those of
    /// [`Element::query_selector`].
    pub fn query_selector(&self, selectors: &str) -> Result<Option<Element>, Error> {
        let list = parse(selectors)?;
        let root = self.with_engine(|engine| engine.root())?;
        Ok(self.search(root, &list, None, 1)?.pop())
    }

    /// Every element of the document that matches the selector list, in tree
    /// order, as the DOM's `document.querySelectorAll`. Errors are those of
    /// [`Element::query_selector`].
    pub fn query_selector_all(&self, selectors: &str) -> Result<Vec<Element>, Error> {
        let list = parse(selectors)?;
        let root = self.with_engine(|engine| engine.root())?;
        self.search(root, &list, None, usize::MAX)
    }
}
