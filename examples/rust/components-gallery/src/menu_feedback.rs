//! Confirm each menu action, including when the same item is chosen twice.
use div::prelude::*;

pub(super) fn choose(chosen: Signal<String>, name: &'static str) -> impl Fn() {
    let document = current_document();
    move || {
        chosen.set(name.to_owned());
        document
            .aria_notify(&format!("{name} chosen"))
            .expect("announce the menu choice");
    }
}
