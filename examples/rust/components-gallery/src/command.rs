//! The command menu: a bordered command with suggestions and settings,
//! built from the pinned `command.tsx` parts. Its list keeps the pinned
//! `h-full` root, which Div lays out 0px tall in an auto-height parent
//! (an engine gap, reported). Below it, a button opens the same command in
//! a `CommandDialog`.

use div::prelude::*;
use div_components::primitives::{DialogOptions, DialogState};
use div_components::{
    Button, ButtonProps, ButtonSize, ButtonVariant, Command, CommandDialog, CommandDialogProps,
    CommandEmpty, CommandEmptyProps, CommandGroup, CommandGroupProps, CommandInput,
    CommandInputProps, CommandItem, CommandItemProps, CommandList, CommandListProps, CommandProps,
    CommandSeparator, CommandSeparatorProps, CommandShortcut, CommandShortcutProps,
};

pub fn section() -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap="24px" style:align-items="flex-start">
            {menu()}
            {palette()}
        </div>
    }
}

/// The command palette: a `CommandDialog`, opened by the button.
fn palette() -> ViewNode {
    let dialog = DialogState::new(DialogOptions::default());
    let opener = dialog.clone();
    view! {
        <div>
            <span on:click={move |_| opener.set_open(true)}>
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                    "Open the command palette"
                </Button>
            </span>
            <CommandDialog state={dialog}>
                <CommandInput placeholder={"Type a command or search..."} />
                <CommandList>
                    <CommandEmpty>"No results found."</CommandEmpty>
                    <CommandGroup heading={"Suggestions"}>
                        <CommandItem value={"Calendar"}>"Calendar"</CommandItem>
                        <CommandItem value={"Search Emoji"}>"Search Emoji"</CommandItem>
                        <CommandItem value={"Calculator"}>"Calculator"</CommandItem>
                    </CommandGroup>
                    <CommandSeparator />
                    <CommandGroup heading={"Settings"}>
                        <CommandItem value={"Profile"}>"Profile"<CommandShortcut>"⌘P"</CommandShortcut></CommandItem>
                        <CommandItem value={"Billing"}>"Billing"<CommandShortcut>"⌘B"</CommandShortcut></CommandItem>
                        <CommandItem value={"Settings"}>"Settings"<CommandShortcut>"⌘S"</CommandShortcut></CommandItem>
                    </CommandGroup>
                </CommandList>
            </CommandDialog>
        </div>
    }
}

/// The bordered command menu.
fn menu() -> ViewNode {
    let theme = div_components::current_theme();
    // `rounded-lg border shadow-md md:min-w-[450px]`.
    view! {
        <div
            style:width="450px"
            style:border-radius={format!("{}px", theme.radius)}
            style:border-width="1px"
            style:border-style="solid"
            style:border-color={theme.border.css()}
            style:overflow="hidden"
            style:box-shadow="0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)"
        >
            <Command>
                <CommandInput placeholder={"Type a command or search..."} />
                <CommandList>
                    <CommandEmpty>"No results found."</CommandEmpty>
                    <CommandGroup heading={"Suggestions"}>
                        <CommandItem value={"Calendar"}>"Calendar"</CommandItem>
                        <CommandItem value={"Search Emoji"}>"Search Emoji"</CommandItem>
                        <CommandItem value={"Calculator"} disabled={true}>"Calculator"</CommandItem>
                    </CommandGroup>
                    <CommandSeparator />
                    <CommandGroup heading={"Settings"}>
                        <CommandItem value={"Profile"}>"Profile"<CommandShortcut>"⌘P"</CommandShortcut></CommandItem>
                        <CommandItem value={"Billing"}>"Billing"<CommandShortcut>"⌘B"</CommandShortcut></CommandItem>
                        <CommandItem value={"Settings"}>"Settings"<CommandShortcut>"⌘S"</CommandShortcut></CommandItem>
                    </CommandGroup>
                </CommandList>
            </Command>
        </div>
    }
}
