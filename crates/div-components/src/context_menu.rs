//! Context Menu: shadcn/ui `context-menu.tsx` over the menu primitive's
//! context trigger ([`MenuState::attach_context_trigger`]).
//!
//! The class lists are `context-menu.tsx` of shadcn/ui at tag
//! `shadcn@4.23.0` (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`. They are the dropdown
//! menu's ([`crate::DropdownMenu`], which builds the parts) with these
//! changes: the sub-trigger has no `gap-2`, and the label adds
//! `text-foreground`. The trigger has no classes of its own. The content
//! opens at the pointer (or, from the keyboard, the focused element's
//! centre or a text field's caret), right of it and aligned at its start, 2px
//! away, flipped and shifted into the viewport.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::dropdown_menu::{
    menu_checkbox_item, menu_content, menu_group, menu_item, menu_label, menu_radio_group,
    menu_radio_item, menu_separator, menu_shortcut, menu_sub_content, menu_sub_trigger, part_state,
    DropdownMenuItemVariant, Family,
};
use crate::motion::Motion;
use crate::primitives::menu::{MenuOptions, MenuState, OnSelect};
use crate::primitives::{Controllable, OnChange};

const FAMILY: Family = Family {
    prefix: "context-menu",
    content_min_width: "128px",
    content_overflow_y: "auto",
    content_motion: Motion::Popup,
    sub_trigger_gap: false,
    sub_trigger_muted_icons: true,
    label_foreground: true,
    check_radius_xs: false,
};

/// The context menu root: provides its state (`state`, else a new
/// uncontrolled one) to the parts in `children`. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenu(
    #[prop(optional, into)] state: Option<MenuState>,
    children: Children,
) -> ViewNode {
    provide_context(state.unwrap_or_else(|| MenuState::new(MenuOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The area a secondary click (or Shift+F10, or the context menu key)
/// opens the menu in. A single element child becomes the area itself;
/// other children are put in a `span`, Radix's trigger element. A
/// `disabled` area opens nothing.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuTrigger(#[prop(optional)] disabled: bool, children: Vec<ViewNode>) -> ViewNode {
    let state = part_state("ContextMenuTrigger");
    let area = match children.as_slice() {
        [ViewNode::Element(element)] => element.clone(),
        _ => {
            let span = Element::create(&current_document(), "span").expect("create the area");
            for child in children {
                mount_view(&span, child);
            }
            span
        }
    };
    area.set_attribute("data-slot", "context-menu-trigger")
        .expect("set data-slot");
    state.attach_context_trigger(&area, disabled);
    ViewNode::Element(area)
}

/// The menu's content, holding the items; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuContent(children: Vec<ViewNode>) -> ViewNode {
    let state = part_state("ContextMenuContent");
    menu_content(FAMILY, &state, children)
}

/// An item that runs `on_select` and closes the menu when chosen.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuItem(
    #[prop(optional)] variant: DropdownMenuItemVariant,
    #[prop(optional)] inset: bool,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_item(FAMILY, variant, inset, disabled, on_select, children)
}

/// An item that toggles a checked state.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuCheckboxItem(
    #[prop(optional)] default_checked: bool,
    #[prop(optional, into)] checked: Option<Signal<bool>>,
    #[prop(optional, into)] on_checked_change: Option<OnChange<bool>>,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let value = match checked {
        Some(signal) => Controllable::controlled_for(
            "ContextMenuCheckboxItem",
            "checked",
            signal,
            on_checked_change,
        ),
        None => Controllable::uncontrolled(default_checked, on_checked_change),
    };
    menu_checkbox_item(FAMILY, value, disabled, on_select, children)
}

/// A group of radio items choosing one value.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuRadioGroup(
    #[prop(optional, into)] default_value: crate::TextProp,
    #[prop(optional, into)] value: Option<Signal<String>>,
    #[prop(optional, into)] on_value_change: Option<OnChange<String>>,
    children: Children,
) -> ViewNode {
    let value = match value {
        Some(signal) => {
            Controllable::controlled_for("ContextMenuRadioGroup", "value", signal, on_value_change)
        }
        None => Controllable::uncontrolled(default_value.initial(), on_value_change),
    };
    menu_radio_group(FAMILY, value, children)
}

/// A radio item of the nearest [`ContextMenuRadioGroup`], choosing `value`.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuRadioItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_radio_item(FAMILY, value, disabled, on_select, children)
}

/// A heading inside the menu (`text-foreground`).
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuLabel(#[prop(optional)] inset: bool, children: Vec<ViewNode>) -> ViewNode {
    menu_label(FAMILY, inset, children)
}

/// A group of items (`role="group"`).
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuGroup(children: Vec<ViewNode>) -> ViewNode {
    menu_group(FAMILY, children)
}

/// A line between groups of items.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn ContextMenuSeparator() -> ViewNode {
    menu_separator(FAMILY)
}

/// A keyboard shortcut shown at the end of an item.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuShortcut(children: Vec<ViewNode>) -> ViewNode {
    menu_shortcut(FAMILY, children)
}

/// A submenu of the nearest menu, provided to `children`.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuSub(
    #[prop(optional)] default_open: bool,
    #[prop(optional, into)] open: Option<Signal<bool>>,
    #[prop(optional, into)] on_open_change: Option<OnChange<bool>>,
    children: Children,
) -> ViewNode {
    let parent = part_state("ContextMenuSub");
    provide_context(parent.named_sub(
        "ContextMenuSub",
        MenuOptions {
            open,
            default_open,
            on_open_change,
        },
    ));
    ViewNode::Fragment(children.build())
}

/// The item that opens its [`ContextMenuSub`].
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuSubTrigger(
    #[prop(optional)] inset: bool,
    #[prop(optional, into)] disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_sub_trigger(FAMILY, inset, disabled, children)
}

/// The submenu's items; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn ContextMenuSubContent(children: Vec<ViewNode>) -> ViewNode {
    menu_sub_content(FAMILY, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;
    use crate::test_support::slot;
    use crate::{with_theme, Icon, LucideIcon, LucideIconProps, Theme};

    fn page() -> Driver {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 50px">
                        <ContextMenu>
                            <ContextMenuTrigger>
                                <div style="width: 300px; height: 150px">"Right click here"</div>
                            </ContextMenuTrigger>
                            <ContextMenuContent>
                                <ContextMenuLabel>"Actions"</ContextMenuLabel>
                                <ContextMenuItem>
                                    <LucideIcon icon={Icon::Check} />
                                    "Back"
                                    <ContextMenuShortcut>"⌘["</ContextMenuShortcut>
                                </ContextMenuItem>
                                <ContextMenuItem variant={DropdownMenuItemVariant::Destructive}>
                                    <LucideIcon icon={Icon::Check} />
                                    "Delete"
                                </ContextMenuItem>
                                <ContextMenuSeparator />
                                <ContextMenuSub>
                                    <ContextMenuSubTrigger>"More Tools"</ContextMenuSubTrigger>
                                    <ContextMenuSubContent>
                                        <ContextMenuItem>"Save Page..."</ContextMenuItem>
                                    </ContextMenuSubContent>
                                </ContextMenuSub>
                            </ContextMenuContent>
                        </ContextMenu>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        driver
    }

    fn first_svg(element: &Element) -> Element {
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if node.local_name().unwrap().as_deref() == Some("svg") {
                return node;
            }
            child = node.next_sibling().unwrap();
        }
        panic!("no svg child")
    }

    #[test]
    fn a_secondary_click_opens_the_pinned_classes_at_the_pointer() {
        let mut driver = page();
        let body = driver.document.body();
        let area = slot(&body, "context-menu-trigger").expect("the area");
        assert_eq!(
            area.local_name().unwrap().as_deref(),
            Some("div"),
            "asChild"
        );
        driver.right_click_at(150.0, 120.0);
        driver.frames(300.0);
        let content = slot(&body, "context-menu-content").expect("the content");
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.x, rect.y), (152.0, 120.0), "2px right of the point");
        assert!(rect.width >= 128.0, "min-w-[8rem]: {rect:?}");
        let theme = Theme::LIGHT;
        let label = slot(&content, "context-menu-label").unwrap();
        assert_eq!(
            label.computed_style().unwrap().color,
            theme.foreground.color(),
            "text-foreground"
        );
        let mut items = Vec::new();
        let mut child = content.first_child().unwrap();
        while let Some(node) = child {
            if node.get_attribute("data-slot").unwrap().as_deref() == Some("context-menu-item") {
                items.push(node.clone());
            }
            child = node.next_sibling().unwrap();
        }
        assert_eq!(items.len(), 2);
        assert_eq!(
            first_svg(&items[0]).computed_style().unwrap().color,
            theme.muted_foreground.color(),
            "an item's icons are muted"
        );
        assert_eq!(
            first_svg(&items[1]).computed_style().unwrap().color,
            theme.destructive.color(),
            "a destructive item's own icons are destructive"
        );
        let sub_trigger = slot(&content, "context-menu-sub-trigger").unwrap();
        assert_eq!(
            first_svg(&sub_trigger).computed_style().unwrap().color,
            theme.muted_foreground.color(),
            "the chevron is muted"
        );
        assert!(slot(&content, "context-menu-separator").is_some());
    }

    #[test]
    fn escape_closes_it_after_its_exit_animation() {
        let mut driver = page();
        let body = driver.document.body();
        driver.right_click_at(150.0, 120.0);
        driver.frames(300.0);
        let content = slot(&body, "context-menu-content").unwrap();
        driver.press(Key::Escape);
        driver.frames(64.0);
        assert!(content.is_connected().unwrap(), "still fading out");
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("closed")
        );
        driver.frames(300.0);
        assert!(!content.is_connected().unwrap(), "gone once it ends");
    }
}
