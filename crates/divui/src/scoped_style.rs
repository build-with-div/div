//! `css!`: a block of CSS that belongs to the elements it is given to
//! (RFC 0001).

use crate::style::Error;
use crate::{Document, Element};
use div_style::stylesheet::StyleSheet;

/// A style block with a class of its own, from [`css!`](crate::css).
///
/// Give it to an element with `class={BUTTON}` in `view!`, or with
/// [`Element::apply_scoped`]. The first use in a document adopts the block's
/// style sheet there; later uses only add the class. The class name comes
/// from the CSS text, so the same block has the same class in every build,
/// and equal blocks share one.
#[derive(Clone, Copy)]
pub struct ScopedStyle {
    class: &'static str,
    sheet: fn() -> StyleSheet,
}

impl ScopedStyle {
    /// For `css!` only: `sheet` styles exactly `class`.
    #[doc(hidden)]
    pub const fn __new(class: &'static str, sheet: fn() -> StyleSheet) -> Self {
        Self { class, sheet }
    }

    /// The class the block's rules select.
    pub const fn class(&self) -> &'static str {
        self.class
    }
}

impl std::fmt::Debug for ScopedStyle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("ScopedStyle")
            .field(&self.class)
            .finish()
    }
}

impl Document {
    /// Adopt the style sheet of a [`css!`](crate::css) block, once per
    /// document. `class={..}` and [`Element::apply_scoped`] do this.
    pub fn adopt_scoped(&self, style: &ScopedStyle) -> Result<(), Error> {
        if self.inner.scoped_styles.borrow().contains(style.class) {
            return Ok(());
        }
        self.adopt_stylesheet(&(style.sheet)())?;
        self.inner.scoped_styles.borrow_mut().insert(style.class);
        Ok(())
    }
}

impl Element {
    /// Style this element with a [`css!`](crate::css) block: adopt its sheet
    /// in the element's document and add its class.
    pub fn apply_scoped(&self, style: &ScopedStyle) -> Result<(), Error> {
        self.document.adopt_scoped(style)?;
        self.add_class(style.class).map(|_| ())
    }

    /// Take a [`css!`](crate::css) block off this element. Returns whether
    /// the element had it.
    pub fn remove_scoped(&self, style: &ScopedStyle) -> Result<bool, Error> {
        self.remove_class(style.class)
    }
}
