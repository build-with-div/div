//! Menubar: shadcn/ui `menubar.tsx` over the menubar primitive
//! ([`MenubarState`]), whose menus are the menu primitive's.
//!
//! The class lists are `menubar.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`:
//! - the bar `flex h-9 items-center gap-1 rounded-md border bg-background
//!   p-1 shadow-xs`;
//! - the trigger `flex items-center rounded-sm px-2 py-1 text-sm
//!   font-medium outline-hidden select-none focus:bg-accent
//!   focus:text-accent-foreground data-[state=open]:bg-accent
//!   data-[state=open]:text-accent-foreground`;
//! - the content the dropdown menu's with `min-w-[12rem] overflow-hidden`,
//!   no `max-height`, and no `animate-out` (it closes at once), aligned at
//!   the trigger's start, `alignOffset` -4, `sideOffset` 8;
//! - the checkbox and radio items `rounded-xs`; the sub-trigger without
//!   `gap-2` and without the muted icon color, its chevron `ml-auto h-4
//!   w-4`.
//!
//! The other parts are the dropdown menu's ([`crate::DropdownMenu`], which
//! builds them).

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set_border, set_border_color, set_box_shadow, set_color, styled};
use crate::dropdown_menu::{
    menu_checkbox_item, menu_content, menu_group, menu_item, menu_label, menu_radio_group,
    menu_radio_item, menu_separator, menu_shortcut, menu_sub_content, menu_sub_trigger, part_state,
    DropdownMenuItemVariant, Family,
};
use crate::motion::Motion;
use crate::primitives::menu::{Align, MenuOptions, OnSelect};
use crate::primitives::tooltip::Side;
use crate::primitives::{Controllable, MenubarState, OnChange};
use crate::states::{theme_name, StateRules, When};
use crate::theme::look;

const FAMILY: Family = Family {
    prefix: "menubar",
    content_min_width: "192px",
    content_overflow_y: "hidden",
    content_motion: Motion::PopupIn,
    sub_trigger_gap: false,
    sub_trigger_muted_icons: false,
    label_foreground: false,
    check_radius_xs: true,
};

fn bar_state(part: &str) -> MenubarState {
    use_context::<MenubarState>().unwrap_or_else(|| panic!("{part} must be inside a Menubar"))
}

/// The bar (`role="menubar"`), holding [`MenubarMenu`]s.
#[allow(non_snake_case)]
#[component]
pub fn Menubar(
    #[prop(optional, into)] state: Option<MenubarState>,
    children: Children,
) -> ViewNode {
    let state = state.unwrap_or_default();
    provide_context(state.clone());
    let theme = look();
    let root = state.root();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        &root,
        "menubar",
        &[
            ("display", "flex"),
            ("height", "36px"),
            ("align-items", "center"),
            ("gap", "4px"),
            ("border-radius", &radius),
            ("padding", "4px"),
        ],
    );
    set_border(&root, "1");
    set_border_color(&root, theme.border);
    set_color(&root, "background-color", theme.background);
    // `shadow-xs`.
    set_box_shadow(&root, vec![black_shadow(0.0, 1.0, 2.0, 0.0, 0.05)]);
    for child in children.build() {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

/// One menu of the bar: provides its state to its [`MenubarTrigger`] and
/// [`MenubarContent`]. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn MenubarMenu(
    #[prop(optional, into)] open: Option<Signal<bool>>,
    #[prop(optional, into)] on_open_change: Option<OnChange<bool>>,
    children: Children,
) -> ViewNode {
    let bar = bar_state("MenubarMenu");
    provide_context(bar.menu(MenuOptions {
        open,
        default_open: false,
        on_open_change,
    }));
    ViewNode::Fragment(children.build())
}

/// The menu's trigger in the bar.
#[allow(non_snake_case)]
#[component]
pub fn MenubarTrigger(children: Vec<ViewNode>) -> ViewNode {
    let bar = bar_state("MenubarTrigger");
    let menu = part_state("MenubarTrigger");
    let theme = look();
    let trigger = bar.trigger(&menu);
    // `rounded-sm`: calc(var(--radius) * 0.6).
    let radius = theme.radius(0.6);
    styled(
        &trigger,
        "menubar-trigger",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("border-radius", &radius),
            ("padding", "4px 8px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
            ("outline-style", "none"),
            ("user-select", "none"),
        ],
    );
    // Radix's trigger is a plain `button`; Tailwind's preflight takes its
    // native look and border away.
    trigger
        .set_native_appearance(false)
        .expect("drop the native look");
    set_border(&trigger, "0");
    StateRules::default()
        // Preflight's `color: inherit`: the page's `text-foreground`.
        .rule(&[], |rule| {
            rule.set("background-color", "transparent")
                .set("color", theme.foreground)
        })
        .rule(&[When::Focus], |rule| {
            rule.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[When::Attribute("data-state", "open")], |rule| {
            rule.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .apply(
            &trigger,
            &format!("div-menubar-trigger-{}", theme_name(theme)),
        );
    for child in children {
        mount_view(&trigger, child);
    }
    ViewNode::Element(trigger)
}

/// The menu's content below its trigger, aligned at its start: `align`,
/// `align_offset` (-4) and `side_offset` (8) as shadcn's defaults.
#[allow(non_snake_case)]
#[component]
pub fn MenubarContent(
    #[prop(default = Align::Start)] align: Align,
    #[prop(default = -4.0)] align_offset: f32,
    #[prop(default = 8.0)] side_offset: f32,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("MenubarContent");
    state.set_side(Side::Bottom, align_offset);
    state.set_placement(align, side_offset);
    menu_content(FAMILY, &state, children)
}

/// An item that runs `on_select` and closes the menu when chosen.
#[allow(non_snake_case)]
#[component]
pub fn MenubarItem(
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
pub fn MenubarCheckboxItem(
    #[prop(optional)] default_checked: bool,
    #[prop(optional, into)] checked: Option<Signal<bool>>,
    #[prop(optional, into)] on_checked_change: Option<OnChange<bool>>,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let value = match checked {
        Some(signal) => Controllable::controlled_for(
            "MenubarCheckboxItem",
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
pub fn MenubarRadioGroup(
    #[prop(optional, into)] default_value: crate::TextProp,
    #[prop(optional, into)] value: Option<Signal<String>>,
    #[prop(optional, into)] on_value_change: Option<OnChange<String>>,
    children: Children,
) -> ViewNode {
    let value = match value {
        Some(signal) => {
            Controllable::controlled_for("MenubarRadioGroup", "value", signal, on_value_change)
        }
        None => Controllable::uncontrolled(default_value.initial(), on_value_change),
    };
    menu_radio_group(FAMILY, value, children)
}

/// A radio item of the nearest [`MenubarRadioGroup`], choosing `value`.
#[allow(non_snake_case)]
#[component]
pub fn MenubarRadioItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_radio_item(FAMILY, value, disabled, on_select, children)
}

/// A heading inside the menu.
#[allow(non_snake_case)]
#[component]
pub fn MenubarLabel(#[prop(optional)] inset: bool, children: Vec<ViewNode>) -> ViewNode {
    menu_label(FAMILY, inset, children)
}

/// A group of items (`role="group"`).
#[allow(non_snake_case)]
#[component]
pub fn MenubarGroup(children: Vec<ViewNode>) -> ViewNode {
    menu_group(FAMILY, children)
}

/// A line between groups of items.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn MenubarSeparator() -> ViewNode {
    menu_separator(FAMILY)
}

/// A keyboard shortcut shown at the end of an item.
#[allow(non_snake_case)]
#[component]
pub fn MenubarShortcut(children: Vec<ViewNode>) -> ViewNode {
    menu_shortcut(FAMILY, children)
}

/// A submenu of the nearest menu, provided to `children`.
#[allow(non_snake_case)]
#[component]
pub fn MenubarSub(
    #[prop(optional)] default_open: bool,
    #[prop(optional, into)] open: Option<Signal<bool>>,
    #[prop(optional, into)] on_open_change: Option<OnChange<bool>>,
    children: Children,
) -> ViewNode {
    let parent = part_state("MenubarSub");
    provide_context(parent.named_sub(
        "MenubarSub",
        MenuOptions {
            open,
            default_open,
            on_open_change,
        },
    ));
    ViewNode::Fragment(children.build())
}

/// The item that opens its [`MenubarSub`].
#[allow(non_snake_case)]
#[component]
pub fn MenubarSubTrigger(
    #[prop(optional)] inset: bool,
    #[prop(optional, into)] disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_sub_trigger(FAMILY, inset, disabled, children)
}

/// The submenu's items; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn MenubarSubContent(children: Vec<ViewNode>) -> ViewNode {
    menu_sub_content(FAMILY, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;
    use crate::test_support::slot;
    use crate::{with_theme, Theme};

    fn page() -> Driver {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 40px; display: flex">
                        <Menubar>
                            <MenubarMenu>
                                <MenubarTrigger>"File"</MenubarTrigger>
                                <MenubarContent>
                                    <MenubarItem>"New Tab"<MenubarShortcut>"⌘T"</MenubarShortcut></MenubarItem>
                                    <MenubarSeparator />
                                    <MenubarCheckboxItem>"Always Show Bookmarks Bar"</MenubarCheckboxItem>
                                    <MenubarSub>
                                        <MenubarSubTrigger>"Share"</MenubarSubTrigger>
                                        <MenubarSubContent>
                                            <MenubarItem>"Email link"</MenubarItem>
                                        </MenubarSubContent>
                                    </MenubarSub>
                                </MenubarContent>
                            </MenubarMenu>
                            <MenubarMenu>
                                <MenubarTrigger>"Edit"</MenubarTrigger>
                                <MenubarContent>
                                    <MenubarItem>"Undo"</MenubarItem>
                                </MenubarContent>
                            </MenubarMenu>
                        </Menubar>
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

    fn triggers(bar: &Element) -> Vec<Element> {
        let mut found = Vec::new();
        let mut child = bar.first_child().unwrap();
        while let Some(node) = child {
            if node.get_attribute("data-slot").unwrap().as_deref() == Some("menubar-trigger") {
                found.push(node.clone());
            }
            child = node.next_sibling().unwrap();
        }
        found
    }

    #[test]
    fn the_bar_and_its_triggers_have_the_pinned_sizes() {
        let driver = page();
        let bar = slot(&driver.document.body(), "menubar").expect("the bar");
        assert_eq!(
            bar.get_attribute("role").unwrap().as_deref(),
            Some("menubar")
        );
        let rect = bar.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.height, 36.0, "h-9");
        let triggers = triggers(&bar);
        assert_eq!(triggers.len(), 2);
        let (file, edit) = (
            triggers[0].bounding_rect().unwrap().unwrap(),
            triggers[1].bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(file.x, rect.x + 1.0 + 4.0, "border and p-1");
        assert_eq!(file.height, 28.0, "py-1 and text-sm's 20px line");
        assert_eq!(edit.x, file.x + file.width + 4.0, "gap-1");
        assert_eq!(
            triggers[0].computed_style().unwrap().font_weight,
            div::prelude::FontWeight(500.0),
            "font-medium"
        );
    }

    #[test]
    fn a_menu_opens_8px_below_its_trigger_4px_before_its_start_and_closes_at_once() {
        let mut driver = page();
        let body = driver.document.body();
        let bar = slot(&body, "menubar").unwrap();
        let file = triggers(&bar)[0].clone();
        driver.click(&file);
        driver.frames(300.0);
        let theme = Theme::LIGHT;
        assert_eq!(
            file.computed_style().unwrap().background_color,
            theme.accent.color(),
            "data-[state=open]:bg-accent"
        );
        let content = slot(&body, "menubar-content").expect("the content");
        let (anchor, rect) = (
            file.bounding_rect().unwrap().unwrap(),
            content.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(rect.x, anchor.x - 4.0, "align start, alignOffset -4");
        assert_eq!(rect.y, anchor.y + anchor.height + 8.0, "sideOffset 8");
        assert!(rect.width >= 192.0, "min-w-[12rem]: {rect:?}");
        let check = slot(&content, "menubar-checkbox-item").unwrap();
        assert_eq!(
            check.computed_style().unwrap().border_top_left_radius,
            (2.0, 2.0),
            "rounded-xs"
        );
        let sub_trigger = slot(&content, "menubar-sub-trigger").unwrap();
        let mut child = sub_trigger.first_child().unwrap();
        let mut chevron = None;
        while let Some(node) = child {
            if node.local_name().unwrap().as_deref() == Some("svg") {
                chevron = Some(node.clone());
            }
            child = node.next_sibling().unwrap();
        }
        assert_eq!(
            chevron.expect("a chevron").computed_style().unwrap().color,
            theme.popover_foreground.color(),
            "no muted icon color on the menubar's sub-trigger"
        );
        driver.press(Key::Escape);
        assert!(
            !content.is_connected().unwrap(),
            "no animate-out: it closes at once"
        );
    }
}
