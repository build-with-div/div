use div::prelude::*;
use div::Modifiers;

/// Escape releases just the next Tab. Shift can arrive as a separate key.
pub(crate) fn release(armed: Signal<bool>, event: &Event) -> bool {
    if event.key() == Some(Key::Shift) {
        return false;
    }
    let released = armed.get_untracked();
    armed.set(event.key() == Some(Key::Escape) && event.modifiers == 0 && !event.is_composing);
    released
        && event.key() == Some(Key::Tab)
        && event.modifiers as u32 & !Modifiers::SHIFT.bits() == 0
}
