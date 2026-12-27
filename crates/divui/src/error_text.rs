//! The texts of [`Error`](crate::Error) that need more than one line of code:
//! what went wrong and what to do about it.

/// For [`Error::UnknownTag`](crate::Error::UnknownTag).
pub(crate) fn unknown_tag(tag: &str) -> String {
    match div_style::advice::refused_element(&tag.to_ascii_lowercase()) {
        Some(instead) => format!("Div does not create `<{tag}>`: {instead}"),
        None => format!(
            "`{tag}` is no element name; a name starts with a letter and has no spaces, quotes, \
             `/` or `>`"
        ),
    }
}

/// For [`Error::PlatformUnavailable`](crate::Error::PlatformUnavailable).
pub(crate) const PLATFORM_UNAVAILABLE: &str =
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        "this build of Div has no windows and no access to the system: turn on the feature \
         `desktop` of `divui` in Cargo.toml, as in `divui = { version = \"..\", features = \
         [\"desktop\"] }`; without a window, `HeadlessApp` renders to an image"
    } else {
        "Div opens windows and dialogs on Windows and Linux only; on macOS the app's folders, links \
         and the time zone need the feature `desktop` of `divui` in Cargo.toml; on this system \
         `HeadlessApp` renders to an image, and an app started with DIV_RENDER_PNG=picture.png \
         in its environment draws its first frame into that file"
    };

/// For [`Error::ReentrantMutation`](crate::Error::ReentrantMutation).
pub(crate) const REENTRANT_MUTATION: &str =
    "the document is busy with another change, and this call was made from inside it; make the \
     call after that change returns, for example in `request_animation_frame`";

#[cfg(test)]
mod tests {
    use crate::{Document, Element, Error};

    #[test]
    fn a_refused_element_says_what_to_use() {
        let document = Document::new(64, 64).unwrap();
        for (tag, expected) in [
            ("script", "Div runs no JavaScript"),
            ("style", "stylesheet!"),
            ("title", "app builder"),
            ("a b", "`a b` is no element name"),
        ] {
            let error = Element::create(&document, tag).unwrap_err();
            assert!(matches!(error, Error::UnknownTag(_)), "{tag}");
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    /// `fn main() -> Result<(), div::Error>` prints the `Debug` text.
    #[test]
    fn debug_is_the_message() {
        let text = format!("{:?}", Error::PlatformUnavailable);
        assert!(text.contains("PlatformUnavailable: "), "{text}");
        assert!(
            text.contains(&Error::PlatformUnavailable.to_string()),
            "{text}"
        );
    }

    #[test]
    fn a_view_without_a_document_says_where_it_can_be_used() {
        let panic = std::panic::catch_unwind(crate::current_document)
            .err()
            .expect("no document is current");
        let message = panic.downcast_ref::<&str>().map_or_else(
            || panic.downcast_ref::<String>().cloned().unwrap_or_default(),
            |text| (*text).to_owned(),
        );
        assert!(message.contains("with_document(&document"), "{message}");
    }
}
