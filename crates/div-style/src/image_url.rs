//! The images `url()` names in CSS (CSS Images 3, section 2.1).
//!
//! A style holds an image by its identifier in the document's table. A URL
//! gets an identifier of its own here, the same for the same URL, and a
//! document finds the picture for it when it has loaded it. The URL lasts as
//! long as a value or a document has it, so a program that shows new pictures
//! for weeks doesn't collect their addresses, which can be whole `data:` URLs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};

use crate::css_tokens::{tokenize_spans, Token};
use crate::ImageResourceId;

/// Set in the identifiers made here. A document counts its own images from
/// zero.
const NAMED: u32 = 1 << 31;

/// Every URL that has an identifier.
static URLS: LazyLock<Mutex<HashMap<Arc<str>, Weak<ImageUrl>>>> = LazyLock::new(Mutex::default);

/// How often the last value that had some URL went.
static RELEASES: AtomicU64 = AtomicU64::new(0);

fn table() -> MutexGuard<'static, HashMap<Arc<str>, Weak<ImageUrl>>> {
    URLS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A URL and its identifier. A document holds one to keep a picture nothing
/// shows just now; that does not count as a use.
#[doc(hidden)]
#[derive(Debug)]
pub struct ImageUrl {
    id: ImageResourceId,
    url: Arc<str>,
    /// How many [`RasterImage`]s have it.
    uses: AtomicUsize,
}

impl ImageUrl {
    pub fn id(&self) -> ImageResourceId {
        self.id
    }

    pub fn as_str(&self) -> &str {
        &self.url
    }

    /// Whether some style value has it, wherever that is kept.
    pub fn is_used(&self) -> bool {
        self.uses.load(Ordering::Relaxed) > 0
    }
}

impl Drop for ImageUrl {
    fn drop(&mut self) {
        let mut urls = table();
        // Another thread may have asked for the URL again since.
        if urls
            .get(&self.url)
            .is_some_and(|known| known.strong_count() == 0)
        {
            urls.remove(&self.url);
        }
    }
}

/// The picture of an image value: one the document registered, or the one a
/// URL names.
#[derive(Debug)]
pub struct RasterImage {
    id: ImageResourceId,
    url: Option<Arc<ImageUrl>>,
}

impl RasterImage {
    /// What the document's table has the picture under.
    pub fn id(&self) -> ImageResourceId {
        self.id
    }

    /// The URL that names it. `None` for one the document registered.
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref().map(ImageUrl::as_str)
    }

    #[doc(hidden)]
    pub fn named(&self) -> Option<&Arc<ImageUrl>> {
        self.url.as_ref()
    }
}

impl From<ImageResourceId> for RasterImage {
    fn from(id: ImageResourceId) -> Self {
        Self { id, url: None }
    }
}

impl Clone for RasterImage {
    fn clone(&self) -> Self {
        if let Some(url) = &self.url {
            url.uses.fetch_add(1, Ordering::Relaxed);
        }
        Self {
            id: self.id,
            url: self.url.clone(),
        }
    }
}

impl Drop for RasterImage {
    fn drop(&mut self) {
        if let Some(url) = &self.url {
            if url.uses.fetch_sub(1, Ordering::Relaxed) == 1 {
                // A document on another thread that sees the new number also
                // sees that the URL is unused.
                RELEASES.fetch_add(1, Ordering::Release);
            }
        }
    }
}

/// A URL has one identifier at a time, so the identifiers decide.
impl PartialEq for RasterImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RasterImage {}

/// The image `url` names.
#[doc(hidden)]
pub fn image_for_url(url: &str) -> RasterImage {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut urls = table();
    let named = urls.get(url).and_then(Weak::upgrade).unwrap_or_else(|| {
        // It starts again after two billion.
        let id = ImageResourceId::new(NAMED | NEXT.fetch_add(1, Ordering::Relaxed));
        let url: Arc<str> = Arc::from(url);
        let named = Arc::new(ImageUrl {
            id,
            url: url.clone(),
            uses: AtomicUsize::new(0),
        });
        urls.insert(url, Arc::downgrade(&named));
        named
    });
    named.uses.fetch_add(1, Ordering::Relaxed);
    RasterImage {
        id: named.id,
        url: Some(named),
    }
}

/// A number that changes when the last value that had some URL goes: a
/// document then looks for pictures it no longer needs.
#[doc(hidden)]
pub fn image_releases() -> u64 {
    RELEASES.load(Ordering::Acquire)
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
        assert_eq!(logo.url(), Some("logo.png"));
        assert_eq!(RasterImage::from(ImageResourceId::new(0)).url(), None);
    }

    #[test]
    fn a_url_is_known_while_a_value_or_a_document_has_it() {
        let known = |url: &str| table().contains_key(url);
        let value = image_for_url("held.png");
        let copy = value.clone();
        let held = value.named().unwrap().clone();
        let id = value.id();
        drop(value);
        assert!(held.is_used());
        let before = image_releases();
        drop(copy);
        assert!(!held.is_used());
        assert_ne!(image_releases(), before);
        // A document that keeps the picture finds it again under the same
        // identifier.
        assert_eq!(image_for_url("held.png").id(), id);
        assert!(known("held.png"));
        drop(held);
        assert!(!known("held.png"));
        // The identifier never names a second URL.
        assert_ne!(image_for_url("held.png").id(), id);
    }

    #[test]
    fn a_url_is_the_same_image_on_every_thread() {
        let here = image_for_url("threads.png");
        let there = std::thread::spawn(|| image_for_url("threads.png"))
            .join()
            .unwrap();
        assert_eq!(here, there);
        drop(here);
        assert_eq!(there.url(), Some("threads.png"));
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
