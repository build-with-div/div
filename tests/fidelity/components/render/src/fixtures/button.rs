//! The button fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{Button, ButtonProps, ButtonSize, ButtonVariant};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("button-default", button_default, true),
    ("button-destructive", button_destructive, true),
    ("button-outline", button_outline, true),
    ("button-secondary", button_secondary, true),
    ("button-ghost", button_ghost, true),
    ("button-link", button_link, true),
    ("button-size-xs", button_size_xs, true),
    ("button-size-sm", button_size_sm, true),
    ("button-size-lg", button_size_lg, true),
    ("button-disabled", button_disabled, true),
];

// Buttons and badges sit in a `flex` row (`Row` in fixtures.tsx).

macro_rules! button_fixture {
    ($name:ident, $variant:ident, $size:ident, $disabled:expr, $text:literal) => {
        fn $name() -> ViewNode {
            view! {
                <div style:display="flex">
                    <Button
                        variant={ButtonVariant::$variant}
                        size={ButtonSize::$size}
                        disabled={$disabled}
                    >
                        $text
                    </Button>
                </div>
            }
        }
    };
}

button_fixture!(button_default, Default, Default, false, "Button");
button_fixture!(
    button_destructive,
    Destructive,
    Default,
    false,
    "Destructive"
);
button_fixture!(button_outline, Outline, Default, false, "Outline");
button_fixture!(button_secondary, Secondary, Default, false, "Secondary");
button_fixture!(button_ghost, Ghost, Default, false, "Ghost");
button_fixture!(button_link, Link, Default, false, "Link");
button_fixture!(button_size_xs, Default, Xs, false, "Extra small");
button_fixture!(button_size_sm, Default, Sm, false, "Small");
button_fixture!(button_size_lg, Default, Lg, false, "Large");
button_fixture!(button_disabled, Default, Default, true, "Disabled");

#[cfg(test)]
mod tests {
    use crate::*;

    /// Preflight gives buttons `font: inherit` and `letter-spacing: inherit`;
    /// Div has no `inherit` literal, so its button must already inherit.
    #[test]
    fn buttons_inherit_the_page_font() {
        let app = mount_fixture("button-outline-dark", 800.0, 600.0, 1.0).unwrap();
        let row = app.document().body().first_child().unwrap().unwrap();
        let row = row.first_child().unwrap().unwrap();
        let button = row.first_child().unwrap().unwrap();
        assert_eq!(
            button.get_attribute("data-slot").unwrap().as_deref(),
            Some("button")
        );
        let (row, button) = (
            row.computed_style().unwrap(),
            button.computed_style().unwrap(),
        );
        assert_eq!(
            format!("{:?}", button.font_family()),
            format!("{:?}", row.font_family())
        );
        assert_eq!(button.letter_spacing(), row.letter_spacing());
        assert_eq!(
            format!("{:?}", button.font_style()),
            format!("{:?}", row.font_style())
        );
    }
}
