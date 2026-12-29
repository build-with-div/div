use div::FocusOptions;

/// Pointer tracking and focus scopes should preserve the user's scroll position.
pub(crate) const KEEP_SCROLL: FocusOptions = FocusOptions {
    prevent_scroll: true,
    focus_visible: None,
};
