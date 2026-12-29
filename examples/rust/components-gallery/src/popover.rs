//! The popover: an outline trigger opening a card with a header and two
//! fields, built from the pinned `popover.tsx` parts.

use div::prelude::*;
use div_components::{
    ButtonVariant, Input, InputProps, Label, LabelProps, Popover, PopoverContent,
    PopoverContentProps, PopoverDescription, PopoverDescriptionProps, PopoverHeader,
    PopoverHeaderProps, PopoverProps, PopoverTitle, PopoverTitleProps, PopoverTrigger,
    PopoverTriggerProps,
};

fn field(id: &'static str, label: &'static str, value: &'static str) -> ViewNode {
    let id = div_components::primitives::id::unique_id(id);
    view! {
        <div
            style:display="grid"
            style:grid-template-columns="repeat(3, minmax(0, 1fr))"
            style:align-items="center"
            style:gap="16px"
        >
            <Label html_for={id.clone()}>{label}</Label>
            // shadcn's demo puts `col-span-2` on the Input, whose own
            // `min-w-0` then applies to the grid item.
            <div style:grid-column="span 2 / span 2" style:min-width="0">
                <Input input_type={"text"} id={id} default_value={Some(value)} />
            </div>
        </div>
    }
}

pub fn section() -> ViewNode {
    crate::row(vec![view! {
        <Popover>
            <PopoverTrigger variant={ButtonVariant::Outline}>"Open popover"</PopoverTrigger>
            <PopoverContent>
                <div style:display="grid" style:gap="16px">
                    <PopoverHeader>
                        <PopoverTitle>"Dimensions"</PopoverTitle>
                        <PopoverDescription>"Set the dimensions for the layer."</PopoverDescription>
                    </PopoverHeader>
                    <div style:display="grid" style:gap="8px">
                        {field("popover-width", "Width", "100%")}
                        {field("popover-height", "Height", "25px")}
                    </div>
                </div>
            </PopoverContent>
        </Popover>
    }])
}
