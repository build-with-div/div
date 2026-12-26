//! Images that CSS names by URL.
//!
//! A style holds an image as an [`ImageResourceId`]. One that `url()` names
//! gets an identifier of its own here, the same for the same URL, and a
//! document finds the picture for it when it has loaded it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use crate::css_tokens::{tokenize_spans, Token};
use crate::ImageResourceId;

/// Set in the identifiers of URLs. The images a document registers count from
/// zero.
const NAMED: u32 = 1 << 31;

struct Known {
    url: Arc<str>,
    /// The documents that keep the identifier.
    holders: usize,
}

/// The URLs with an identifier. A document and its styles stay on one thread,
/// so each thread has its own. An identifier is in no other thread's table
/// and never names a second URL.
#[derive(Default)]
struct Urls {
    known: HashMap<u32, Known>,
    ids: HashMap<Arc<str>, u32>,
}

thread_local! {
    static URLS: RefCell<Urls> = RefCell::default();
}

/// The identifier for the image `url` names.
///
/// It lasts until every document that [held](hold_image_url) it has
/// [released](release_image_url) it; the URL has another one afterwards.
#[doc(hidden)]
pub fn image_for_url(url: &str) -> ImageResourceId {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    URLS.with_borrow_mut(|urls| {
        if let Some(&id) = urls.ids.get(url) {
            return ImageResourceId::new(id);
        }
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        assert!(number < NAMED, "an identifier for the URL");
        let id = NAMED | number;
        let url: Arc<str> = Arc::from(url);
        urls.ids.insert(url.clone(), id);
        urls.known.insert(id, Known { url, holders: 0 });
        ImageResourceId::new(id)
    })
}

/// Whether `id` stands for a URL, and not for an image a document registered.
#[doc(hidden)]
pub fn is_image_url(id: ImageResourceId) -> bool {
    id.0 & NAMED != 0
}

/// The URL `id` stands for, unless a document registered the image itself.
#[doc(hidden)]
pub fn url_of_image(id: ImageResourceId) -> Option<Arc<str>> {
    URLS.with_borrow(|urls| urls.known.get(&id.0).map(|known| known.url.clone()))
}

/// Keep the URL of `id` for one more document, whose styles have it.
#[doc(hidden)]
pub fn hold_image_url(id: ImageResourceId) {
    URLS.with_borrow_mut(|urls| {
        if let Some(known) = urls.known.get_mut(&id.0) {
            known.holders += 1;
        }
    });
}

/// One document less has `id` in its styles. The last one takes the URL with
/// it.
#[doc(hidden)]
pub fn release_image_url(id: ImageResourceId) {
    // A document can go after this thread's locals.
    let _ = URLS.try_with(|urls| {
        let mut urls = urls.borrow_mut();
        let Some(known) = urls.known.get_mut(&id.0) else {
            return;
        };
        known.holders = known.holders.saturating_sub(1);
        if known.holders == 0 {
            if let Some(known) = urls.known.remove(&id.0) {
                urls.ids.remove(&known.url);
            }
        }
    });
}

/// How many URLs this thread has an identifier for.
#[doc(hidden)]
pub fn image_url_count() -> usize {
    URLS.with_borrow(|urls| urls.known.len())
}

/// What `url()` in `text` names, if `text` is one `url()` and nothing else.
pub(crate) fn url(text: &str) -> Option<String> {
    let mut tokens = tokenize_spans(text)
        .into_iter()
        .map(|(token, _)| token)
        .filter(|token| !matches!(token, Token::Whitespace));
    let url = match tokens.next()? {
        Token::Url(url) => url,
        Token::Function(name) if name.eq_ignore_ascii_case("url") => {
            let Token::String(url) = tokens.next()? else {
                return None;
            };
            matches!(tokens.next(), Some(Token::CloseParen)).then_some(url)?
        }
        _ => return None,
    };
    tokens.next().is_none().then_some(url)
}

/// Whether `text` has a `url()` that names an image: anything but an element
/// of the document.
pub(crate) fn names_image(text: &str) -> bool {
    let tokens = tokenize_spans(text);
    tokens
        .iter()
        .enumerate()
        .any(|(at, (token, _))| match token {
            Token::Url(url) => !url.starts_with('#'),
            Token::Function(name) if name.eq_ignore_ascii_case("url") => tokens[at + 1..]
                .iter()
                .map(|(token, _)| token)
                .find(|token| !matches!(token, Token::Whitespace))
                .is_some_and(|token| matches!(token, Token::String(url) if !url.starts_with('#'))),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_url_is_the_same_image() {
        let logo = image_for_url("logo.png");
        assert_eq!(image_for_url("logo.png"), logo);
        assert_ne!(image_for_url("other.png"), logo);
        assert_eq!(url_of_image(logo).as_deref(), Some("logo.png"));
        assert_eq!(url_of_image(ImageResourceId::new(0)), None);
    }

    #[test]
    fn a_url_goes_with_the_last_document_that_held_it() {
        let before = image_url_count();
        let first = image_for_url("held.png");
        hold_image_url(first);
        hold_image_url(first);
        release_image_url(first);
        assert_eq!(url_of_image(first).as_deref(), Some("held.png"));
        assert_eq!(image_for_url("held.png"), first);
        release_image_url(first);
        assert_eq!(url_of_image(first), None);
        assert_eq!(image_url_count(), before);
        // What still has the old identifier finds nothing, not another URL.
        assert_ne!(image_for_url("held.png"), first);
    }

    #[test]
    fn a_url_is_read_with_and_without_quotes() {
        assert_eq!(url("url(a.png)").as_deref(), Some("a.png"));
        assert_eq!(url("URL( 'a b.png' )").as_deref(), Some("a b.png"));
        assert_eq!(
            url("url(\"data:image/svg+xml,<svg fill='red'/>\")").as_deref(),
            Some("data:image/svg+xml,<svg fill='red'/>")
        );
        assert_eq!(url("url(a.png) b"), None);
        assert!(names_image("no-repeat url('a.png') center"));
        assert!(!names_image("url(#mask)"));
    }
}
