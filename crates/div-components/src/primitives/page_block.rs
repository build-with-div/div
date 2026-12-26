//! What modal popups share: while one shows, the page under it takes no
//! pointer input, through `pointer-events: none` on the body. Several can
//! show at once (a select inside a modal popover), and the page takes input
//! again only when the last one lets go.

use std::cell::{Cell, RefCell};

use div::prelude::{Document, WeakElement};
use div::typed_style::StyleProperty;

use crate::css::set;

thread_local! {
    /// Every [`PageBlock`] there is: its number and its document's body.
    static BLOCKS: RefCell<Vec<(u64, WeakElement)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// Keeps the pointer from a document's page until it is dropped.
pub(crate) struct PageBlock {
    id: u64,
    body: WeakElement,
}

impl PageBlock {
    pub(crate) fn new(document: &Document) -> Self {
        let body = document.body();
        set(&body, &[("pointer-events", "none")]);
        let id = NEXT.with(|next| next.replace(next.get() + 1));
        BLOCKS.with(|blocks| blocks.borrow_mut().push((id, body.downgrade())));
        Self {
            id,
            body: body.downgrade(),
        }
    }
}

impl Drop for PageBlock {
    fn drop(&mut self) {
        // The thread may be ending, and its list gone.
        let _ = BLOCKS.try_with(|blocks| {
            blocks.borrow_mut().retain(|(id, _)| *id != self.id);
        });
        let Some(body) = self.body.upgrade() else {
            return;
        };
        let still_blocked = BLOCKS.try_with(|blocks| {
            blocks.borrow().iter().any(|(_, other)| {
                other
                    .upgrade()
                    .is_some_and(|other| other.is_same_node(&body).unwrap_or(false))
            })
        });
        if !still_blocked.unwrap_or(false) {
            let _ = body.remove_property(StyleProperty::PointerEvents);
        }
    }
}

#[cfg(test)]
mod tests {
    use div::typed_style::PointerEvents;

    use super::*;

    /// Whether a press on the page reaches nothing in it.
    fn is_blocked(document: &Document) -> bool {
        document.update_all().unwrap();
        *document.body().computed_style().unwrap().pointer_events() == PointerEvents::None
    }

    #[test]
    fn a_page_is_blocked_until_the_last_block_goes() {
        let document = Document::new(200, 100).unwrap();
        let other = Document::new(200, 100).unwrap();
        for first_out in [0, 1] {
            let mut blocks = vec![PageBlock::new(&document), PageBlock::new(&document)];
            let elsewhere = PageBlock::new(&other);
            assert!(is_blocked(&document) && is_blocked(&other));
            blocks.remove(first_out);
            assert!(is_blocked(&document), "one is left");
            blocks.clear();
            assert!(!is_blocked(&document));
            assert!(is_blocked(&other), "another document's page stays blocked");
            drop(elsewhere);
            assert!(!is_blocked(&other));
        }
    }

    #[test]
    fn a_block_may_outlive_its_document() {
        let document = Document::new(200, 100).unwrap();
        let block = PageBlock::new(&document);
        drop(document);
        drop(block);
        BLOCKS.with(|blocks| assert!(blocks.borrow().is_empty()));
    }
}
