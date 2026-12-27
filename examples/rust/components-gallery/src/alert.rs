//! Alert examples, after shadcn's demo: a success alert with an icon, one
//! with only a title, a plain "Heads up!" and a destructive one. (The demo's
//! popcorn and circle-alert icons are not among the bundled Lucide icons;
//! info and triangle-alert stand in.)

use div::prelude::*;
use div_components::{
    Alert, AlertDescription, AlertDescriptionProps, AlertProps, AlertTitle, AlertTitleProps,
    AlertVariant, Icon, LucideIcon, LucideIconProps,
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
                <LucideIcon icon={Icon::CircleCheck} />
                <AlertTitle>"Success! Your changes have been saved"</AlertTitle>
                <AlertDescription>
                    "This is an alert with icon, title and description."
                </AlertDescription>
            </Alert>
            <Alert variant={AlertVariant::Default}>
                <LucideIcon icon={Icon::Info} />
                <AlertTitle>"This long alert has a title and an icon, but no description. Once the title runs out of room, the rest is replaced by an ellipsis."</AlertTitle>
            </Alert>
            <Alert variant={AlertVariant::Default}>
                <AlertTitle>"Heads up!"</AlertTitle>
                <AlertDescription>
                    "You can add components and dependencies to your app using the cli."
                </AlertDescription>
            </Alert>
            <Alert variant={AlertVariant::Destructive}>
                <LucideIcon icon={Icon::TriangleAlert} />
                <AlertTitle>"Unable to process your payment."</AlertTitle>
                <AlertDescription>
                    <p>"Please verify your billing information and try again."</p>
                </AlertDescription>
            </Alert>
        </div>
    }
}
