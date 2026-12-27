//! Card with an opt-in title limit, using the same utility as Alert.

use div::prelude::*;
use div_components::{
    Card, CardDescription, CardDescriptionProps, CardHeader, CardHeaderProps, CardProps, CardTitle,
    CardTitleProps,
};

/// A card with a long title limited to two lines.
pub fn section() -> ViewNode {
    view! {
        <Card css={&[("width", "224px")]}>
            <CardHeader>
                <CardTitle line_clamp={Some(2)}>
                    "A long card title that uses a two-line limit without changing the description below it"
                </CardTitle>
                <CardDescription>"The title ends with an ellipsis."</CardDescription>
            </CardHeader>
        </Card>
    }
}
