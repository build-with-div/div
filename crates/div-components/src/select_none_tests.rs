//! Ctrl+A selects the page's text but not the parts shadcn/ui's classes
//! mark `select-none`: Label, Avatar and its badge, and the items of
//! Dropdown Menu and Select.

use div::prelude::*;
use div::{KeyEventType, Modifiers};

use crate::primitives::menu::{MenuOptions, MenuState};
use crate::primitives::select::{SelectOptions, SelectState};
use crate::*;

#[test]
fn select_all_leaves_out_the_select_none_parts() {
    let document = Document::new(800, 600).unwrap();
    with_document(&document, || {
        let menu = MenuState::new(MenuOptions {
            default_open: true,
            ..MenuOptions::default()
        });
        let list = SelectState::new(SelectOptions {
            default_open: true,
            ..SelectOptions::default()
        });
        let view = view! {
            <div>
                <p>"Plain words"</p>
                <Label>"Label words"</Label>
                <Avatar>
                    <AvatarFallback>"AB"</AvatarFallback>
                </Avatar>
                <AvatarBadge>"Badge words"</AvatarBadge>
                <DropdownMenu state={menu}>
                    <DropdownMenuTrigger>
                        <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                            "Open"
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent>
                        <DropdownMenuItem>"Menu item words"</DropdownMenuItem>
                        <DropdownMenuCheckboxItem>"Checkbox item words"</DropdownMenuCheckboxItem>
                    </DropdownMenuContent>
                </DropdownMenu>
                <Select state={list}>
                    <SelectTrigger width={"180px"}>
                        <SelectValue placeholder={"Theme"} />
                    </SelectTrigger>
                    <SelectContent position={SelectPosition::Popper}>
                        <SelectItem value={"light"}>"Select item words"</SelectItem>
                    </SelectContent>
                </Select>
                <p>"More plain words"</p>
            </div>
        };
        mount_view(&document.body(), view);
    });
    for time in [16.0, 32.0] {
        document.begin_frame(time).unwrap();
    }
    if let Some(focused) = document.focused_element().unwrap() {
        focused.blur().unwrap();
    }
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document
            .dispatch_key_input(kind, 65, Some("a"), None, Modifiers::CTRL)
            .unwrap();
    }
    document.update_all().unwrap();
    let text = document.selection().text().unwrap();
    assert!(text.contains("Plain words"), "{text:?}");
    assert!(
        text.contains("More plain words"),
        "the selection spans the page: {text:?}"
    );
    for words in [
        "Label words",
        "AB",
        "Badge words",
        "Menu item words",
        "Checkbox item words",
        "Select item words",
    ] {
        assert!(!text.contains(words), "{words:?} is select-none: {text:?}");
    }
}
