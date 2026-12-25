//! The text size that [`Input`](crate::Input) and
//! [`Textarea`](crate::Textarea) share: `text-base md:text-sm`.

use div::prelude::*;

use crate::states::adopt_once;

div::stylesheet!(responsive {
    .div-text-field { font-size: 16px; line-height: 1.5 }
    @media (min-width: 768px) {
        .div-text-field { font-size: 14px; line-height: calc(1.25 / 0.875) }
    }
});

/// Give `control` 16px text, or 14px in a viewport at least 768px wide.
pub(crate) fn size_text(control: &Element) {
    adopt_once("div-text-field", &responsive::SHEET);
    control
        .add_class("div-text-field")
        .expect("add the text field class");
}
