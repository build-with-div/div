//! The separator fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{Orientation, Separator, SeparatorProps};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("separator-horizontal", separator_horizontal, false),
    ("separator-vertical", separator_vertical, false),
];

fn separator_horizontal() -> ViewNode {
    view! {
        <div style:width="256px">
            <Separator orientation=Orientation::Horizontal />
        </div>
    }
}

fn separator_vertical() -> ViewNode {
    view! {
        <div style:display="flex" style:height="32px">
            <Separator orientation=Orientation::Vertical />
        </div>
    }
}
