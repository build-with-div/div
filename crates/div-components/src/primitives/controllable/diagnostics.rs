use super::{Controllable, OnChange, Signal};

impl<T: 'static> Controllable<T> {
    pub(crate) fn controlled_for(
        component: &'static str,
        property: &'static str,
        value: Signal<T>,
        on_change: Option<OnChange<T>>,
    ) -> Self {
        Self::from_signal(value, on_change, Some((component, property)))
    }

    // Report once at construction. Clones and later requests share the state.
    pub(super) fn from_signal(
        value: Signal<T>,
        on_change: Option<OnChange<T>>,
        source: Option<(&str, &str)>,
    ) -> Self {
        if cfg!(debug_assertions) && on_change.is_none() {
            match source {
                Some((component, property)) => eprintln!(
                    "div-components: {component} cannot update `{property}` on user input. \
                     Add `on_{property}_change` to write the signal or omit `{property}` for local state."
                ),
                None => eprintln!(
                    "div-components: Controllable::controlled ignores change requests without a callback. \
                     Pass `Some(on_change)` to write the signal."
                ),
            }
        }
        Self {
            value,
            controlled: true,
            on_change,
        }
    }
}
