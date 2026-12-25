//! Skeleton: shadcn's demo (a circle beside two lines) and its card
//! skeleton. Tailwind's `space-x-4` and `space-y-2` margins are written as
//! flex gaps, which place these boxes the same way.

use div::prelude::*;
use div_components::{Skeleton, SkeletonProps};

const CIRCLE: &[(&str, &str)] = &[
    ("width", "48px"),
    ("height", "48px"),
    ("border-radius", "9999px"),
];
const LONG_LINE: &[(&str, &str)] = &[("height", "16px"), ("width", "250px")];
const SHORT_LINE: &[(&str, &str)] = &[("height", "16px"), ("width", "200px")];
/// `h-[125px] w-[250px] rounded-xl` (`rounded-xl` is calc(var(--radius) *
/// 1.4), 14px with the default radius).
const CARD: &[(&str, &str)] = &[
    ("height", "125px"),
    ("width", "250px"),
    ("border-radius", "14px"),
];

fn lines() -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="8px">
            <Skeleton css={LONG_LINE} />
            <Skeleton css={SHORT_LINE} />
        </div>
    }
}

/// The demo and the card skeleton side by side.
pub fn section() -> ViewNode {
    view! {
        <div style:display="flex" style:flex-wrap="wrap" style:align-items="center" style:gap="32px">
            <div style:display="flex" style:align-items="center" style:gap="16px">
                <Skeleton css={CIRCLE} />
                {lines()}
            </div>
            <div style:display="flex" style:flex-direction="column" style:gap="12px">
                <Skeleton css={CARD} />
                {lines()}
            </div>
        </div>
    }
}
