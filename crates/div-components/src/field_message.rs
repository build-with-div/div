//! Let a form describe a constraint once while the value is being repaired.
use div::prelude::Element;

pub(super) fn message(control: &Element, hint: Option<&str>) -> Option<String> {
    let native = control.validation_message().ok()?;
    if !native.is_empty() {
        if let Some(hint) = hint.filter(|s| !s.trim().is_empty()) {
            if let Ok(state) = control.validity() {
                if !state.value_missing && !state.custom_error {
                    return Some(hint.to_owned());
                }
            }
        }
    }
    Some(native)
}
