//! Map the recorded CDP modifier mask to the notifications the engine gets.
//! The framework tests exercise the native input path with real key events.

use serde_json::Value;

pub(super) fn indicates_focus(key: &Value) -> bool {
    // Input.dispatchKeyEvent numbers these differently from divui.
    const ALT: u64 = 1;
    const CTRL: u64 = 2;
    const META: u64 = 4;
    key["modifiers"].as_u64().unwrap() & (ALT | CTRL | META) == 0
}
