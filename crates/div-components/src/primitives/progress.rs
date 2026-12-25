//! Progress: an element with the WAI-ARIA `progressbar` role and an
//! indicator, written from WAI-ARIA 1.2 (`progressbar`, `aria-valuenow`,
//! `aria-valuemin`, `aria-valuemax`) and the parts and data attributes
//! shadcn/ui's Progress styles.
//!
//! The value is a signal: `None` is an indeterminate progress, which per
//! WAI-ARIA has no `aria-valuenow`. A value that is not a finite number
//! from 0 to the maximum is treated as indeterminate, and a maximum that is
//! not a finite number above 0 as 100, so the ARIA values always describe a
//! valid range.
//!
//! Both parts carry `data-state` (`indeterminate`, `loading` or
//! `complete`), `data-value` (left out while indeterminate) and `data-max`,
//! kept current as the value changes.

use div::prelude::{create_effect, current_document, Element, Signal};

use super::roving_focus::set_attribute;

/// The default maximum.
pub const DEFAULT_MAX: f64 = 100.0;

/// How a [`ProgressState`] starts.
#[derive(Clone, Copy)]
pub struct ProgressOptions {
    /// The current value, held by the caller; `None` is indeterminate.
    pub value: Signal<Option<f64>>,
    /// The value at completion.
    pub max: f64,
}

/// What a progress shows: its `data-state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressStatus {
    /// No value.
    Indeterminate,
    /// A value below the maximum.
    Loading,
    /// The value equals the maximum.
    Complete,
}

impl ProgressStatus {
    /// The `data-state` value.
    pub fn name(self) -> &'static str {
        match self {
            Self::Indeterminate => "indeterminate",
            Self::Loading => "loading",
            Self::Complete => "complete",
        }
    }
}

/// The state of one progress, shared by its parts. Clones share it.
#[derive(Clone, Copy)]
pub struct ProgressState {
    value: Signal<Option<f64>>,
    max: f64,
}

impl ProgressState {
    /// A progress reading `options.value`.
    pub fn new(options: ProgressOptions) -> Self {
        let max = if options.max.is_finite() && options.max > 0.0 {
            options.max
        } else {
            DEFAULT_MAX
        };
        Self {
            value: options.value,
            max,
        }
    }

    /// The maximum, after validation.
    pub fn max(&self) -> f64 {
        self.max
    }

    /// The value as the caller set it. Subscribes the calling effect.
    pub fn raw_value(&self) -> Option<f64> {
        self.value.get()
    }

    /// The value, or `None` if it is indeterminate or out of range.
    /// Subscribes the calling effect.
    pub fn value(&self) -> Option<f64> {
        self.raw_value()
            .filter(|value| value.is_finite() && (0.0..=self.max).contains(value))
    }

    /// The `data-state`. Subscribes the calling effect.
    pub fn status(&self) -> ProgressStatus {
        match self.value() {
            None => ProgressStatus::Indeterminate,
            Some(value) if value == self.max => ProgressStatus::Complete,
            Some(_) => ProgressStatus::Loading,
        }
    }

    /// The root: a `div` with `role="progressbar"`, the ARIA values and the
    /// data attributes.
    pub fn root(&self) -> Element {
        let root = Element::create(&current_document(), "div").expect("create the progress");
        set_attribute(&root, "role", "progressbar");
        set_attribute(&root, "aria-valuemin", "0");
        set_attribute(&root, "aria-valuemax", &number(self.max));
        self.keep_data_current(&root, true);
        root
    }

    /// The indicator: a `div` with the root's data attributes.
    pub fn indicator(&self) -> Element {
        let indicator = Element::create(&current_document(), "div").expect("create the indicator");
        self.keep_data_current(&indicator, false);
        indicator
    }

    fn keep_data_current(&self, element: &Element, aria: bool) {
        set_attribute(element, "data-max", &number(self.max));
        let state = *self;
        let weak = element.downgrade();
        create_effect(move || {
            let value = state.value();
            let status = state.status();
            let Some(element) = weak.upgrade() else {
                return;
            };
            set_attribute(&element, "data-state", status.name());
            let mut names = vec!["data-value"];
            if aria {
                names.push("aria-valuenow");
            }
            for name in names {
                match value {
                    Some(value) => set_attribute(&element, name, &number(value)),
                    None => {
                        element
                            .remove_attribute(name)
                            .unwrap_or_else(|error| panic!("remove {name}: {error}"));
                    }
                }
            }
        });
    }
}

/// A number as JavaScript's `String(number)` writes the values used here:
/// no fraction for whole numbers.
fn number(value: f64) -> String {
    format!("{value}")
}
