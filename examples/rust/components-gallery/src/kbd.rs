//! Keyboard shortcut gallery section.
use div::prelude::*;
use div_components::*;

/// A shortcut chord with two keycaps.
pub fn section() -> ViewNode {
    view! { <KbdGroup><Kbd>"Ctrl"</Kbd><Kbd>"K"</Kbd></KbdGroup> }
}
