//! Images that CSS names by URL.
//!
//! A style holds an image as an [`ImageResourceId`]. One that `url()` names
//! gets an identifier of its own here, the same for the same URL, and a
//! document finds the picture for it when it has loaded it.
//!
//! The identifier is a plain number that a style copies, so the texts, which
//! can be whole `data:` URLs, belong to the documents: each keeps those of its
//! styles, and here the latest others stay, up to a limit.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use crate::css_tokens::{tokenize_spans, Token};
use crate::ImageResourceId;

/// Set in the identifiers of URLs. The images a document registers count from
/// zero.
const NAMED: u32 = 1 << 31;

/// How many URLs stay that no document has.
const MOST_UNUSED: usize = 1024;

/// How many bytes they may take.
const UNUSED_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
struct Urls {
    known: HashMap<u32, Arc<str>>,
    ids: HashMap<Arc<str>, u32>,
    /// The number the next new URL gets. None names a second URL.
    next: u32,
    bytes: usize,
    /// What the last look for unused URLs left: how many, and their bytes.
    left: (usize, usize),
}

impl Urls {
    fn id(&mut self, url: &str) -> ImageResourceId {
        if let Some(&id) = self.ids.get(url) {
            return ImageResourceId::new(NAMED | id);
        }
        let id = self.next;
        self.next = (id + 1) & !NAMED;
        let url: Arc<str> = Arc::from(url);
        self.bytes += url.len();
        self.known.insert(id, url.clone());
        self.ids.insert(url, id);
        ImageResourceId::new(NAMED | id)
    }

    fn url(&self, id: ImageResourceId) -> Option<Arc<str>> {
        self.known.get(&(id.0 & !NAMED)).cloned()
    }

    /// Forget the URLs nobody else has but for the latest, up to the limits.
    /// Looks through them each time they may have doubled.
    fn forget_unused(&mut self) {
        let (count, bytes) = self.left;
        if self.known.len() <= 2 * count.max(MOST_UNUSED)
            && self.bytes <= 2 * bytes.max(UNUSED_BYTES)
        {
            return;
        }
        let mut unused: Vec<_> = self
            .known
            .iter()
            // The two tables here have one each.
            .filter(|(_, url)| Arc::strong_count(url) == 2)
            .map(|(id, url)| (*id, url.len()))
            .collect();
        unused.sort_unstable_by_key(|(id, _)| Reverse(*id));
        let (mut count, mut total) = (0, 0);
        for (id, bytes) in unused {
            count += 1;
            total += bytes;
            if count > MOST_UNUSED || total > UNUSED_BYTES {
                if let Some(url) = self.known.remove(&id) {
                    self.ids.remove(&url);
                    self.bytes -= bytes;
                }
            }
        }
        self.left = (self.known.len(), self.bytes);
    }
}

static URLS: LazyLock<Mutex<Urls>> = LazyLock::new(Mutex::default);

/// The identifier for the image `url` names.
#[doc(hidden)]
pub fn image_for_url(url: &str) -> ImageResourceId {
    let mut urls = URLS.lock().unwrap_or_else(PoisonError::into_inner);
    urls.id(url)
}

/// The URL `id` stands for, unless a document registered the image itself.
/// It stays known while the caller has it.
#[doc(hidden)]
pub fn url_of_image(id: ImageResourceId) -> Option<Arc<str>> {
    if id.0 & NAMED == 0 {
        return None;
    }
    let urls = URLS.lock().unwrap_or_else(PoisonError::into_inner);
    urls.url(id)
}

impl ImageResourceId {
    /// Let go of the URLs in CSS that no document has any more, except the
    /// latest. A document calls it when it has those of its styles.
    #[doc(hidden)]
    pub fn forget_unused_urls() {
        let mut urls = URLS.lock().unwrap_or_else(PoisonError::into_inner);
        urls.forget_unused();
    }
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
    fn urls_stay_while_a_document_has_them() {
        let mut urls = Urls::default();
        let held = urls.id("held.png");
        let _document = urls.url(held).unwrap();
        let passing = urls.id("passing.png");
        for number in 0..10 * MOST_UNUSED {
            let latest = urls.id(&format!("{number}.png"));
            urls.forget_unused();
            assert!(urls.url(latest).is_some());
        }
        assert!(urls.known.len() <= 2 * (MOST_UNUSED + 1));
        assert_eq!(urls.known.len(), urls.ids.len());
        let bytes: usize = urls.known.values().map(|url| url.len()).sum();
        assert_eq!(urls.bytes, bytes);
        assert_eq!(urls.id("held.png"), held);
        // The number of one that went never names another.
        assert_eq!(urls.url(passing), None);
        assert_ne!(urls.id("passing.png"), passing);
        assert_eq!(urls.url(passing), None);
    }

    #[test]
    fn long_urls_go_sooner() {
        let mut urls = Urls::default();
        for number in 0..100 {
            urls.id(&format!("data:,{number}{}", "x".repeat(1024 * 1024)));
            urls.forget_unused();
            assert!(urls.bytes <= 2 * UNUSED_BYTES);
        }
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
