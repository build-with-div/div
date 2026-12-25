//! The fixtures of `tests/fidelity/components/reference/fixtures.tsx`, one module per
//! component.

use div::prelude::*;

mod badge;
mod button;
mod card;
mod checkbox;
mod font;
mod input;
mod label;
mod popups;
mod separator;
mod switch;
mod tabs;

pub(crate) type Fixture = fn() -> ViewNode;

/// Each component's fixtures, in the order of fixtures.tsx, with whether each
/// draws text. Fixtures without text skip registering the bundled fonts, so a
/// font-loading failure cannot hide their results.
const FIXTURES: &[&[(&str, Fixture, bool)]] = &[
    font::FIXTURES,
    separator::FIXTURES,
    button::FIXTURES,
    badge::FIXTURES,
    card::FIXTURES,
    label::FIXTURES,
    tabs::FIXTURES,
    switch::FIXTURES,
    input::FIXTURES,
    checkbox::FIXTURES,
];

/// Fixtures of `traceFixtures` in fixtures.tsx, which `trace` runs.
const TRACE_FIXTURES: &[&[(&str, Fixture)]] = &[
    tabs::TRACE_FIXTURES,
    switch::TRACE_FIXTURES,
    input::TRACE_FIXTURES,
    checkbox::TRACE_FIXTURES,
];

/// Every fixture, in the order of fixtures.tsx.
pub(crate) fn fixtures() -> impl Iterator<Item = &'static (&'static str, Fixture, bool)> {
    FIXTURES.iter().flat_map(|component| component.iter())
}

/// Every trace fixture, in the order of `traceFixtures`.
pub(crate) fn trace_fixtures() -> impl Iterator<Item = &'static (&'static str, Fixture)> {
    TRACE_FIXTURES.iter().flat_map(|component| component.iter())
}

/// The trace fixtures of popup-traces.json, recorded on the runner.
pub(crate) fn popup_trace_fixtures() -> impl Iterator<Item = &'static (&'static str, Fixture)> {
    popups::TRACE_FIXTURES.iter()
}

/// The popup fixtures, compared with the runner-built static pages.
pub(crate) fn popup_fixtures() -> impl Iterator<Item = &'static (&'static str, Fixture, bool)> {
    popups::FIXTURES.iter()
}

/// Where a secondary click opens the popup fixture `base`, if one does.
pub(crate) fn context_click(base: &str) -> Option<(f32, f32)> {
    popups::CONTEXT_CLICKS
        .iter()
        .find_map(|(id, point)| (*id == base).then_some(*point))
}
