//! The label fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{Label, LabelProps};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[("label-basic", label_basic, true)];

fn label_basic() -> ViewNode {
    view! {
        <Label>"Accept terms and conditions"</Label>
    }
}
