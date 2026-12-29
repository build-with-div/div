//! Dropdown Menu examples: shadcn's usage example (an outline "Open"
//! button over a "My Account" group, a separator and a second group) with a
//! shortcut, a disabled item, a checkbox item, a radio group and a
//! destructive item; and a menu aligned at the end of its trigger.

use std::rc::Rc;

#[path = "menu_feedback.rs"]
mod menu_feedback;

use div::prelude::*;
use div_components::primitives::Align;
use div_components::{
    Button, ButtonProps, ButtonSize, ButtonVariant, DropdownMenu, DropdownMenuCheckboxItem,
    DropdownMenuCheckboxItemProps, DropdownMenuContent, DropdownMenuContentProps,
    DropdownMenuGroup, DropdownMenuGroupProps, DropdownMenuItem, DropdownMenuItemProps,
    DropdownMenuItemVariant, DropdownMenuLabel, DropdownMenuLabelProps, DropdownMenuProps,
    DropdownMenuRadioGroup, DropdownMenuRadioGroupProps, DropdownMenuRadioItem,
    DropdownMenuRadioItemProps, DropdownMenuSeparator, DropdownMenuSeparatorProps,
    DropdownMenuShortcut, DropdownMenuShortcutProps, DropdownMenuSub, DropdownMenuSubContent,
    DropdownMenuSubContentProps, DropdownMenuSubProps, DropdownMenuSubTrigger,
    DropdownMenuSubTriggerProps, DropdownMenuTrigger, DropdownMenuTriggerProps,
};

/// The examples, with the last item chosen shown beside them.
pub fn section() -> ViewNode {
    let chosen = create_signal(String::from("nothing yet"));
    let choose = move |name| menu_feedback::choose(chosen, name);
    let position = create_signal(String::from("bottom"));
    let on_position: Rc<dyn Fn(String)> = Rc::new(move |value| position.set(value));
    crate::row(vec![
        view! {
            <DropdownMenu>
                <DropdownMenuTrigger>
                    <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                        "Open"
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent>
                    <DropdownMenuGroup>
                        <DropdownMenuLabel>"My Account"</DropdownMenuLabel>
                        <DropdownMenuItem on_select={choose("Profile")}>
                            "Profile"
                            <DropdownMenuShortcut>"⇧⌘P"</DropdownMenuShortcut>
                        </DropdownMenuItem>
                        <DropdownMenuItem on_select={choose("Billing")}>
                            "Billing"
                            <DropdownMenuShortcut>"⌘B"</DropdownMenuShortcut>
                        </DropdownMenuItem>
                    </DropdownMenuGroup>
                    <DropdownMenuSeparator />
                    <DropdownMenuGroup>
                        <DropdownMenuItem on_select={choose("Team")}>"Team"</DropdownMenuItem>
                        <DropdownMenuSub>
                            <DropdownMenuSubTrigger>"Invite users"</DropdownMenuSubTrigger>
                            <DropdownMenuSubContent>
                                <DropdownMenuItem on_select={choose("Email")}>"Email"</DropdownMenuItem>
                                <DropdownMenuItem on_select={choose("Message")}>"Message"</DropdownMenuItem>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem on_select={choose("More...")}>"More..."</DropdownMenuItem>
                            </DropdownMenuSubContent>
                        </DropdownMenuSub>
                        <DropdownMenuItem disabled={true}>"Subscription"</DropdownMenuItem>
                    </DropdownMenuGroup>
                    <DropdownMenuSeparator />
                    <DropdownMenuCheckboxItem default_checked={true}>
                        "Status Bar"
                    </DropdownMenuCheckboxItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuLabel inset={true}>"Panel Position"</DropdownMenuLabel>
                    <DropdownMenuRadioGroup
                        value={position}
                        on_value_change={on_position}
                    >
                        <DropdownMenuRadioItem value={"top"}>"Top"</DropdownMenuRadioItem>
                        <DropdownMenuRadioItem value={"bottom"}>"Bottom"</DropdownMenuRadioItem>
                        <DropdownMenuRadioItem value={"right"} disabled={true}>
                            "Right"
                        </DropdownMenuRadioItem>
                    </DropdownMenuRadioGroup>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                        variant={DropdownMenuItemVariant::Destructive}
                        on_select={choose("Log out")}
                    >
                        "Log out"
                        <DropdownMenuShortcut>"⇧⌘Q"</DropdownMenuShortcut>
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        },
        view! {
            <DropdownMenu>
                <DropdownMenuTrigger>
                    <Button variant={ButtonVariant::Secondary} size={ButtonSize::Sm} disabled={false}>
                        "Aligned at the end"
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align={Align::End}>
                    <DropdownMenuItem inset={true} on_select={choose("Inset item")}>
                        "Inset item"
                    </DropdownMenuItem>
                    <DropdownMenuItem on_select={choose("Plain item")}>"Plain item"</DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        },
        view! {
            <span style:font-size="14px">
                "Chosen: " {chosen.get()} ", panel: " {position.get()}
            </span>
        },
    ])
}
