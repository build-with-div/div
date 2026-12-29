//! Dropdown Menu: shadcn/ui `dropdown-menu.tsx` over the menu primitive
//! ([`MenuState`]).
//!
//! Classes (new-york-v4): the content `z-50 max-h-(--available-height)
//! min-w-[8rem] overflow-x-hidden overflow-y-auto rounded-md border
//! bg-popover p-1 text-popover-foreground shadow-md`, `sideOffset` 4; the
//! item `relative flex cursor-default items-center gap-2 rounded-sm px-2
//! py-1.5 text-sm outline-hidden select-none focus:bg-accent
//! focus:text-accent-foreground data-[disabled]:pointer-events-none
//! data-[disabled]:opacity-50 data-[inset]:pl-8`, and for the destructive
//! variant `text-destructive focus:bg-destructive/10 focus:text-destructive
//! dark:focus:bg-destructive/20`; checkbox and radio items the same with
//! `py-1.5 pr-2 pl-8`; the label `px-2 py-1.5 text-sm font-medium
//! data-[inset]:pl-8`; the separator `-mx-1 my-1 h-px bg-border`; the
//! shortcut `ml-auto text-xs tracking-widest text-muted-foreground`.
//!
//! Items take focus from the keyboard and from the pointer, so `focus:`
//! covers hover; those styles are rules on a state class
//! ([`crate::states`]). The content's `max-height` is the room left in the
//! viewport, which the primitive sets. A disabled item's styles are a rule on
//! `data-disabled`.
//!
//! Submenus: the sub-trigger has the item's classes plus
//! `data-[state=open]:bg-accent data-[state=open]:text-accent-foreground`
//! and ends with Lucide's chevron right (`ml-auto size-4`); the
//! sub-content has the content's classes with `shadow-lg` and
//! `overflow-hidden`, and no `max-height`.
//!
//! Checked items show Lucide's check, the chosen radio item its circle.
//! Items and sub-triggers give their icons `text-muted-foreground` unless
//! the icon has a text color of its own (`[&_svg:not([class*='text-'])]`;
//! Div's icons have none); a destructive item's own icons take
//! `text-destructive`. The open and close animations are tw-animate-css's
//! ([`crate::motion`]).
//!
//! The Context Menu ([`crate::ContextMenu`]) and the Menubar
//! ([`crate::Menubar`]) build their parts here too, with their own
//! `data-slot` names and the few classes their pinned files change
//! ([`Family`]).

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{
    black_shadow, set, set_border, set_border_color, set_box_shadow, set_color, styled,
    with_opacity,
};
use crate::icons::{icon_element, item_indicator, Icon};
use crate::motion::Motion;
use crate::primitives::menu::{Align, MenuOptions, MenuRadioGroup, MenuState, OnSelect};
use crate::primitives::tooltip::Side;
use crate::primitives::{Controllable, OnChange};
use crate::states::{theme_name, StateRules, Target, When};
use crate::theme::{look, Look};

/// The look of a [`DropdownMenuItem`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DropdownMenuItemVariant {
    /// The popover's text color.
    #[default]
    Default,
    /// The destructive color, for actions such as "Log out" or "Delete".
    Destructive,
}

impl DropdownMenuItemVariant {
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Destructive => "destructive",
        }
    }
}

/// What sets one menu family's parts apart in its pinned file.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Family {
    /// The `data-slot` prefix: `dropdown-menu`, `context-menu`, `menubar`.
    pub(crate) prefix: &'static str,
    /// The content's `min-width`: `min-w-[8rem]`, or the menubar's
    /// `min-w-[12rem]`.
    pub(crate) content_min_width: &'static str,
    /// The content's `overflow-y`: `overflow-y-auto` (with
    /// `max-h-(--available-height)`), or the menubar's `overflow-hidden`.
    pub(crate) content_overflow_y: &'static str,
    /// The content's motion: the menubar's has no `animate-out`.
    pub(crate) content_motion: Motion,
    /// `gap-2` on the sub-trigger (only the dropdown menu's has it).
    pub(crate) sub_trigger_gap: bool,
    /// `[&_svg:not([class*='text-'])]:text-muted-foreground` on the
    /// sub-trigger (not the menubar's).
    pub(crate) sub_trigger_muted_icons: bool,
    /// `text-foreground` on the label (the context menu's).
    pub(crate) label_foreground: bool,
    /// The checkbox and radio items' radius: `rounded-sm`, or the menubar's
    /// `rounded-xs` (Tailwind's `--radius-xs`, 0.125rem).
    pub(crate) check_radius_xs: bool,
}

impl Family {
    pub(crate) const DROPDOWN: Self = Self {
        prefix: "dropdown-menu",
        content_min_width: "128px",
        content_overflow_y: "auto",
        content_motion: Motion::Popup,
        sub_trigger_gap: true,
        sub_trigger_muted_icons: true,
        label_foreground: false,
        check_radius_xs: false,
    };

    fn slot(self, part: &str) -> String {
        format!("{}-{part}", self.prefix)
    }
}

/// The nearest menu's state.
pub(crate) fn part_state(part: &str) -> MenuState {
    use_context::<MenuState>().unwrap_or_else(|| panic!("{part} must be inside its menu"))
}

fn holding(element: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The menu root: provides its state (`state`, else a new uncontrolled
/// one) to the parts in `children`. It renders no element of its own.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenu(
    #[prop(optional, into)] state: Option<MenuState>,
    children: Children,
) -> ViewNode {
    provide_context(state.unwrap_or_else(|| MenuState::new(MenuOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The trigger. A single element child (such as a [`crate::Button`])
/// becomes the trigger itself, as Radix's `asChild`; other children are put
/// in a plain `button`.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuTrigger(children: Vec<ViewNode>) -> ViewNode {
    let state = part_state("DropdownMenuTrigger");
    let mut children = children;
    if let [ViewNode::Element(element)] = children.as_slice() {
        let element = element.clone();
        state.attach_trigger(&element);
        element
            .set_attribute("data-slot", "dropdown-menu-trigger")
            .expect("set data-slot");
        return ViewNode::Element(element);
    }
    let trigger = state.trigger();
    trigger
        .set_attribute("data-slot", "dropdown-menu-trigger")
        .expect("set data-slot");
    holding(trigger, std::mem::take(&mut children))
}

/// The menu's content, holding the items. It is shown in a fixed layer
/// over the page while the menu is open, `side_offset` pixels below the
/// trigger and aligned with it by `align`; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuContent(
    #[prop(optional)] align: Align,
    #[prop(default = 4.0)] side_offset: f32,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("DropdownMenuContent");
    state.set_placement(align, side_offset);
    menu_content(Family::DROPDOWN, &state, children)
}

/// A menu's content in `family`'s classes, holding `children`; it renders
/// nothing in place.
pub(crate) fn menu_content(family: Family, state: &MenuState, children: Vec<ViewNode>) -> ViewNode {
    let content = state.content();
    style_content(
        &content,
        &family.slot("content"),
        family.content_min_width,
        family.content_overflow_y,
        family.content_motion,
    );
    // `shadow-md`.
    set_box_shadow(
        &content,
        vec![
            black_shadow(0.0, 4.0, 6.0, -1.0, 0.1),
            black_shadow(0.0, 2.0, 4.0, -2.0, 0.1),
        ],
    );
    for child in children {
        mount_view(&content, child);
    }
    ViewNode::Empty
}

/// The classes the content and the sub-content share, with `min-width`,
/// `overflow-y` and the motion.
fn style_content(content: &Element, slot: &str, min_width: &str, overflow_y: &str, motion: Motion) {
    let theme = look();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        content,
        slot,
        &[
            ("z-index", "50"),
            ("min-width", min_width),
            ("overflow-x", "hidden"),
            ("overflow-y", overflow_y),
            ("border-radius", &radius),
            ("padding", "4px"),
            ("outline-style", "none"),
        ],
    );
    set_border(content, "1");
    set_border_color(content, theme.border);
    set_color(content, "background-color", theme.popover);
    set_color(content, "color", theme.popover_foreground);
    // `data-[state=open]:animate-in fade-in-0 zoom-in-95`, the side's
    // `slide-in-from-*-2`, and the closing `fade-out-0 zoom-out-95`.
    crate::motion::animate(content, motion);
}

/// A submenu: provides a submenu of the nearest menu to `children`, its
/// [`DropdownMenuSubTrigger`] and [`DropdownMenuSubContent`]. Open when the
/// caller holds `open` (with `on_open_change`), else starting at
/// `default_open`. It renders no element of its own.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuSub(
    #[prop(optional)] default_open: bool,
    #[prop(optional, into)] open: Option<Signal<bool>>,
    #[prop(optional, into)] on_open_change: Option<OnChange<bool>>,
    children: Children,
) -> ViewNode {
    let parent = part_state("DropdownMenuSub");
    provide_context(parent.named_sub(
        "DropdownMenuSub",
        MenuOptions {
            open,
            default_open,
            on_open_change,
        },
    ));
    ViewNode::Fragment(children.build())
}

/// The item that opens its [`DropdownMenuSub`]: shown as an item with a
/// chevron at its end, and in the accent colors while the submenu is open.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuSubTrigger(
    #[prop(optional)] inset: bool,
    #[prop(optional, into)] disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_sub_trigger(Family::DROPDOWN, inset, disabled, children)
}

/// A sub-trigger in `family`'s classes.
pub(crate) fn menu_sub_trigger(
    family: Family,
    inset: bool,
    disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("the sub-trigger");
    let theme = look();
    let item = state.sub_trigger(disabled);
    let padding = if inset { "6px 8px 6px 32px" } else { "6px 8px" };
    style_item(
        &item,
        &family.slot("sub-trigger"),
        theme,
        padding,
        DropdownMenuItemVariant::Default,
        // The pinned sub-triggers have neither `data-variant` nor the
        // items' `data-[disabled]:opacity-50`.
        false,
        family.sub_trigger_muted_icons,
    );
    let _ = item.remove_attribute("data-variant");
    if !family.sub_trigger_gap {
        set(&item, &[("gap", "0px")]);
    }
    // `data-[state=open]:bg-accent data-[state=open]:text-accent-foreground`.
    StateRules::default()
        .rule(&[When::Attribute("data-state", "open")], |rule| {
            rule.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .apply(
            &item,
            &format!("div-menu-sub-trigger-{}", theme_name(theme)),
        );
    if inset {
        item.set_attribute("data-inset", "")
            .expect("set data-inset");
    }
    for child in children {
        mount_view(&item, child);
    }
    // `<ChevronRightIcon className="ml-auto size-4" />` (the context menu's
    // `ml-auto`, sized by `[&_svg:not([class*='size-'])]:size-4`; the
    // menubar's `ml-auto h-4 w-4`).
    let chevron = icon_element(Icon::ChevronRight, 16.0);
    set(&chevron, &[("margin-left", "auto")]);
    item.append_child(&chevron).expect("add the chevron");
    ViewNode::Element(item)
}

/// The submenu's items, shown beside its trigger while the submenu is
/// open; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuSubContent(children: Vec<ViewNode>) -> ViewNode {
    menu_sub_content(Family::DROPDOWN, children)
}

/// A submenu's content in `family`'s classes.
pub(crate) fn menu_sub_content(family: Family, children: Vec<ViewNode>) -> ViewNode {
    let state = part_state("the sub-content");
    // Up by the content's padding and border, so the first item is level
    // with the trigger.
    state.set_side(Side::Right, -5.0);
    let content = state.content();
    // `min-w-[8rem] overflow-hidden`, with `animate-out` in every family.
    style_content(
        &content,
        &family.slot("sub-content"),
        "128px",
        "hidden",
        Motion::Popup,
    );
    set_box_shadow(&content, crate::dialog::shadow_lg());
    for child in children {
        mount_view(&content, child);
    }
    ViewNode::Empty
}

/// A group of items (`role="group"`).
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuGroup(children: Vec<ViewNode>) -> ViewNode {
    menu_group(Family::DROPDOWN, children)
}

/// A group in `family`.
pub(crate) fn menu_group(family: Family, children: Vec<ViewNode>) -> ViewNode {
    let group = part_state("the group").group();
    styled(&group, &family.slot("group"), &[]);
    holding(group, children)
}

/// A heading inside the menu, indented like the checkbox items when
/// `inset`.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuLabel(#[prop(optional)] inset: bool, children: Vec<ViewNode>) -> ViewNode {
    menu_label(Family::DROPDOWN, inset, children)
}

/// A label in `family`'s classes.
pub(crate) fn menu_label(family: Family, inset: bool, children: Vec<ViewNode>) -> ViewNode {
    let label = Element::create(&current_document(), "div").expect("create the label");
    if family.label_foreground {
        set_color(&label, "color", look().foreground);
    }
    styled(
        &label,
        &family.slot("label"),
        &[
            (
                "padding",
                if inset { "6px 8px 6px 32px" } else { "6px 8px" },
            ),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
        ],
    );
    if inset {
        label
            .set_attribute("data-inset", "")
            .expect("set data-inset");
    }
    holding(label, children)
}

/// Style an item: the classes every item kind shares, `padding`, and the
/// focus colors of `variant`. With `fades` a disabled one is faded.
fn style_item(
    item: &Element,
    slot: &str,
    theme: Look,
    padding: &str,
    variant: DropdownMenuItemVariant,
    fades: bool,
    muted_icons: bool,
) {
    // `rounded-sm`: calc(var(--radius) * 0.6).
    let radius = theme.radius(0.6);
    styled(
        item,
        slot,
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("cursor", "default"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("border-radius", &radius),
            ("padding", padding),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            // `outline-hidden`: `outline-style: none` outside forced colors.
            ("outline-style", "none"),
            ("user-select", "none"),
        ],
    );
    item.set_attribute("data-variant", variant.name())
        .expect("set data-variant");
    if fades {
        StateRules::default()
            .rule(&[When::Present("data-disabled")], |rule| {
                rule.set("pointer-events", "none").set("opacity", "0.5")
            })
            .apply(item, "div-menu-item");
    }
    // `[&_svg:not([class*='text-'])]:text-muted-foreground`, and a
    // destructive item's `*:[svg]:text-destructive!`.
    let icons = |rules: StateRules| {
        let rules = if muted_icons {
            rules.rule_on(Target::Descendant("svg"), &[], |rule| {
                rule.set("color", theme.muted_foreground)
            })
        } else {
            rules
        };
        if muted_icons && variant == DropdownMenuItemVariant::Destructive {
            rules.rule_on(Target::Child("svg"), &[], |rule| {
                rule.set("color", theme.destructive)
            })
        } else {
            rules
        }
    };
    let rules = match variant {
        DropdownMenuItemVariant::Default => StateRules::default()
            .rule(&[], |rule| rule.set("background-color", "transparent"))
            .rule(&[When::Focus], |rule| {
                rule.set("background-color", theme.accent)
                    .set("color", theme.accent_foreground)
            }),
        DropdownMenuItemVariant::Destructive => {
            // `focus:bg-destructive/10`, and `dark:` /20.
            StateRules::default()
                .rule(&[], |rule| {
                    rule.set("background-color", "transparent")
                        .set("color", theme.destructive)
                })
                .rule(&[When::Focus], |rule| {
                    rule.set("background-color", with_opacity(theme.destructive, 10))
                        .set("color", theme.destructive)
                })
                .rule(&[When::Dark, When::Focus], |rule| {
                    rule.set("background-color", with_opacity(theme.destructive, 20))
                })
        }
    };
    let icon_name = if muted_icons { "muted" } else { "plain" };
    icons(rules).apply(
        item,
        &format!(
            "div-menu-item-{}-{icon_name}-{}",
            variant.name(),
            theme_name(theme)
        ),
    );
}

/// An item that runs `on_select` and closes the menu when chosen.
/// `inset` indents it like the checkbox items; a `disabled` item takes no
/// focus and cannot be chosen.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuItem(
    #[prop(optional)] variant: DropdownMenuItemVariant,
    #[prop(optional)] inset: bool,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_item(
        Family::DROPDOWN,
        variant,
        inset,
        disabled,
        on_select,
        children,
    )
}

/// An item in `family`'s classes.
pub(crate) fn menu_item(
    family: Family,
    variant: DropdownMenuItemVariant,
    inset: bool,
    disabled: BoolProp,
    on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("the item");
    let theme = look();
    let item = state.item(disabled, Some(on_select));
    let padding = if inset { "6px 8px 6px 32px" } else { "6px 8px" };
    style_item(
        &item,
        &family.slot("item"),
        theme,
        padding,
        variant,
        true,
        true,
    );
    if inset {
        item.set_attribute("data-inset", "")
            .expect("set data-inset");
    }
    holding(item, children)
}

/// An item that toggles a checked state: `checked` when the caller holds
/// it (with `on_checked_change`), else starting at `default_checked`.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuCheckboxItem(
    #[prop(optional)] default_checked: bool,
    #[prop(optional, into)] checked: Option<Signal<bool>>,
    #[prop(optional, into)] on_checked_change: Option<OnChange<bool>>,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let value = match checked {
        Some(signal) => Controllable::controlled_for(
            "DropdownMenuCheckboxItem",
            "checked",
            signal,
            on_checked_change,
        ),
        None => Controllable::uncontrolled(default_checked, on_checked_change),
    };
    menu_checkbox_item(Family::DROPDOWN, value, disabled, on_select, children)
}

/// A checkbox item in `family`'s classes.
pub(crate) fn menu_checkbox_item(
    family: Family,
    value: Controllable<bool>,
    disabled: BoolProp,
    on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("the checkbox item");
    let theme = look();
    let item = state.checkbox_item(value, disabled, Some(on_select));
    style_item(
        &item,
        &family.slot("checkbox-item"),
        theme,
        "6px 8px 6px 32px",
        DropdownMenuItemVariant::Default,
        true,
        false,
    );
    if family.check_radius_xs {
        set(&item, &[("border-radius", "2px")]);
    }
    // `<span className="pointer-events-none absolute left-2 flex size-3.5
    // items-center justify-center"><ItemIndicator><CheckIcon
    // className="size-4" />`.
    item_indicator(&item, false, Icon::Check, 16.0, false, "aria-checked");
    holding(item, children)
}

/// A group of radio items choosing one value: `value` when the caller holds
/// it (with `on_value_change`), else starting at `default_value`.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuRadioGroup(
    #[prop(optional, into)] default_value: crate::TextProp,
    #[prop(optional, into)] value: Option<Signal<String>>,
    #[prop(optional, into)] on_value_change: Option<OnChange<String>>,
    children: Children,
) -> ViewNode {
    let value = match value {
        Some(signal) => {
            Controllable::controlled_for("DropdownMenuRadioGroup", "value", signal, on_value_change)
        }
        None => Controllable::uncontrolled(default_value.initial(), on_value_change),
    };
    menu_radio_group(Family::DROPDOWN, value, children)
}

/// A radio group in `family`.
pub(crate) fn menu_radio_group(
    family: Family,
    value: Controllable<String>,
    children: Children,
) -> ViewNode {
    let state = part_state("the radio group");
    provide_context(MenuRadioGroup::new(value));
    let group = state.radio_group();
    styled(&group, &family.slot("radio-group"), &[]);
    holding(group, children.build())
}

/// A radio item of the nearest [`DropdownMenuRadioGroup`], choosing
/// `value`.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuRadioItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    menu_radio_item(Family::DROPDOWN, value, disabled, on_select, children)
}

/// A radio item in `family`'s classes.
pub(crate) fn menu_radio_item(
    family: Family,
    value: String,
    disabled: BoolProp,
    on_select: OnSelect,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("the radio item");
    let group = use_context::<MenuRadioGroup>()
        .unwrap_or_else(|| panic!("a radio item must be inside its menu's radio group"));
    let theme = look();
    let item = state.radio_item(&group, &value, disabled, Some(on_select));
    style_item(
        &item,
        &family.slot("radio-item"),
        theme,
        "6px 8px 6px 32px",
        DropdownMenuItemVariant::Default,
        true,
        false,
    );
    if family.check_radius_xs {
        set(&item, &[("border-radius", "2px")]);
    }
    // The same span holding `<CircleIcon className="size-2 fill-current" />`.
    item_indicator(&item, false, Icon::Circle, 8.0, true, "aria-checked");
    holding(item, children)
}

/// A line between groups of items.
// `#[component]` names an unused `props` parameter for a component
// without props.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn DropdownMenuSeparator() -> ViewNode {
    menu_separator(Family::DROPDOWN)
}

/// A separator in `family`.
pub(crate) fn menu_separator(family: Family) -> ViewNode {
    let separator = part_state("the separator").separator();
    styled(
        &separator,
        &family.slot("separator"),
        &[("margin", "4px -4px"), ("height", "1px")],
    );
    set_color(&separator, "background-color", look().border);
    ViewNode::Element(separator)
}

/// A keyboard shortcut shown at the end of an item.
#[allow(non_snake_case)]
#[component]
pub fn DropdownMenuShortcut(children: Vec<ViewNode>) -> ViewNode {
    menu_shortcut(Family::DROPDOWN, children)
}

/// A shortcut in `family`.
pub(crate) fn menu_shortcut(family: Family, children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let shortcut = Element::create(&current_document(), "span").expect("create the shortcut");
    styled(
        &shortcut,
        &family.slot("shortcut"),
        &[
            ("margin-left", "auto"),
            // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
            // `tracking-widest`: 0.1em of the 12px text.
            ("letter-spacing", "1.2px"),
        ],
    );
    set_color(&shortcut, "color", theme.muted_foreground);
    holding(shortcut, children)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::Key;
    use crate::Theme;
    use crate::{with_theme, Button, ButtonProps, ButtonSize, ButtonVariant};

    struct Menu {
        document: Document,
        trigger: Element,
        selected: Rc<Cell<u32>>,
    }

    /// shadcn's usage example with a checkbox item, a radio group, a
    /// disabled and a destructive item, below a trigger 100px from the top.
    fn menu(theme: Theme) -> Menu {
        let document = Document::new(800, 600).unwrap();
        let selected = Rc::new(Cell::new(0));
        let count = selected.clone();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! {
                    <div style:padding="100px 200px">
                        <DropdownMenu>
                            <DropdownMenuTrigger>
                                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                                    "Open"
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuGroup>
                                    <DropdownMenuLabel>"My Account"</DropdownMenuLabel>
                                    <DropdownMenuItem on_select={move || count.set(count.get() + 1)}>
                                        "Profile"
                                        <DropdownMenuShortcut>"⇧⌘P"</DropdownMenuShortcut>
                                    </DropdownMenuItem>
                                    <DropdownMenuItem>"Billing"</DropdownMenuItem>
                                </DropdownMenuGroup>
                                <DropdownMenuSeparator />
                                <DropdownMenuGroup>
                                    <DropdownMenuItem>"Team"</DropdownMenuItem>
                                    <DropdownMenuItem disabled={true}>"Subscription"</DropdownMenuItem>
                                </DropdownMenuGroup>
                                <DropdownMenuCheckboxItem>"Status Bar"</DropdownMenuCheckboxItem>
                                <DropdownMenuRadioGroup default_value={"top"}>
                                    <DropdownMenuRadioItem value={"top"}>"Top"</DropdownMenuRadioItem>
                                    <DropdownMenuRadioItem value={"bottom"}>"Bottom"</DropdownMenuRadioItem>
                                </DropdownMenuRadioGroup>
                                <DropdownMenuItem variant={DropdownMenuItemVariant::Destructive}>
                                    "Log out"
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("dropdown-menu-trigger")
        })
        .expect("a trigger");
        Menu {
            document,
            trigger,
            selected,
        }
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    fn find(element: &Element, test: &dyn Fn(&Element) -> bool) -> Option<Element> {
        if test(element) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = find(&node, test) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    impl Menu {
        fn content(&self) -> Option<Element> {
            find(&self.document.body(), &|element| {
                attr(element, "role").as_deref() == Some("menu")
            })
        }

        fn item(&self, text: &str) -> Element {
            let content = self.content().expect("an open menu");
            find(&content, &|element| {
                attr(element, "role").is_some_and(|role| role.starts_with("menuitem"))
                    && element.text_content().unwrap().starts_with(text)
            })
            .unwrap_or_else(|| panic!("no item {text:?}"))
        }

        fn focused(&self) -> String {
            let focused = self.document.focused_element().unwrap().expect("focus");
            if focused.is_same_node(&self.trigger).unwrap() {
                return "trigger".to_owned();
            }
            match attr(&focused, "role").as_deref() {
                Some("menu") => "menu".to_owned(),
                _ => focused.text_content().unwrap(),
            }
        }

        fn is_open(&self) -> bool {
            attr(&self.trigger, "aria-expanded").as_deref() == Some("true")
        }

        fn press(&self, key: Key) {
            self.type_key(key.code(), key.text());
        }

        fn type_key(&self, code: i32, text: Option<&str>) {
            let none = Modifiers::NONE;
            self.document
                .dispatch_key_input(KeyEventType::Down, code, text, text, none)
                .unwrap();
            self.document
                .dispatch_key_input(KeyEventType::Up, code, text, None, none)
                .unwrap();
            self.document.update_all().unwrap();
        }

        fn mouse(&self, kinds: &[MouseEventType], x: f32, y: f32) {
            for kind in kinds {
                self.document
                    .dispatch_mouse_event(*kind, x, y, MouseButton::Main, Modifiers::NONE)
                    .unwrap();
            }
            self.document.update_all().unwrap();
        }

        /// Lets the open and close animations end.
        fn settle(&self) {
            crate::test_support::end_motion(&self.document);
        }

        fn click_at(&self, element: &Element) {
            let rect = element.bounding_rect().unwrap().expect("a box");
            let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            self.mouse(
                &[
                    MouseEventType::Move,
                    MouseEventType::Down,
                    MouseEventType::Up,
                ],
                x,
                y,
            );
        }
    }

    #[test]
    fn menu_trigger_is_wired_for_assistive_technology() {
        let menu = menu(Theme::LIGHT);
        let trigger = &menu.trigger;
        assert_eq!(
            attr(trigger, "data-slot").as_deref(),
            Some("dropdown-menu-trigger")
        );
        assert_eq!(attr(trigger, "aria-haspopup").as_deref(), Some("menu"));
        assert_eq!(attr(trigger, "aria-expanded").as_deref(), Some("false"));
        assert_eq!(attr(trigger, "data-state").as_deref(), Some("closed"));
        assert_eq!(attr(trigger, "aria-controls"), None);
        assert!(
            menu.content().is_none(),
            "a closed menu is not in the document"
        );

        trigger.focus().unwrap();
        menu.press(Key::Enter);
        let content = menu.content().expect("open");
        assert_eq!(
            attr(trigger, "aria-controls"),
            attr(&content, "id"),
            "aria-controls names the menu"
        );
        assert_eq!(attr(&content, "aria-labelledby"), attr(trigger, "id"));
        assert_eq!(attr(&content, "data-state").as_deref(), Some("open"));
        assert_eq!(attr(trigger, "data-state").as_deref(), Some("open"));
        let disabled = menu.item("Subscription");
        assert_eq!(attr(&disabled, "aria-disabled").as_deref(), Some("true"));
        assert_eq!(attr(&disabled, "data-disabled").as_deref(), Some(""));
    }

    #[test]
    fn menu_keyboard_opens_moves_wraps_and_activates() {
        let menu = menu(Theme::LIGHT);
        menu.trigger.focus().unwrap();
        menu.press(Key::ArrowDown);
        assert!(menu.is_open());
        assert_eq!(menu.focused(), "Profile⇧⌘P");
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Billing");
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Team");
        // The disabled "Subscription" is skipped.
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Status Bar");
        menu.press(Key::End);
        assert_eq!(menu.focused(), "Log out");
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Profile⇧⌘P", "ArrowDown wraps to the first");
        menu.press(Key::ArrowUp);
        assert_eq!(menu.focused(), "Log out", "ArrowUp wraps to the last");
        menu.press(Key::Home);
        assert_eq!(menu.focused(), "Profile⇧⌘P");

        menu.press(Key::Enter);
        assert_eq!(menu.selected.get(), 1, "on_select ran");
        assert!(!menu.is_open());
        menu.settle();
        assert!(menu.content().is_none());
        assert_eq!(menu.focused(), "trigger");
    }

    #[test]
    fn menu_arrow_up_opens_on_the_last_item_and_escape_returns_focus() {
        let menu = menu(Theme::LIGHT);
        menu.trigger.focus().unwrap();
        menu.press(Key::ArrowUp);
        assert_eq!(menu.focused(), "Log out");
        menu.press(Key::Escape);
        assert!(!menu.is_open());
        assert_eq!(menu.focused(), "trigger");
        menu.press(Key::Space);
        assert!(menu.is_open());
        assert_eq!(menu.focused(), "Profile⇧⌘P");
        menu.press(Key::Tab);
        assert!(!menu.is_open(), "Tab closes the menu");
    }

    #[test]
    fn menu_typeahead_moves_to_the_matching_item() {
        let menu = menu(Theme::LIGHT);
        menu.trigger.focus().unwrap();
        menu.press(Key::ArrowDown);
        menu.type_key(84, Some("t"));
        assert_eq!(menu.focused(), "Team");
        menu.document.advance_time_by(1500.0).unwrap();
        // One character searches from the item after the focused one,
        // wrapping, so typing it again cycles through its items.
        menu.type_key(66, Some("b"));
        assert_eq!(menu.focused(), "Bottom");
        menu.type_key(66, Some("b"));
        assert_eq!(menu.focused(), "Billing", "wrapped past Log out");
        menu.document.advance_time_by(1500.0).unwrap();
        // Characters typed within a second make one search string.
        menu.type_key(76, Some("l"));
        assert_eq!(menu.focused(), "Log out");
        menu.document.advance_time_by(1500.0).unwrap();
        menu.type_key(83, Some("s"));
        assert_eq!(
            menu.focused(),
            "Status Bar",
            "the disabled Subscription is skipped"
        );
        menu.type_key(84, Some("t"));
        assert_eq!(menu.focused(), "Status Bar", "\"st\" still matches it");
    }

    #[test]
    fn menu_pointer_opens_below_the_trigger_and_an_outside_press_closes() {
        let menu = menu(Theme::LIGHT);
        menu.click_at(&menu.trigger);
        assert!(menu.is_open());
        assert_eq!(menu.focused(), "menu", "a press focuses the menu itself");
        menu.settle();
        let content = menu.content().unwrap();
        let anchor = menu.trigger.bounding_rect().unwrap().unwrap();
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.y, anchor.y + anchor.height + 4.0, "sideOffset 4 below");
        assert_eq!(rect.x, anchor.x, "aligned at the start");
        assert_eq!(attr(&content, "data-side").as_deref(), Some("bottom"));
        assert_eq!(attr(&content, "data-align").as_deref(), Some("start"));

        menu.mouse(&[MouseEventType::Down, MouseEventType::Up], 790.0, 590.0);
        assert!(!menu.is_open());
        assert_eq!(
            attr(&content, "data-state").as_deref(),
            Some("closed"),
            "the menu stays for its exit animation"
        );
        menu.settle();
        assert!(menu.content().is_none());
        assert_eq!(menu.focused(), "trigger", "focus returns to the trigger");
    }

    #[test]
    fn menu_flips_above_a_trigger_near_the_bottom_of_the_viewport() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style:padding="540px 200px 30px">
                        <DropdownMenu>
                            <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem>"One"</DropdownMenuItem>
                                <DropdownMenuItem>"Two"</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("dropdown-menu-trigger")
        })
        .unwrap();
        let anchor = trigger.bounding_rect().unwrap().unwrap();
        assert_eq!(anchor.y, 540.0, "an unscrolled page");
        trigger.focus().unwrap();
        let key = Key::Enter;
        let none = Modifiers::NONE;
        document
            .dispatch_key_input(KeyEventType::Down, key.code(), key.text(), key.text(), none)
            .unwrap();
        document.update_all().unwrap();
        crate::test_support::end_motion(&document);
        let content = find(&document.body(), &|element| {
            attr(element, "role").as_deref() == Some("menu")
        })
        .expect("open");
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!(attr(&content, "data-side").as_deref(), Some("top"));
        assert_eq!(rect.y + rect.height + 4.0, anchor.y, "{rect:?} {anchor:?}");
        // The press lands where the item is drawn.
        let one = find(&content, &|element| {
            attr(element, "role").as_deref() == Some("menuitem")
        })
        .unwrap();
        let item = one.bounding_rect().unwrap().unwrap();
        let hit = document
            .hit_test(item.x + 4.0, item.y + 4.0)
            .unwrap()
            .expect("a hit");
        assert!(one.contains(&hit).unwrap());
    }

    #[test]
    fn menu_items_take_focus_and_its_style_from_the_pointer() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let menu = menu(theme);
            menu.click_at(&menu.trigger);
            let profile = menu.item("Profile");
            let background = |element: &Element| element.computed_style().unwrap().background_color;
            assert_eq!(background(&profile).a, 0.0);
            let rect = profile.bounding_rect().unwrap().unwrap();
            menu.mouse(&[MouseEventType::Move], rect.x + 4.0, rect.y + 4.0);
            assert_eq!(menu.focused(), "Profile⇧⌘P");
            assert_eq!(background(&profile), theme.accent.color());
            assert_eq!(
                profile.computed_style().unwrap().color,
                theme.accent_foreground.color()
            );
            // The disabled item ignores the pointer and its opacity is 50%.
            let disabled = menu.item("Subscription");
            assert_eq!(disabled.computed_style().unwrap().opacity, 0.5);
            let rect = disabled.bounding_rect().unwrap().unwrap();
            menu.mouse(&[MouseEventType::Move], rect.x + 4.0, rect.y + 4.0);
            assert_eq!(menu.focused(), "menu");
            assert_eq!(background(&profile).a, 0.0);

            let logout = menu.item("Log out");
            assert_eq!(
                logout.computed_style().unwrap().color,
                theme.destructive.color()
            );
            let rect = logout.bounding_rect().unwrap().unwrap();
            menu.mouse(&[MouseEventType::Move], rect.x + 4.0, rect.y + 4.0);
            let focused = background(&logout);
            assert!(focused.a > 0.0 && focused.a < 0.25, "{focused:?}");
        }
    }

    #[test]
    fn menu_checkbox_and_radio_items_change_their_state() {
        let menu = menu(Theme::LIGHT);
        menu.click_at(&menu.trigger);
        let status = menu.item("Status Bar");
        assert_eq!(attr(&status, "role").as_deref(), Some("menuitemcheckbox"));
        assert_eq!(attr(&status, "aria-checked").as_deref(), Some("false"));
        let check = find(&status, &|element| {
            element.local_name().unwrap().as_deref() == Some("svg")
        })
        .expect("a check");
        assert_eq!(
            format!("{:?}", check.computed_style().unwrap().visibility),
            "Hidden",
            "an unchecked item hides its check"
        );
        menu.click_at(&status);
        assert!(!menu.is_open(), "choosing an item closes the menu");
        assert_eq!(attr(&status, "aria-checked").as_deref(), Some("true"));
        assert_eq!(attr(&status, "data-state").as_deref(), Some("checked"));

        menu.trigger.focus().unwrap();
        menu.press(Key::Enter);
        let (top, bottom) = (menu.item("Top"), menu.item("Bottom"));
        assert_eq!(attr(&top, "role").as_deref(), Some("menuitemradio"));
        assert_eq!(attr(&top, "aria-checked").as_deref(), Some("true"));
        assert_eq!(attr(&bottom, "aria-checked").as_deref(), Some("false"));
        // Only the chosen radio item shows its dot, only a checked
        // checkbox item its check.
        let shows = |item: &Element| {
            let icon = find(item, &|element| {
                element.local_name().unwrap().as_deref() == Some("svg")
            })
            .expect("an indicator");
            format!("{:?}", icon.computed_style().unwrap().visibility) == "Visible"
        };
        assert!(shows(&top) && !shows(&bottom), "the chosen dot only");
        assert!(
            shows(&menu.item("Status Bar")),
            "the check of a checked item"
        );
        bottom.focus().unwrap();
        menu.press(Key::Space);
        assert!(!menu.is_open());
        assert_eq!(attr(&top, "aria-checked").as_deref(), Some("false"));
        assert_eq!(attr(&bottom, "aria-checked").as_deref(), Some("true"));
    }

    /// A menu item that opens a dialog: closing the dialog returns focus to
    /// the menu's trigger (APG dialog pattern), because the menu closes,
    /// focusing its trigger, before the item's action runs.
    #[test]
    fn a_dialog_opened_from_an_item_returns_focus_to_the_trigger() {
        use crate::{
            Dialog, DialogContent, DialogContentProps, DialogProps, DialogTitle, DialogTitleProps,
        };
        let document = Document::new(800, 600).unwrap();
        let dialog = with_document(&document, || {
            crate::primitives::DialogState::new(crate::primitives::DialogOptions::default())
        });
        let given = dialog.clone();
        let opener = dialog.clone();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style:padding="100px 200px">
                        <DropdownMenu>
                            <DropdownMenuTrigger>
                                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                                    "Open"
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem on_select={move || opener.set_open(true)}>
                                    "Rename"
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                        <Dialog state={given}>
                            <DialogContent>
                                <DialogTitle>"Rename"</DialogTitle>
                            </DialogContent>
                        </Dialog>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("dropdown-menu-trigger")
        })
        .expect("a trigger");
        let menu = Menu {
            document: document.clone(),
            trigger: trigger.clone(),
            selected: Rc::new(Cell::new(0)),
        };
        trigger.focus().unwrap();
        menu.press(Key::Enter);
        assert!(menu.is_open());
        assert_eq!(menu.focused(), "Rename");
        menu.press(Key::Enter);
        assert!(!menu.is_open());
        assert!(dialog.is_open(), "the item opened the dialog");
        menu.press(Key::Escape);
        assert!(!dialog.is_open());
        // Focus returns once the dialog's closing animation ends.
        crate::test_support::end_motion(&document);
        assert_eq!(menu.focused(), "trigger");
    }

    /// A menu that goes away while open takes its content with it, and the
    /// page takes presses again.
    #[test]
    fn a_menu_disposed_while_open_leaves_nothing_behind() {
        let document = Document::new(800, 600).unwrap();
        let mut wrapper = None;
        let scope = with_document(&document, || {
            div::prelude::create_scope(|| {
                let view = with_theme(Theme::LIGHT, || {
                    view! {
                        <div>
                            <DropdownMenu>
                                <DropdownMenuTrigger>
                                    <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                                        "Open"
                                    </Button>
                                </DropdownMenuTrigger>
                                <DropdownMenuContent>
                                    <DropdownMenuItem>"Delete"</DropdownMenuItem>
                                </DropdownMenuContent>
                            </DropdownMenu>
                        </div>
                    }
                });
                let ViewNode::Element(element) = view else {
                    panic!("an element");
                };
                wrapper = Some(element);
            })
        });
        let wrapper = wrapper.expect("the view");
        document.body().append_child(&wrapper).unwrap();
        document.update_all().unwrap();
        let trigger = find(&wrapper, &|element| {
            attr(element, "data-slot").as_deref() == Some("dropdown-menu-trigger")
        })
        .expect("a trigger");
        let menu = Menu {
            document: document.clone(),
            trigger: trigger.clone(),
            selected: Rc::new(Cell::new(0)),
        };
        menu.click_at(&trigger);
        let open_menu = || {
            find(&document.body(), &|element| {
                attr(element, "role").as_deref() == Some("menu")
            })
        };
        assert!(open_menu().is_some(), "the menu opens");
        // Outside any document, as when the app goes away with it open.
        wrapper.detach().unwrap();
        div::prelude::dispose_scope(scope);
        assert!(open_menu().is_none(), "the menu went with the component");
        let clicks = Rc::new(Cell::new(0));
        let button = with_document(&document, || {
            let button = Element::create(&document, "button").unwrap();
            button.set_text("Page").unwrap();
            let count = clicks.clone();
            button
                .on("click", move |_| count.set(count.get() + 1))
                .unwrap();
            document.body().append_child(&button).unwrap();
            button
        });
        document.update_all().unwrap();
        menu.click_at(&button);
        assert_eq!(clicks.get(), 1, "the page takes presses again");
        document.begin_frame(16.0).unwrap();
    }

    /// A menu with a submenu, its trigger `left` pixels from the left.
    fn sub_menu(left: u32) -> Menu {
        let document = Document::new(800, 600).unwrap();
        let selected = Rc::new(Cell::new(0));
        let count = selected.clone();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style:padding={format!("100px {left}px")}>
                        <DropdownMenu>
                            <DropdownMenuTrigger>
                                <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                                    "Open"
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent>
                                <DropdownMenuItem>"Profile"</DropdownMenuItem>
                                <DropdownMenuSub>
                                    <DropdownMenuSubTrigger>"Invite users"</DropdownMenuSubTrigger>
                                    <DropdownMenuSubContent>
                                        <DropdownMenuItem on_select={move || count.set(count.get() + 1)}>
                                            "Email"
                                        </DropdownMenuItem>
                                        <DropdownMenuItem>"Message"</DropdownMenuItem>
                                    </DropdownMenuSubContent>
                                </DropdownMenuSub>
                                <DropdownMenuItem>"Settings"</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("dropdown-menu-trigger")
        })
        .expect("a trigger");
        Menu {
            document,
            trigger,
            selected,
        }
    }

    impl Menu {
        /// The open submenu's content.
        fn sub_content(&self) -> Option<Element> {
            find(&self.document.body(), &|element| {
                attr(element, "data-slot").as_deref() == Some("dropdown-menu-sub-content")
                    && element.is_connected().unwrap()
            })
        }

        fn sub_item(&self, text: &str) -> Element {
            let content = self.sub_content().expect("an open submenu");
            find(&content, &|element| {
                attr(element, "role").as_deref() == Some("menuitem")
                    && element.text_content().unwrap() == text
            })
            .unwrap_or_else(|| panic!("no submenu item {text:?}"))
        }

        fn move_to(&self, x: f32, y: f32) {
            self.mouse(&[MouseEventType::Move], x, y);
        }
    }

    fn rect(element: &Element) -> div::Rect {
        element.bounding_rect().unwrap().expect("a box")
    }

    #[test]
    fn a_submenu_opens_and_closes_from_the_keyboard() {
        let menu = sub_menu(200);
        with_document(&menu.document, || menu.trigger.focus().unwrap());
        menu.press(Key::Enter);
        assert_eq!(menu.focused(), "Profile");
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Invite users");
        let trigger = menu.item("Invite users");
        assert_eq!(attr(&trigger, "aria-haspopup").as_deref(), Some("menu"));
        assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("false"));
        menu.press(Key::ArrowRight);
        assert_eq!(
            menu.focused(),
            "Email",
            "ArrowRight opens it on its first item"
        );
        menu.settle();
        assert_eq!(attr(&trigger, "aria-expanded").as_deref(), Some("true"));
        assert_eq!(attr(&trigger, "data-state").as_deref(), Some("open"));
        let content = menu.sub_content().unwrap();
        assert_eq!(
            attr(&trigger, "aria-controls"),
            attr(&content, "id"),
            "the trigger names the submenu"
        );
        assert_eq!(attr(&content, "data-side").as_deref(), Some("right"));
        let (beside, first) = (rect(&trigger), rect(&menu.sub_item("Email")));
        assert!(
            (first.x - (beside.x + beside.width) - 5.0).abs() < 0.5,
            "right of the trigger: {first:?} beside {beside:?}"
        );
        assert!(
            (first.y - beside.y).abs() < 0.5,
            "its first item level with the trigger: {first:?} beside {beside:?}"
        );
        menu.press(Key::ArrowDown);
        assert_eq!(menu.focused(), "Message", "arrows move inside the submenu");
        menu.press(Key::ArrowLeft);
        menu.settle();
        assert!(menu.sub_content().is_none(), "ArrowLeft closes it");
        assert_eq!(menu.focused(), "Invite users");
        assert!(menu.is_open(), "and leaves the menu open");
        menu.press(Key::Enter);
        assert_eq!(menu.focused(), "Email", "Enter opens it");
        menu.press(Key::Escape);
        menu.settle();
        assert!(menu.sub_content().is_none(), "Escape closes the submenu");
        assert_eq!(menu.focused(), "Invite users");
        assert!(menu.is_open());
        menu.press(Key::Space);
        assert_eq!(menu.focused(), "Email", "Space opens it");
        menu.press(Key::Enter);
        assert_eq!(menu.selected.get(), 1, "Enter chooses the item");
        assert!(!menu.is_open(), "and closes every menu");
        menu.settle();
        assert!(menu.content().is_none() && menu.sub_content().is_none());
        assert_eq!(menu.focused(), "trigger");
        menu.press(Key::Enter);
        menu.press(Key::ArrowDown);
        menu.press(Key::ArrowRight);
        menu.press(Key::Tab);
        assert!(!menu.is_open(), "Tab closes every menu");
        menu.settle();
        assert!(menu.sub_content().is_none());
    }

    #[test]
    fn the_pointer_opens_a_submenu_and_may_head_for_it() {
        let menu = sub_menu(200);
        menu.click_at(&menu.trigger);
        menu.settle();
        let trigger = menu.item("Invite users");
        let beside = rect(&trigger);
        let middle = beside.y + beside.height / 2.0;
        menu.move_to(beside.x + 20.0, middle);
        assert!(menu.sub_content().is_some(), "hovering opens it");
        assert_eq!(
            menu.focused(),
            "Invite users",
            "without moving focus into it"
        );
        menu.settle();
        // Down and to the right, across Settings, toward the submenu.
        let sub = rect(&menu.sub_content().unwrap());
        let settings = rect(&menu.item("Settings"));
        menu.move_to(sub.x - 3.0, middle);
        menu.move_to(sub.x - 1.0, settings.y + settings.height / 2.0);
        assert!(
            menu.sub_content().is_some(),
            "heading for the submenu keeps it open"
        );
        assert_eq!(menu.focused(), "Invite users");
        let message = rect(&menu.sub_item("Message"));
        menu.move_to(message.x + 10.0, message.y + message.height / 2.0);
        assert_eq!(menu.focused(), "Message");
        // Back to the trigger, then straight down onto Settings.
        menu.move_to(beside.x + beside.width / 2.0, middle);
        assert!(menu.sub_content().is_some());
        menu.move_to(
            beside.x + beside.width / 2.0,
            settings.y + settings.height / 2.0,
        );
        menu.settle();
        assert!(menu.sub_content().is_none(), "moving away closes it");
        assert_eq!(menu.focused(), "Settings");
        // The grace area lasts 300ms.
        menu.move_to(beside.x + 20.0, middle);
        menu.settle();
        let sub = rect(&menu.sub_content().unwrap());
        menu.move_to(sub.x - 3.0, middle);
        menu.move_to(sub.x - 1.0, settings.y + settings.height / 2.0 - 4.0);
        assert!(menu.sub_content().is_some());
        menu.document.advance_time_by(400.0).unwrap();
        menu.move_to(sub.x - 1.0, settings.y + settings.height / 2.0);
        menu.settle();
        assert!(menu.sub_content().is_none(), "a late move closes it");
        assert_eq!(menu.focused(), "Settings");
        // A click in the submenu chooses and closes every menu.
        menu.move_to(beside.x + 20.0, middle);
        menu.settle();
        menu.click_at(&menu.sub_item("Email"));
        assert_eq!(menu.selected.get(), 1);
        assert!(!menu.is_open());
        menu.settle();
        assert!(menu.sub_content().is_none());
        assert_eq!(menu.focused(), "trigger");
    }

    #[test]
    fn a_submenu_flips_left_at_the_window_edge() {
        let menu = sub_menu(680);
        menu.click_at(&menu.trigger);
        menu.settle();
        let trigger = menu.item("Invite users");
        let beside = rect(&trigger);
        menu.move_to(beside.x + 10.0, beside.y + beside.height / 2.0);
        menu.settle();
        let content = menu.sub_content().expect("open");
        assert_eq!(attr(&content, "data-side").as_deref(), Some("left"));
        let sub = rect(&content);
        assert!(
            (sub.x + sub.width - beside.x).abs() < 0.5,
            "left of the trigger: {sub:?} beside {beside:?}"
        );
        assert!(sub.x >= 0.0);
    }
}
