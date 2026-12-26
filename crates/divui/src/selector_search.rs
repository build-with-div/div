//! Finding elements with a CSS selector, as the DOM's `querySelector`,
//! `querySelectorAll`, `matches` and `closest` (DOM Standard, "scope-match a
//! selectors string").

use crate::{Document, Element, Error};
use div_engine::{Engine, NodeHandle, SelectorMatchError};
use div_style::selector::Selector;

const INVALID: Error = Error::InvalidArgument("the text is not a selector Div can match");

/// Whether `text` names `:scope` outside a string.
fn names_scope(text: &str) -> bool {
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in text.bytes().enumerate() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (quote, byte) {
            (_, b'\\') => escaped = true,
            (Some(open), _) if open == byte => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b':') => {
                let rest = &text.as_bytes()[index + 1..];
                let ends = rest.get(5).is_none_or(|next| {
                    !(next.is_ascii_alphanumeric() || matches!(next, b'-' | b'_' | b'\\'))
                });
                if ends
                    && rest
                        .get(..5)
                        .is_some_and(|name| name.eq_ignore_ascii_case(b"scope"))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Parse a selector list. `:scope` means the element that is searched from,
/// which the matcher cannot be told yet, so it is refused there instead of
/// matching the root element.
fn parse(text: &str, from_element: bool) -> Result<Vec<Selector>, Error> {
    if from_element && names_scope(text) {
        return Err(Error::InvalidArgument(
            "`:scope` is not supported in a search from an element",
        ));
    }
    div_style::selector_parser::parse_selector_list(text, None).map_err(|_| INVALID)
}

fn matched(engine: &Engine, node: NodeHandle, list: &[Selector]) -> Result<bool, Error> {
    engine
        .matches_selector_list(node, list)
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
    limit: usize,
) -> Result<Vec<NodeHandle>, Error> {
    let mut found = Vec::new();
    let mut pending = engine.children(root)?;
    pending.reverse();
    while let Some(node) = pending.pop() {
        if matched(engine, node, list)? {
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
        let list = parse(selectors, true)?;
        self.document.search(self.handle, &list, limit)
    }

    /// The first descendant that matches the selector list, in tree order, as
    /// the DOM's `Element.querySelector`. The whole document counts for the
    /// match: `"main p"` finds a `p` here even if `main` is an ancestor of
    /// this element.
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
    /// implement, such as `:scope` here.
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
        let list = parse(selectors, true)?;
        self.document
            .with_engine(|engine| matched(engine, self.handle, &list))?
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
        let list = parse(selectors, true)?;
        let found = self.document.with_engine(|engine| {
            let mut current = Some(self.handle);
            while let Some(node) = current {
                if matched(engine, node, &list)? {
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
        limit: usize,
    ) -> Result<Vec<Element>, Error> {
        let found = self.with_engine(|engine| {
            // A stale handle is an error, not an empty tree.
            engine.is_connected(root)?;
            search(engine, root, list, limit)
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
        let list = parse(selectors, false)?;
        let root = self.with_engine(|engine| engine.root())?;
        Ok(self.search(root, &list, 1)?.pop())
    }

    /// Every element of the document that matches the selector list, in tree
    /// order, as the DOM's `document.querySelectorAll`. Errors are those of
    /// [`Element::query_selector`].
    pub fn query_selector_all(&self, selectors: &str) -> Result<Vec<Element>, Error> {
        let list = parse(selectors, false)?;
        let root = self.with_engine(|engine| engine.root())?;
        self.search(root, &list, usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::names_scope;

    #[test]
    fn scope_is_found_outside_strings_only() {
        for text in [":scope > a", "a:not(:SCOPE)", "b, :scope"] {
            assert!(names_scope(text), "{text}");
        }
        for text in ["[title=':scope']", ":scoped", "a\\:scope", ":root", ""] {
            assert!(!names_scope(text), "{text}");
        }
    }
}
