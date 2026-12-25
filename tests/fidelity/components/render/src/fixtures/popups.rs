//! The popup fixtures, closed and open: the Div side of the static pages
//! the temporary runner workflow builds from
//! `tests/fidelity/components/reference/popups/fixtures.tsx` (branch
//! components/popups-reference-tmp). Each fixture here builds the same
//! parts with the same text. Popups placed next to a trigger are aligned
//! so that their place follows from the classes alone. The page puts
//! Chrome's popup at that fixed anchor, and Div must place its own there.

use div::prelude::*;
use div_components::primitives::tooltip::Side;
use div_components::primitives::{
    Align, DialogOptions, DialogState, HoverCardOptions, HoverCardState, MenuOptions, MenuState,
    PopoverOptions, PopoverState, SelectOptions, SelectState, TooltipOptions, TooltipState,
};
use div_components::*;

use super::Fixture;

/// The fixtures, closed then open, in the order of the popup fixtures,
/// with whether each draws text.
pub(crate) const FIXTURES: &[(&str, Fixture, bool)] = &[
    ("popup-dialog-closed", || dialog(false), true),
    ("popup-dialog-open", || dialog(true), true),
    ("popup-alert-dialog-closed", || alert_dialog(false), true),
    ("popup-alert-dialog-open", || alert_dialog(true), true),
    ("popup-sheet-closed", || sheet(false), true),
    ("popup-sheet-open", || sheet(true), true),
    ("popup-popover-closed", || popover(false), true),
    ("popup-popover-open", || popover(true), true),
    ("popup-hover-card-closed", || hover_card(false), true),
    ("popup-hover-card-open", || hover_card(true), true),
    ("popup-dropdown-menu-closed", || dropdown_menu(false), true),
    ("popup-dropdown-menu-open", || dropdown_menu(true), true),
    ("popup-menubar-closed", || menubar(false), true),
    ("popup-menubar-open", || menubar(true), true),
    ("popup-select-closed", || select(false), true),
    ("popup-select-open", || select(true), true),
    ("popup-tooltip-closed", || tooltip(false), true),
    ("popup-tooltip-open", || tooltip(true), true),
    ("popup-context-menu-closed", context_menu, true),
    ("popup-context-menu-open", context_menu, true),
];

/// The popup trace fixtures of `popup-traces.json`, closed at the start.
pub(crate) const TRACE_FIXTURES: &[(&str, Fixture)] = &[("popup-dialog", || dialog(false))];

/// Fixtures opened by a secondary click at a viewport point after mounting.
pub(crate) const CONTEXT_CLICKS: &[(&str, (f32, f32))] =
    &[("popup-context-menu-open", (100.0, 60.0))];

fn dialog(open: bool) -> ViewNode {
    let state = DialogState::new(DialogOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <Dialog state={state}>
            <DialogTrigger variant={ButtonVariant::Outline}>"Edit Profile"</DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>"Edit profile"</DialogTitle>
                    <DialogDescription>"Make changes to your profile here."</DialogDescription>
                </DialogHeader>
                <DialogFooter>
                    <DialogClose variant={ButtonVariant::Outline}>"Cancel"</DialogClose>
                    <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                        "Save changes"
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    }
}

fn alert_dialog(open: bool) -> ViewNode {
    let state = DialogState::new(DialogOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <AlertDialog state={state}>
            <AlertDialogTrigger variant={ButtonVariant::Outline}>"Show Dialog"</AlertDialogTrigger>
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>"Are you absolutely sure?"</AlertDialogTitle>
                    <AlertDialogDescription>"This action cannot be undone."</AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>"Cancel"</AlertDialogCancel>
                    <AlertDialogAction>"Continue"</AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    }
}

fn sheet(open: bool) -> ViewNode {
    let state = DialogState::new(DialogOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <Sheet state={state}>
            <SheetTrigger variant={ButtonVariant::Outline}>"Open"</SheetTrigger>
            <SheetContent>
                <SheetHeader>
                    <SheetTitle>"Edit profile"</SheetTitle>
                    <SheetDescription>"Make changes to your profile here."</SheetDescription>
                </SheetHeader>
                <SheetFooter>
                    <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                        "Save changes"
                    </Button>
                </SheetFooter>
            </SheetContent>
        </Sheet>
    }
}

fn popover(open: bool) -> ViewNode {
    let state = PopoverState::new(PopoverOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <Popover state={state}>
            <PopoverTrigger variant={ButtonVariant::Outline}>"Open popover"</PopoverTrigger>
            <PopoverContent align={Align::Start}>
                <PopoverHeader>
                    <PopoverTitle>"Dimensions"</PopoverTitle>
                    <PopoverDescription>"Set the dimensions for the layer."</PopoverDescription>
                </PopoverHeader>
            </PopoverContent>
        </Popover>
    }
}

/// `text-sm` text with Tailwind's preflight margins.
fn text(
    tag: &'static str,
    weight: &'static str,
    margin_top: &'static str,
    words: &'static str,
) -> ViewNode {
    let element = Element::create(&current_document(), tag).expect("create the text");
    element
        .set_attribute(
            "style",
            &format!(
                "margin: {margin_top} 0 0 0; font-size: 14px; line-height: 20px; font-weight: {weight}"
            ),
        )
        .expect("style the text");
    element.create_text_child(words).expect("hold the words");
    ViewNode::Element(element)
}

fn hover_card(open: bool) -> ViewNode {
    let state = HoverCardState::new(HoverCardOptions {
        default_open: open,
        ..Default::default()
    });
    // `<div className="space-y-1">`: the second line 4px below the first.
    view! {
        <HoverCard state={state}>
            <HoverCardTrigger>
                <Button variant={ButtonVariant::Link} size={ButtonSize::Default} disabled={false}>"@nextjs"</Button>
            </HoverCardTrigger>
            <HoverCardContent align={Align::Start}>
                <div>
                    {text("h4", "600", "0px", "@nextjs")}
                    {text("p", "400", "4px", "The React Framework.")}
                </div>
            </HoverCardContent>
        </HoverCard>
    }
}

fn dropdown_menu(open: bool) -> ViewNode {
    let state = MenuState::new(MenuOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <DropdownMenu state={state}>
            <DropdownMenuTrigger>
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>"Open"</Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align={Align::Start}>
                <DropdownMenuLabel>"My Account"</DropdownMenuLabel>
                <DropdownMenuItem>"Profile"<DropdownMenuShortcut>"⇧⌘P"</DropdownMenuShortcut></DropdownMenuItem>
                <DropdownMenuItem>"Billing"</DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuCheckboxItem default_checked={true}>"Status Bar"</DropdownMenuCheckboxItem>
                <DropdownMenuItem variant={DropdownMenuItemVariant::Destructive}>"Log out"</DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    }
}

fn context_menu() -> ViewNode {
    let theme = current_theme();
    // `flex h-[150px] w-[300px] items-center justify-center rounded-md
    // border border-dashed text-sm`.
    let area = Element::create(&current_document(), "span").expect("create the area");
    area.set_attribute(
        "style",
        &format!(
            "box-sizing: border-box; display: flex; height: 150px; width: 300px; align-items: center; \
             justify-content: center; border-radius: {}px; border: 1px dashed {}; \
             font-size: 14px; line-height: 20px",
            theme.radius * 0.8,
            theme.border.css()
        ),
    )
    .expect("style the area");
    area.create_text_child("Right click here")
        .expect("hold the words");
    view! {
        <ContextMenu>
            <ContextMenuTrigger>{ViewNode::Element(area)}</ContextMenuTrigger>
            <ContextMenuContent>
                <ContextMenuItem>"Back"<ContextMenuShortcut>"⌘["</ContextMenuShortcut></ContextMenuItem>
                <ContextMenuItem disabled={true}>"Forward"</ContextMenuItem>
                <ContextMenuSeparator />
                <ContextMenuItem>"Reload"</ContextMenuItem>
            </ContextMenuContent>
        </ContextMenu>
    }
}

fn menubar(open: bool) -> ViewNode {
    let file = create_signal(open);
    view! {
        <Menubar>
            <MenubarMenu open={file}>
                <MenubarTrigger>"File"</MenubarTrigger>
                <MenubarContent>
                    <MenubarItem>"New Tab"<MenubarShortcut>"⌘T"</MenubarShortcut></MenubarItem>
                    <MenubarItem>"New Window"</MenubarItem>
                    <MenubarSeparator />
                    <MenubarItem>"Print"</MenubarItem>
                </MenubarContent>
            </MenubarMenu>
            <MenubarMenu>
                <MenubarTrigger>"Edit"</MenubarTrigger>
            </MenubarMenu>
        </Menubar>
    }
}

fn select(open: bool) -> ViewNode {
    let state = SelectState::new(SelectOptions {
        default_open: open,
        ..Default::default()
    });
    view! {
        <Select state={state}>
            <SelectTrigger width={"180px"}>
                <SelectValue placeholder={"Select a fruit"} />
            </SelectTrigger>
            <SelectContent position={SelectPosition::Popper}>
                <SelectGroup>
                    <SelectLabel>"Fruits"</SelectLabel>
                    <SelectItem value={"apple"}>"Apple"</SelectItem>
                    <SelectItem value={"banana"}>"Banana"</SelectItem>
                    <SelectItem value={"grapes"} disabled={true}>"Grapes"</SelectItem>
                </SelectGroup>
            </SelectContent>
        </Select>
    }
}

fn tooltip(open: bool) -> ViewNode {
    let state = TooltipState::new(TooltipOptions {
        default_open: open,
        ..Default::default()
    });
    // `flex h-9 w-[120px] items-center text-sm`, and a `w-[96px]` label:
    // the content is as wide as the trigger, so centred is aligned.
    let trigger = Element::create(&current_document(), "span").expect("create the trigger");
    trigger
        .set_attribute(
            "style",
            "display: flex; height: 36px; width: 120px; align-items: center; \
             font-size: 14px; line-height: 20px",
        )
        .expect("style the trigger");
    trigger.create_text_child("Hover").expect("hold the words");
    let label = Element::create(&current_document(), "p").expect("create the label");
    label
        .set_attribute("style", "margin: 0; width: 96px")
        .expect("style the label");
    label
        .create_text_child("Add to library")
        .expect("hold the words");
    view! {
        <Tooltip state={state}>
            <TooltipTrigger>{ViewNode::Element(trigger)}</TooltipTrigger>
            <TooltipContent side={Side::Bottom}>{ViewNode::Element(label)}</TooltipContent>
        </Tooltip>
    }
}
