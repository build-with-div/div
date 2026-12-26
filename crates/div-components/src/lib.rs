//! Styled UI components for Div, with headless behavior in [`primitives`].
//!
//! Use the components as `view!` tags. Start a document with [`PRESET`] to
//! install its base rules and theme variables. Components follow the page's
//! theme while they are mounted: `class="dark"` on the root (or on a part of
//! the page) makes them dark, and a changed token such as `--primary` changes
//! them. [`with_theme`] builds components that keep one theme instead.
//!
//! ```
//! use div::prelude::*;
//! use div_components::{Button, ButtonProps, ButtonSize, ButtonVariant, PRESET};
//!
//! # fn main() -> Result<(), Error> {
//! let doc = Document::new(320, 160)?;
//! doc.set_style_preset(PRESET)?;
//! let view = div::with_document(&doc, || view! {
//!     <Button variant={ButtonVariant::Default} size={ButtonSize::Default}
//!             disabled={false} button_type={"button"}>"Save"</Button>
//! });
//! div::mount_view(&doc.body(), view);
//! assert_eq!(doc.body().text_content()?, "Save");
//! # Ok(())
//! # }
//! ```

#![deny(missing_docs)]

mod accordion;
mod alert;
mod alert_dialog;
mod avatar;
mod badge;
mod bool_prop;
mod button;
mod card;
mod checkbox;
#[cfg(test)]
mod closed_window_tests;
#[cfg(test)]
mod closing_menu_tests;
mod collapsible;
mod combobox;
mod command;
mod context_menu;
mod css;
mod dialog;
mod dropdown_menu;
pub mod fonts;
mod form;
mod hover_card;
mod icons;
mod input;
mod label;
mod menubar;
mod motion;
#[cfg(test)]
mod nested_popup_tests;
mod popover;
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
mod slider;
mod states;
mod switch;
mod table;
mod tabs;
#[cfg(test)]
mod test_support;
mod text_field;
mod text_limits;
mod textarea;
mod theme;
mod toast;
mod toggle;
mod tooltip;

pub use alert::{
    Alert, AlertDescription, AlertDescriptionProps, AlertProps, AlertTitle, AlertTitleProps,
    AlertVariant,
};
pub use alert_dialog::{
    AlertDialog, AlertDialogAction, AlertDialogActionProps, AlertDialogCancel,
    AlertDialogCancelProps, AlertDialogContent, AlertDialogContentProps, AlertDialogDescription,
    AlertDialogDescriptionProps, AlertDialogFooter, AlertDialogFooterProps, AlertDialogHeader,
    AlertDialogHeaderProps, AlertDialogMedia, AlertDialogMediaProps, AlertDialogProps,
    AlertDialogSize, AlertDialogTitle, AlertDialogTitleProps, AlertDialogTrigger,
    AlertDialogTriggerProps,
};
pub use avatar::{
    Avatar, AvatarBadge, AvatarBadgeProps, AvatarFallback, AvatarFallbackProps, AvatarGroup,
    AvatarGroupCount, AvatarGroupCountProps, AvatarGroupProps, AvatarImage, AvatarImageProps,
    AvatarProps, AvatarSize, AvatarSource,
};
pub use badge::{Badge, BadgeProps, BadgeVariant};
pub use bool_prop::BoolProp;
pub use button::{Button, ButtonProps, ButtonSize, ButtonVariant};
pub use card::{
    Card, CardAction, CardActionProps, CardContent, CardContentProps, CardDescription,
    CardDescriptionProps, CardFooter, CardFooterProps, CardHeader, CardHeaderProps, CardProps,
    CardTitle, CardTitleProps,
};
pub use checkbox::{Checkbox, CheckboxProps};
pub use combobox::{
    Combobox, ComboboxContent, ComboboxContentProps, ComboboxItem, ComboboxItemProps,
    ComboboxProps, ComboboxTrigger, ComboboxTriggerProps,
};
pub use command::{
    Command, CommandDialog, CommandDialogProps, CommandEmpty, CommandEmptyProps, CommandGroup,
    CommandGroupProps, CommandInput, CommandInputProps, CommandItem, CommandItemProps, CommandList,
    CommandListProps, CommandProps, CommandSeparator, CommandSeparatorProps, CommandShortcut,
    CommandShortcutProps,
};
pub use context_menu::{
    ContextMenu, ContextMenuCheckboxItem, ContextMenuCheckboxItemProps, ContextMenuContent,
    ContextMenuContentProps, ContextMenuGroup, ContextMenuGroupProps, ContextMenuItem,
    ContextMenuItemProps, ContextMenuLabel, ContextMenuLabelProps, ContextMenuProps,
    ContextMenuRadioGroup, ContextMenuRadioGroupProps, ContextMenuRadioItem,
    ContextMenuRadioItemProps, ContextMenuSeparator, ContextMenuSeparatorProps,
    ContextMenuShortcut, ContextMenuShortcutProps, ContextMenuSub, ContextMenuSubContent,
    ContextMenuSubContentProps, ContextMenuSubProps, ContextMenuSubTrigger,
    ContextMenuSubTriggerProps, ContextMenuTrigger, ContextMenuTriggerProps,
};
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
pub use hover_card::{
    HoverCard, HoverCardContent, HoverCardContentProps, HoverCardProps, HoverCardTrigger,
    HoverCardTriggerProps,
};
pub use icons::{Icon, LucideIcon, LucideIconProps};
pub use input::{Input, InputProps};
pub use label::{Label, LabelProps};
pub use menubar::{
    Menubar, MenubarCheckboxItem, MenubarCheckboxItemProps, MenubarContent, MenubarContentProps,
    MenubarGroup, MenubarGroupProps, MenubarItem, MenubarItemProps, MenubarLabel,
    MenubarLabelProps, MenubarMenu, MenubarMenuProps, MenubarProps, MenubarRadioGroup,
    MenubarRadioGroupProps, MenubarRadioItem, MenubarRadioItemProps, MenubarSeparator,
    MenubarSeparatorProps, MenubarShortcut, MenubarShortcutProps, MenubarSub, MenubarSubContent,
    MenubarSubContentProps, MenubarSubProps, MenubarSubTrigger, MenubarSubTriggerProps,
    MenubarTrigger, MenubarTriggerProps,
};
pub use popover::{
    Popover, PopoverContent, PopoverContentProps, PopoverDescription, PopoverDescriptionProps,
    PopoverHeader, PopoverHeaderProps, PopoverProps, PopoverTitle, PopoverTitleProps,
    PopoverTrigger, PopoverTriggerProps,
};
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

/// The theme [`with_theme`] builds with, or [`Theme::LIGHT`] outside it.
///
/// Its colors are fixed. A page's own markup follows the page, as the
/// components do, when it writes `var(--muted-foreground)`.
pub fn current_theme() -> Theme {
    theme::Look::current().theme().unwrap_or(Theme::LIGHT)
}

/// Build views that keep `theme`, whatever the page's own theme is or
/// becomes: a dark sample on a light page, for example.
///
/// Without it components follow the page, as shadcn's do: `class="dark"` on
/// an ancestor makes them dark, and a changed custom property
/// (`--primary`) changes them, mounted or not.
pub fn with_theme<R>(theme: Theme, build: impl FnOnce() -> R) -> R {
    theme::Look::pinned(theme).enter(build)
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

pub use accordion::{
    Accordion, AccordionContent, AccordionContentProps, AccordionItem, AccordionItemProps,
    AccordionProps, AccordionTrigger, AccordionTriggerProps,
};
pub use collapsible::{
    Collapsible, CollapsibleContent, CollapsibleContentProps, CollapsibleProps, CollapsibleTrigger,
    CollapsibleTriggerProps,
};
pub use slider::{Slider, SliderProps};
pub use toggle::{
    Toggle, ToggleGroup, ToggleGroupItem, ToggleGroupItemProps, ToggleGroupProps, ToggleProps,
    ToggleSize, ToggleVariant,
};

mod aspect_ratio;
mod breadcrumb;
mod kbd;
mod landmark_parts;
mod pagination;
mod spinner;
pub use aspect_ratio::{AspectRatio, AspectRatioProps};
pub use breadcrumb::{
    Breadcrumb, BreadcrumbEllipsis, BreadcrumbEllipsisProps, BreadcrumbItem, BreadcrumbItemProps,
    BreadcrumbLink, BreadcrumbLinkProps, BreadcrumbList, BreadcrumbListProps, BreadcrumbPage,
    BreadcrumbPageProps, BreadcrumbProps, BreadcrumbSeparator, BreadcrumbSeparatorProps,
};
pub use kbd::{Kbd, KbdGroup, KbdGroupProps, KbdProps};
pub use pagination::{
    Pagination, PaginationContent, PaginationContentProps, PaginationEllipsis,
    PaginationEllipsisProps, PaginationItem, PaginationItemProps, PaginationLink,
    PaginationLinkProps, PaginationNext, PaginationNextProps, PaginationPrevious,
    PaginationPreviousProps, PaginationProps,
};
pub use spinner::{Spinner, SpinnerProps};

mod resizable;
mod scroll_area;
pub use resizable::{
    ResizableHandle, ResizableHandleProps, ResizableOptions, ResizablePanel, ResizablePanelGroup,
    ResizablePanelGroupProps, ResizablePanelProps, ResizableState,
};
pub use scroll_area::{ScrollArea, ScrollAreaProps, ScrollAxes};

mod navigation_menu;
pub use navigation_menu::{
    NavigationMenu, NavigationMenuContent, NavigationMenuContentProps, NavigationMenuItem,
    NavigationMenuItemProps, NavigationMenuLink, NavigationMenuLinkProps, NavigationMenuList,
    NavigationMenuListProps, NavigationMenuProps, NavigationMenuTrigger,
    NavigationMenuTriggerProps,
};

mod sidebar;
pub use sidebar::{
    Sidebar, SidebarCollapse, SidebarContent, SidebarContentProps, SidebarFooter,
    SidebarFooterProps, SidebarGroup, SidebarGroupLabel, SidebarGroupLabelProps, SidebarGroupProps,
    SidebarHeader, SidebarHeaderProps, SidebarInset, SidebarInsetProps, SidebarMenu,
    SidebarMenuButton, SidebarMenuButtonProps, SidebarMenuItem, SidebarMenuItemProps,
    SidebarMenuProps, SidebarOptions, SidebarProps, SidebarProvider, SidebarProviderProps,
    SidebarSide, SidebarState, SidebarTrigger, SidebarTriggerProps,
};
