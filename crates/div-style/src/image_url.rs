//! Images that CSS names by URL.
//!
//! A style holds an image as an [`ImageResourceId`]. One that `url()` names
//! gets an identifier of its own here, the same for the same URL, and a
//! document finds the picture for it when it has loaded it.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use crate::css_tokens::{tokenize_spans, Token};
use crate::ImageResourceId;

/// Set in the identifiers of URLs. The images a document registers count from
/// zero.
const NAMED: u32 = 1 << 31;

#[derive(Default)]
struct Urls {
    known: Vec<Arc<str>>,
    ids: HashMap<Arc<str>, u32>,
}

static URLS: LazyLock<Mutex<Urls>> = LazyLock::new(Mutex::default);

/// The identifier for the image `url` names.
#[doc(hidden)]
pub fn image_for_url(url: &str) -> ImageResourceId {
    let mut urls = URLS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&id) = urls.ids.get(url) {
        return ImageResourceId::new(NAMED | id);
    }
    let id = urls.known.len() as u32;
    let url: Arc<str> = Arc::from(url);
    urls.known.push(url.clone());
    urls.ids.insert(url, id);
    ImageResourceId::new(NAMED | id)
}

/// The URL `id` stands for, unless a document registered the image itself.
#[doc(hidden)]
pub fn url_of_image(id: ImageResourceId) -> Option<Arc<str>> {
    if id.0 & NAMED == 0 {
        return None;
    }
    let urls = URLS.lock().unwrap_or_else(PoisonError::into_inner);
    urls.known.get((id.0 & !NAMED) as usize).cloned()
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
