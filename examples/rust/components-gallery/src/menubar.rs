//! The menubar: File, Edit and View menus with shortcuts, a submenu,
//! checkbox and radio items, built from the pinned `menubar.tsx` parts.

use div::prelude::*;
use div_components::{
    Menubar, MenubarCheckboxItem, MenubarCheckboxItemProps, MenubarContent, MenubarContentProps,
    MenubarItem, MenubarItemProps, MenubarMenu, MenubarMenuProps, MenubarProps, MenubarRadioGroup,
    MenubarRadioGroupProps, MenubarRadioItem, MenubarRadioItemProps, MenubarSeparator,
    MenubarSeparatorProps, MenubarShortcut, MenubarShortcutProps, MenubarSub, MenubarSubContent,
    MenubarSubContentProps, MenubarSubProps, MenubarSubTrigger, MenubarSubTriggerProps,
    MenubarTrigger, MenubarTriggerProps,
};

pub fn section() -> ViewNode {
    crate::row(vec![view! {
        <Menubar>
            <MenubarMenu>
                <MenubarTrigger>"File"</MenubarTrigger>
                <MenubarContent>
                    <MenubarItem>"New Tab"<MenubarShortcut>"⌘T"</MenubarShortcut></MenubarItem>
                    <MenubarItem>"New Window"<MenubarShortcut>"⌘N"</MenubarShortcut></MenubarItem>
                    <MenubarItem disabled={true}>"New Incognito Window"</MenubarItem>
                    <MenubarSeparator />
                    <MenubarSub>
                        <MenubarSubTrigger>"Share"</MenubarSubTrigger>
                        <MenubarSubContent>
                            <MenubarItem>"Email link"</MenubarItem>
                            <MenubarItem>"Messages"</MenubarItem>
                            <MenubarItem>"Notes"</MenubarItem>
                        </MenubarSubContent>
                    </MenubarSub>
                    <MenubarSeparator />
                    <MenubarItem>"Print..."<MenubarShortcut>"⌘P"</MenubarShortcut></MenubarItem>
                </MenubarContent>
            </MenubarMenu>
            <MenubarMenu>
                <MenubarTrigger>"Edit"</MenubarTrigger>
                <MenubarContent>
                    <MenubarItem>"Undo"<MenubarShortcut>"⌘Z"</MenubarShortcut></MenubarItem>
                    <MenubarItem>"Redo"<MenubarShortcut>"⇧⌘Z"</MenubarShortcut></MenubarItem>
                    <MenubarSeparator />
                    <MenubarItem>"Cut"</MenubarItem>
                    <MenubarItem>"Copy"</MenubarItem>
                    <MenubarItem>"Paste"</MenubarItem>
                </MenubarContent>
            </MenubarMenu>
            <MenubarMenu>
                <MenubarTrigger>"View"</MenubarTrigger>
                <MenubarContent>
                    <MenubarCheckboxItem>"Always Show Bookmarks Bar"</MenubarCheckboxItem>
                    <MenubarCheckboxItem default_checked={true}>"Always Show Full URLs"</MenubarCheckboxItem>
                    <MenubarSeparator />
                    <MenubarItem inset={true}>"Reload"<MenubarShortcut>"⌘R"</MenubarShortcut></MenubarItem>
                    <MenubarSeparator />
                    <MenubarRadioGroup default_value={"andy"}>
                        <MenubarRadioItem value={"andy"}>"Andy"</MenubarRadioItem>
                        <MenubarRadioItem value={"benoit"}>"Benoit"</MenubarRadioItem>
                    </MenubarRadioGroup>
                </MenubarContent>
            </MenubarMenu>
        </Menubar>
    }])
}
