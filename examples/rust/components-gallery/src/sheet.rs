//! The sheet: one per side, with a form on the right one.

use div::prelude::*;
use div_components::{
    ButtonVariant, Input, InputProps, Sheet, SheetClose, SheetCloseProps, SheetContent,
    SheetContentProps, SheetDescription, SheetDescriptionProps, SheetFooter, SheetFooterProps,
    SheetHeader, SheetHeaderProps, SheetProps, SheetSide, SheetTitle, SheetTitleProps,
    SheetTrigger, SheetTriggerProps,
};

use crate::{row, wide_field};

pub fn section() -> ViewNode {
    row(vec![
        sheet(SheetSide::Right, "Open right"),
        sheet(SheetSide::Left, "Left"),
        sheet(SheetSide::Top, "Top"),
        sheet(SheetSide::Bottom, "Bottom"),
    ])
}

fn sheet(side: SheetSide, label: &'static str) -> ViewNode {
    view! {
        <Sheet>
            <SheetTrigger variant={ButtonVariant::Outline}>{label}</SheetTrigger>
            <SheetContent side={side}>
                <SheetHeader>
                    <SheetTitle>"Edit profile"</SheetTitle>
                    <SheetDescription>
                        "Make changes to your profile here. Click save when you're done."
                    </SheetDescription>
                </SheetHeader>
                <div style:display="grid" style:gap="24px" style:padding="0 16px">
                    {wide_field(
                        "Name",
                        view! {
                            <Input input_type={"text"} placeholder={None}
                                default_value={Some("Ada Lovelace")} disabled={false} invalid={false} />
                        },
                    )}
                </div>
                <SheetFooter>
                    <SheetClose variant={ButtonVariant::Default}>"Save changes"</SheetClose>
                    <SheetClose variant={ButtonVariant::Outline}>"Close"</SheetClose>
                </SheetFooter>
            </SheetContent>
        </Sheet>
    }
}
