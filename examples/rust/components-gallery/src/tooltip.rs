//! Tooltip examples: shadcn's demo (an outline button "Hover" with "Add to
//! library"), then one tooltip on each side.

use div::prelude::*;
use div_components::primitives::tooltip::Side;
use div_components::{
    Button, ButtonProps, ButtonSize, ButtonVariant, Tooltip, TooltipContent, TooltipContentProps,
    TooltipProps, TooltipTrigger, TooltipTriggerProps,
};

fn example(label: &'static str, side: Side, text: &'static str) -> ViewNode {
    view! {
        <Tooltip>
            <TooltipTrigger>
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                    {label}
                </Button>
            </TooltipTrigger>
            <TooltipContent side={side}>
                <p>{text}</p>
            </TooltipContent>
        </Tooltip>
    }
}

/// The tooltip section, with room above it for the tooltips that open there.
pub fn section() -> ViewNode {
    let examples = crate::row(vec![
        example("Hover", Side::Top, "Add to library"),
        example("Top", Side::Top, "Above"),
        example("Right", Side::Right, "To the right"),
        example("Bottom", Side::Bottom, "Below"),
        example("Left", Side::Left, "To the left"),
    ]);
    view! { <div style:padding="32px 0px 0px">{examples}</div> }
}
