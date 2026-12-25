//! The context menu: a dashed area whose secondary click opens a menu with
//! shortcuts, a submenu, checkbox and radio items, built from the pinned
//! `context-menu.tsx` parts.

use div::prelude::*;
use div_components::{
    ContextMenu, ContextMenuCheckboxItem, ContextMenuCheckboxItemProps, ContextMenuContent,
    ContextMenuContentProps, ContextMenuItem, ContextMenuItemProps, ContextMenuLabel,
    ContextMenuLabelProps, ContextMenuProps, ContextMenuRadioGroup, ContextMenuRadioGroupProps,
    ContextMenuRadioItem, ContextMenuRadioItemProps, ContextMenuSeparator,
    ContextMenuSeparatorProps, ContextMenuShortcut, ContextMenuShortcutProps, ContextMenuSub,
    ContextMenuSubContent, ContextMenuSubContentProps, ContextMenuSubProps, ContextMenuSubTrigger,
    ContextMenuSubTriggerProps, ContextMenuTrigger, ContextMenuTriggerProps,
};

pub fn section() -> ViewNode {
    let theme = div_components::current_theme();
    // `flex h-[150px] w-[300px] items-center justify-center rounded-md
    // border border-dashed text-sm`.
    let radius = format!("{}px", theme.radius * 0.8);
    view! {
        <ContextMenu>
            <ContextMenuTrigger>
                <div
                    style:display="flex"
                    style:height="150px"
                    style:width="300px"
                    style:align-items="center"
                    style:justify-content="center"
                    style:border-radius={radius}
                    style:border-width="1px"
                    style:border-style="dashed"
                    style:border-color={theme.border.css()}
                    style:font-size="14px"
                    style:line-height="20px"
                >
                    "Right click here"
                </div>
            </ContextMenuTrigger>
            <ContextMenuContent>
                <ContextMenuItem inset={true}>"Back"<ContextMenuShortcut>"⌘["</ContextMenuShortcut></ContextMenuItem>
                <ContextMenuItem inset={true} disabled={true}>"Forward"<ContextMenuShortcut>"⌘]"</ContextMenuShortcut></ContextMenuItem>
                <ContextMenuItem inset={true}>"Reload"<ContextMenuShortcut>"⌘R"</ContextMenuShortcut></ContextMenuItem>
                <ContextMenuSub>
                    <ContextMenuSubTrigger inset={true}>"More Tools"</ContextMenuSubTrigger>
                    <ContextMenuSubContent>
                        <ContextMenuItem>"Save Page..."</ContextMenuItem>
                        <ContextMenuItem>"Create Shortcut..."</ContextMenuItem>
                        <ContextMenuItem>"Name Window..."</ContextMenuItem>
                        <ContextMenuSeparator />
                        <ContextMenuItem>"Developer Tools"</ContextMenuItem>
                    </ContextMenuSubContent>
                </ContextMenuSub>
                <ContextMenuSeparator />
                <ContextMenuCheckboxItem default_checked={true}>"Show Bookmarks"</ContextMenuCheckboxItem>
                <ContextMenuCheckboxItem>"Show Full URLs"</ContextMenuCheckboxItem>
                <ContextMenuSeparator />
                <ContextMenuRadioGroup default_value={"pedro"}>
                    <ContextMenuLabel inset={true}>"People"</ContextMenuLabel>
                    <ContextMenuRadioItem value={"pedro"}>"Pedro Duarte"</ContextMenuRadioItem>
                    <ContextMenuRadioItem value={"colm"}>"Colm Tuite"</ContextMenuRadioItem>
                </ContextMenuRadioGroup>
            </ContextMenuContent>
        </ContextMenu>
    }
}
