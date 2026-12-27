//! The font specimen fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("font-geist", font_geist, true),
    ("font-geist-mono", font_geist_mono, true),
    ("font-inter", font_inter, true),
];

// `FontSpecimen` in fixtures.tsx: `flex flex-col gap-1 text-sm` and a font
// family, holding three lines at weights 400, 500 (`font-medium`) and 600
// (`font-semibold`). Tailwind's `text-sm` is 0.875rem with line-height
// calc(1.25 / 0.875).

fn font_geist() -> ViewNode {
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:gap="4px"
            style:font-size="14px"
            style:line-height="calc(1.25 / 0.875)"
            style:font-family="Geist"
        >
            <p>"Sphinx of black quartz, judge my vow."</p>
            <p style:font-weight="500">"Pack my box with five dozen jugs."</p>
            <p style:font-weight="600">"0123456789 +-=*/ &@#%?!"</p>
        </div>
    }
}

fn font_geist_mono() -> ViewNode {
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:gap="4px"
            style:font-size="14px"
            style:line-height="calc(1.25 / 0.875)"
            style:font-family="\"Geist Mono\""
        >
            <p>"Sphinx of black quartz, judge my vow."</p>
            <p style:font-weight="500">"Pack my box with five dozen jugs."</p>
            <p style:font-weight="600">"0123456789 +-=*/ &@#%?!"</p>
        </div>
    }
}

fn font_inter() -> ViewNode {
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:gap="4px"
            style:font-size="14px"
            style:line-height="calc(1.25 / 0.875)"
            style:font-family="Inter"
        >
            <p>"Sphinx of black quartz, judge my vow."</p>
            <p style:font-weight="500">"Pack my box with five dozen jugs."</p>
            <p style:font-weight="600">"0123456789 +-=*/ &@#%?!"</p>
        </div>
    }
}
