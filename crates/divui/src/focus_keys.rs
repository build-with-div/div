//! Keyboard input that changes the indication of pointer focus.

use crate::{KeyEventType, Modifiers};

/// The flags on the keydown matter, including a modifier's own flag.
/// The Control key in focus-options-v1 has no flags. The one in
/// focus-visible-matrix-v1 has Control set. Shift alone indicates focus.
pub(crate) fn indicates_focus(phase: KeyEventType, modifiers: Modifiers) -> bool {
    phase == KeyEventType::Down
        && !modifiers.contains(Modifiers::CTRL)
        && !modifiers.contains(Modifiers::ALT)
        && !modifiers.contains(Modifiers::META)
}
