//! shadcn/ui components for Div.
//!
//! `div-components` is a working name. Components are written with the
//! public `divui` crate only, with inline styles, until typed style rules
//! and theme tokens land in the engine. Each component's pixels are compared
//! with shadcn/ui rendered by Chromium; see `crates/div-components/README.md` for the
//! harness and `docs/progress/tracks/components.md` for measured results.

mod alert;
mod alert_dialog;
mod avatar;
mod badge;
mod button;
mod card;
mod checkbox;
mod css;
mod dialog;
mod dropdown_menu;
pub mod fonts;
mod form;
mod icons;
mod input;
mod label;
mod preset;
pub mod primitives;
mod progress;
mod radio_group;
mod select;
#[cfg(test)]
mod select_none_tests;
mod separator;
mod sheet;
mod skeleton;
mod states;
mod switch;
mod table;
mod tabs;
#[cfg(test)]
mod test_support;
mod text_limits;
mod textarea;
mod theme;
mod toast;
mod tooltip;

pub use alert::{
    Alert, AlertDescription, AlertDescriptionProps, AlertProps, AlertTitle, AlertTitleProps,
    AlertVariant,
};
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
    AvatarProps, AvatarSize, AvatarSource,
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
pub use dropdown_menu::{
    DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuCheckboxItemProps, DropdownMenuContent,
    DropdownMenuContentProps, DropdownMenuGroup, DropdownMenuGroupProps, DropdownMenuItem,
    DropdownMenuItemProps, DropdownMenuItemVariant, DropdownMenuLabel, DropdownMenuLabelProps,
    DropdownMenuProps, DropdownMenuRadioGroup, DropdownMenuRadioGroupProps, DropdownMenuRadioItem,
    DropdownMenuRadioItemProps, DropdownMenuSeparator, DropdownMenuSeparatorProps,
    DropdownMenuShortcut, DropdownMenuShortcutProps, DropdownMenuSub, DropdownMenuSubContent,
    DropdownMenuSubContentProps, DropdownMenuSubProps, DropdownMenuSubTrigger,
    DropdownMenuSubTriggerProps, DropdownMenuTrigger, DropdownMenuTriggerProps,
};
pub use fonts::register_fonts;
pub use form::{
    validate, Field, FieldContent, FieldContentProps, FieldDescription, FieldDescriptionProps,
    FieldError, FieldErrorProps, FieldLabel, FieldLabelProps, FieldOrientation, FieldProps, Form,
    FormProps, FormState, Validate,
};
pub use icons::{Icon, LucideIcon, LucideIconProps};
pub use input::{Input, InputProps};
pub use label::{Label, LabelProps};
pub use preset::PRESET;
pub use progress::{Progress, ProgressProps};
pub use radio_group::{RadioGroup, RadioGroupItem, RadioGroupItemProps, RadioGroupProps};
pub use select::{
    Select, SelectContent, SelectContentProps, SelectGroup, SelectGroupProps, SelectItem,
    SelectItemProps, SelectLabel, SelectLabelProps, SelectPosition, SelectProps, SelectSeparator,
    SelectSeparatorProps, SelectSize, SelectTrigger, SelectTriggerProps, SelectValue,
    SelectValueProps,
};
pub use separator::{Orientation, Separator, SeparatorProps};
pub use sheet::{
    Sheet, SheetClose, SheetCloseProps, SheetContent, SheetContentProps, SheetDescription,
    SheetDescriptionProps, SheetFooter, SheetFooterProps, SheetHeader, SheetHeaderProps,
    SheetProps, SheetSide, SheetTitle, SheetTitleProps, SheetTrigger, SheetTriggerProps,
};
pub use skeleton::{Skeleton, SkeletonProps};
pub use switch::{Switch, SwitchProps, SwitchSize};
pub use table::{
    Table, TableBody, TableBodyProps, TableCaption, TableCaptionProps, TableCell, TableCellProps,
    TableFooter, TableFooterProps, TableHead, TableHeadProps, TableHeader, TableHeaderProps,
    TableProps, TableRow, TableRowProps,
};
pub use tabs::{
    Tabs, TabsContent, TabsContentProps, TabsList, TabsListProps, TabsProps, TabsTrigger,
    TabsTriggerProps,
};
pub use textarea::{Textarea, TextareaProps};
pub use theme::{Theme, Token};
pub use toast::{toast, ToastAction, ToastOptions, Toaster, ToasterPosition, ToasterProps, Toasts};
pub use tooltip::{
    Tooltip, TooltipContent, TooltipContentProps, TooltipProps, TooltipTrigger, TooltipTriggerProps,
};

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
