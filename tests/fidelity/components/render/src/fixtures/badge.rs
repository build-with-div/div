//! The badge fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{Badge, BadgeProps, BadgeVariant};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("badge-default", badge_default, true),
    ("badge-secondary", badge_secondary, true),
    ("badge-destructive", badge_destructive, true),
    ("badge-outline", badge_outline, true),
    ("badge-ghost", badge_ghost, true),
    ("badge-link", badge_link, true),
];

macro_rules! badge_fixture {
    ($name:ident, $variant:ident, $text:literal) => {
        fn $name() -> ViewNode {
            view! {
                <div style:display="flex">
                    <Badge variant={BadgeVariant::$variant}>$text</Badge>
                </div>
            }
        }
    };
}

badge_fixture!(badge_default, Default, "Badge");
badge_fixture!(badge_secondary, Secondary, "Secondary");
badge_fixture!(badge_destructive, Destructive, "Destructive");
badge_fixture!(badge_outline, Outline, "Outline");
badge_fixture!(badge_ghost, Ghost, "Ghost");
badge_fixture!(badge_link, Link, "Link");
