//! The dialog: a profile form, and a notice that closes from its footer.

use div::prelude::*;
use div_components::{
    Button, ButtonProps, ButtonSize, ButtonVariant, Dialog, DialogClose, DialogCloseProps,
    DialogContent, DialogContentProps, DialogDescription, DialogDescriptionProps, DialogFooter,
    DialogFooterProps, DialogHeader, DialogHeaderProps, DialogProps, DialogTitle, DialogTitleProps,
    DialogTrigger, DialogTriggerProps, Input, InputProps,
};

use crate::{row, wide_field};

pub fn section() -> ViewNode {
    row(vec![profile(), notice()])
}

fn profile() -> ViewNode {
    view! {
        <Dialog>
            <DialogTrigger variant={ButtonVariant::Outline}>"Edit profile"</DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>"Edit profile"</DialogTitle>
                    <DialogDescription>
                        "Make changes to your profile here. Click save when you're done."
                    </DialogDescription>
                </DialogHeader>
                <div style:display="grid" style:gap="16px">
                    {wide_field(
                        "Name",
                        view! {
                            <Input input_type={"text"} placeholder={None}
                                default_value={Some("Ada Lovelace")} disabled={false} invalid={false} />
                        },
                    )}
                    {wide_field(
                        "Username",
                        view! {
                            <Input input_type={"text"} placeholder={None}
                                default_value={Some("@ada")} disabled={false} invalid={false} />
                        },
                    )}
                </div>
                <DialogFooter>
                    <DialogClose variant={ButtonVariant::Outline}>"Cancel"</DialogClose>
                    <DialogClose variant={ButtonVariant::Default}>"Save changes"</DialogClose>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    }
}

fn notice() -> ViewNode {
    view! {
        <Dialog>
            <DialogTrigger variant={ButtonVariant::Secondary} size={ButtonSize::Sm}>
                "Show notice"
            </DialogTrigger>
            <DialogContent show_close_button={false}>
                <DialogHeader>
                    <DialogTitle>"Saved"</DialogTitle>
                    <DialogDescription>"Your changes are saved."</DialogDescription>
                </DialogHeader>
                <DialogFooter show_close_button={true}>
                    <Button variant={ButtonVariant::Ghost} size={ButtonSize::Default} disabled={true}>
                        "Undo"
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    }
}
