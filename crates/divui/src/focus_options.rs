//! The options of [`Element::focus_with`](crate::Element::focus_with).

/// The web's `FocusOptions`.
///
/// ```no_run
/// # use div::prelude::*;
/// # fn show(handle: &Element) -> Result<(), Error> {
/// handle.focus_with(FocusOptions {
///     prevent_scroll: true,
///     focus_visible: Some(false),
/// })
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FocusOptions {
    /// Leave every scroll position as it is.
    pub prevent_scroll: bool,
    /// Whether the element matches `:focus-visible` while it keeps this
    /// focus. `None` leaves it to how the focus last moved: a mouse press
    /// hides it, the keyboard shows it. An element that already has the
    /// focus keeps its state.
    pub focus_visible: Option<bool>,
}
