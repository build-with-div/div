//! The alert dialog: a confirmation in each size, the small one with a
//! media icon.

use div::prelude::*;
use div_components::{
    AlertDialog, AlertDialogAction, AlertDialogActionProps, AlertDialogCancel,
    AlertDialogCancelProps, AlertDialogContent, AlertDialogContentProps, AlertDialogDescription,
    AlertDialogDescriptionProps, AlertDialogFooter, AlertDialogFooterProps, AlertDialogHeader,
    AlertDialogHeaderProps, AlertDialogMedia, AlertDialogMediaProps, AlertDialogProps,
    AlertDialogSize, AlertDialogTitle, AlertDialogTitleProps, AlertDialogTrigger,
    AlertDialogTriggerProps, ButtonVariant, Icon, LucideIcon, LucideIconProps,
};

use crate::row;

pub fn section() -> ViewNode {
    row(vec![confirm(), delete()])
}

fn confirm() -> ViewNode {
    view! {
        <AlertDialog>
            <AlertDialogTrigger variant={ButtonVariant::Outline}>"Show Dialog"</AlertDialogTrigger>
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>"Are you absolutely sure?"</AlertDialogTitle>
                    <AlertDialogDescription>
                        "This action cannot be undone. This will permanently delete your account from our servers."
                    </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>"Cancel"</AlertDialogCancel>
                    <AlertDialogAction>"Continue"</AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    }
}

fn delete() -> ViewNode {
    view! {
        <AlertDialog>
            <AlertDialogTrigger variant={ButtonVariant::Destructive}>"Delete chat"</AlertDialogTrigger>
            <AlertDialogContent size={AlertDialogSize::Sm}>
                <AlertDialogHeader>
                    <AlertDialogMedia>
                        <LucideIcon icon={Icon::TriangleAlert}/>
                    </AlertDialogMedia>
                    <AlertDialogTitle>"Delete chat?"</AlertDialogTitle>
                    <AlertDialogDescription>"This permanently deletes the chat."</AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>"Cancel"</AlertDialogCancel>
                    <AlertDialogAction variant={ButtonVariant::Destructive}>"Delete"</AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    }
}
