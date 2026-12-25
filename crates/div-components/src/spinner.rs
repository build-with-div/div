//! An animated loading status with a static reduced-motion presentation.

use div::prelude::*;

use crate::icons::{icon_element, Icon};
use crate::landmark_parts::name;
use crate::primitives::roving_focus::set_attribute;
use crate::states::adopt_once;

div::stylesheet!(spin {
    @keyframes div-spinner-spin { to { transform: rotate(360deg) } }
    @media (prefers-reduced-motion: no-preference) {
        .div-spinner-spin { animation: div-spinner-spin 1s linear infinite }
    }
});

/// A loading status. Provide a localized `label` for screen readers when needed.
#[allow(non_snake_case)]
#[component]
pub fn Spinner(
    #[prop(default = String::from("Loading"), into)] label: String,
    #[prop(default = 16.0)] size: f32,
) -> ViewNode {
    let svg = icon_element(Icon::Loader2, size);
    svg.remove_attribute("aria-hidden")
        .expect("expose spinner status");
    set_attribute(&svg, "role", "status");
    set_attribute(&svg, "data-slot", "spinner");
    name(&svg, &label);
    crate::landmark_parts::role(&svg, div::AccessibilityRole::Status);
    svg.set_accessibility_live(div::AccessibilityLive::Polite)
        .expect("loading status is polite");
    adopt_once("div-spinner-spin", &spin::SHEET);
    svg.add_class(spin::classes::div_spinner_spin.as_ref())
        .expect("animation class");
    ViewNode::Element(svg)
}
