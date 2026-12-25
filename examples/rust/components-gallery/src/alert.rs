//! Alert examples: shadcn's default "Heads up!" alert and a destructive one.

use div::prelude::*;
use div_components::{
    Alert, AlertDescription, AlertDescriptionProps, AlertProps, AlertTitle, AlertTitleProps,
    AlertVariant,
};

/// The alert examples, in shadcn's demo column: `grid w-full max-w-xl
/// items-start gap-4`.
pub fn section() -> ViewNode {
    view! {
        <div
            style:display="grid"
            style:width="100%"
            style:max-width="576px"
            style:align-items="start"
            style:gap="16px"
        >
            <Alert variant={AlertVariant::Default}>
                <AlertTitle>"Heads up!"</AlertTitle>
                <AlertDescription>
                    "You can add components and dependencies to your app using the cli."
                </AlertDescription>
            </Alert>
            <Alert variant={AlertVariant::Destructive}>
                <AlertTitle>"Error"</AlertTitle>
                <AlertDescription>
                    <p>"Your session has expired. Please log in again."</p>
                </AlertDescription>
            </Alert>
        </div>
    }
}
