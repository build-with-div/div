//! The card fixtures of `tests/fidelity/components/reference/fixtures.tsx`.

use div::prelude::*;
use div_components::{
    Card, CardAction, CardActionProps, CardContent, CardContentProps, CardDescription,
    CardDescriptionProps, CardFooter, CardFooterProps, CardHeader, CardHeaderProps, CardProps,
    CardTitle, CardTitleProps,
};

use super::Fixture;

/// The fixtures, in the order of fixtures.tsx, with whether each draws
/// text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("card-basic", card_basic, true),
    ("card-action", card_action, true),
];

/// `className="w-full max-w-sm"` on the example card.
const EXAMPLE_CARD: &[(&str, &str)] = &[("width", "100%"), ("max-width", "384px")];

fn card_basic() -> ViewNode {
    view! {
        <Card css={EXAMPLE_CARD}>
            <CardHeader>
                <CardTitle>"Card Title"</CardTitle>
                <CardDescription>"Card Description"</CardDescription>
            </CardHeader>
            <CardContent>
                <p>"Card Content"</p>
            </CardContent>
            <CardFooter>
                <p>"Card Footer"</p>
            </CardFooter>
        </Card>
    }
}

fn card_action() -> ViewNode {
    view! {
        <Card css={EXAMPLE_CARD}>
            <CardHeader>
                <CardTitle>"Card Title"</CardTitle>
                <CardDescription>"Card Description"</CardDescription>
                <CardAction>"Card Action"</CardAction>
            </CardHeader>
            <CardContent>
                <p>"Card Content"</p>
            </CardContent>
            <CardFooter>
                <p>"Card Footer"</p>
            </CardFooter>
        </Card>
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// The card header auto-places its title and description from the first
    /// grid cell, beside the action placed at column 2, rows 1 and 2.
    /// Chromium 147's rects at 1x (`legacy-800x600@1`, measured by the
    /// components track at `main` 154d0a72): the header is 44 px tall, the
    /// title starts at y = 41 and the description at y = 65. Div placed the
    /// title in row 2 until grid auto-placement stopped moving its cursor
    /// past explicitly placed items.
    #[test]
    fn the_card_header_places_its_title_in_the_first_row() {
        for fixture in ["card-action-light", "card-action-dark"] {
            let value = geometry(fixture, 800.0, 600.0, 1.0).unwrap();
            let rect = |slot: &str| -> [f64; 4] {
                let found = value["boxes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|b| b["slot"] == slot)
                    .unwrap_or_else(|| panic!("{fixture}: no `{slot}` box"));
                serde_json::from_value(found["rect"].clone()).unwrap()
            };
            let header = rect("card-header");
            assert_eq!([header[1], header[3]], [41.0, 44.0], "{fixture} header");
            assert_eq!(rect("card-title")[1], 41.0, "{fixture} title");
            assert_eq!(rect("card-description")[1], 65.0, "{fixture} description");
        }
    }
}
