//! The hover card: a link-style trigger whose card shows a profile after
//! the pointer rests on it, built from the pinned `hover-card.tsx` parts.

use div::prelude::*;
use div_components::{
    Avatar, AvatarFallback, AvatarFallbackProps, AvatarProps, Button, ButtonProps, ButtonSize,
    ButtonVariant, HoverCard, HoverCardContent, HoverCardContentProps, HoverCardProps,
    HoverCardTrigger, HoverCardTriggerProps,
};

pub fn section() -> ViewNode {
    let muted = div_components::current_theme().muted_foreground.css();
    crate::row(vec![view! {
        <HoverCard>
            <HoverCardTrigger>
                <Button variant={ButtonVariant::Link} size={ButtonSize::Default} disabled={false}>"@div"</Button>
            </HoverCardTrigger>
            <HoverCardContent>
                <div style:display="flex" style:justify-content="space-between" style:gap="16px">
                    <Avatar>
                        <AvatarFallback>"DV"</AvatarFallback>
                    </Avatar>
                    <div style:display="flex" style:flex-direction="column" style:gap="4px">
                        <h4 style:margin="0" style:font-size="14px" style:line-height="20px" style:font-weight="600">"@div"</h4>
                        <p style:margin="0" style:font-size="14px" style:line-height="20px">
                            "A UI framework that renders the web platform natively."
                        </p>
                        <div style:font-size="12px" style:line-height="16px" style:color={muted}>
                            "Joined December 2026"
                        </div>
                    </div>
                </div>
            </HoverCardContent>
        </HoverCard>
    }])
}
