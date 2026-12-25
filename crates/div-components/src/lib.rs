//! shadcn/ui components for Div.
//!
//! `div-components` is a working name. Components are written with the
//! public `divui` crate only, with inline styles, until typed style rules
//! and theme tokens land in the engine. Each component's pixels are compared
//! with shadcn/ui rendered by Chromium; see `crates/div-components/README.md` for the
//! harness and `docs/progress/tracks/components.md` for measured results.

mod alert_dialog;
mod avatar;
mod badge;
mod button;
mod card;
mod checkbox;
mod css;
mod dialog;
pub mod fonts;
mod input;
mod label;
pub mod primitives;
mod separator;
mod sheet;
mod states;
mod switch;
mod tabs;
#[cfg(test)]
mod test_support;
mod textarea;
mod theme;

pub use alert_dialog::{
    AlertDialog, AlertDialogAction, AlertDialogActionProps, AlertDialogCancel,
    AlertDialogCancelProps, AlertDialogContent, AlertDialogContentProps, AlertDialogDescription,
    AlertDialogDescriptionProps, AlertDialogFooter, AlertDialogFooterProps, AlertDialogHeader,
    AlertDialogHeaderProps, AlertDialogProps, AlertDialogSize, AlertDialogTitle,
    AlertDialogTitleProps, AlertDialogTrigger, AlertDialogTriggerProps,
};
pub use avatar::{
    Avatar, AvatarBadge, AvatarBadgeProps, AvatarFallback, AvatarFallbackProps, AvatarGroup,
    AvatarGroupCount, AvatarGroupCountProps, AvatarGroupProps, AvatarImage, AvatarImageProps,
    AvatarProps, AvatarSize,
};
pub use badge::{Badge, BadgeProps, BadgeVariant};
pub use button::{Button, ButtonProps, ButtonSize, ButtonVariant};
pub use card::{
    Card, CardAction, CardActionProps, CardContent, CardContentProps, CardDescription,
    CardDescriptionProps, CardFooter, CardFooterProps, CardHeader, CardHeaderProps, CardProps,
    CardTitle, CardTitleProps,
};
pub use checkbox::{Checkbox, CheckboxProps};
pub use dialog::{
    Dialog, DialogClose, DialogCloseProps, DialogContent, DialogContentProps, DialogDescription,
    DialogDescriptionProps, DialogFooter, DialogFooterProps, DialogHeader, DialogHeaderProps,
    DialogProps, DialogTitle, DialogTitleProps, DialogTrigger, DialogTriggerProps,
};
pub use fonts::register_fonts;
pub use input::{Input, InputProps};
pub use label::{Label, LabelProps};
pub use separator::{Orientation, Separator, SeparatorProps};
pub use sheet::{
    Sheet, SheetClose, SheetCloseProps, SheetContent, SheetContentProps, SheetDescription,
    SheetDescriptionProps, SheetFooter, SheetFooterProps, SheetHeader, SheetHeaderProps,
    SheetProps, SheetSide, SheetTitle, SheetTitleProps, SheetTrigger, SheetTriggerProps,
};
pub use switch::{Switch, SwitchProps, SwitchSize};
pub use tabs::{
    Tabs, TabsContent, TabsContentProps, TabsList, TabsListProps, TabsProps, TabsTrigger,
    TabsTriggerProps,
};
pub use textarea::{Textarea, TextareaProps};
pub use theme::{Theme, Token};

use std::cell::Cell;

thread_local! {
    static CURRENT_THEME: Cell<Theme> = const { Cell::new(Theme::LIGHT) };
}

/// The theme components read while they build their views.
///
/// This stands in for the cascade of shadcn's CSS custom properties: the
/// `.dark` class on the root swaps every token at once. It is replaced by
/// typed theme tokens once they exist.
pub fn current_theme() -> Theme {
    CURRENT_THEME.with(Cell::get)
}

/// Build views with `theme` as the current theme, restoring the previous one
/// afterwards.
pub fn with_theme<R>(theme: Theme, build: impl FnOnce() -> R) -> R {
    struct Restore(Theme);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT_THEME.with(|current| current.set(self.0));
        }
    }
    let _restore = Restore(CURRENT_THEME.with(|current| current.replace(theme)));
    build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_theme_restores_the_previous_theme() {
        assert_eq!(current_theme(), Theme::LIGHT);
        let inner = with_theme(Theme::DARK, current_theme);
        assert_eq!(inner, Theme::DARK);
        assert_eq!(current_theme(), Theme::LIGHT);
    }
}
