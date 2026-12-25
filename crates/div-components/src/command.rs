//! Command: shadcn/ui `command.tsx` over the command primitive
//! ([`CommandState`], cmdk's behaviour written for Div).
//!
//! The class lists are `command.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`:
//! - the root `flex h-full w-full flex-col overflow-hidden rounded-md
//!   bg-popover text-popover-foreground`;
//! - the input's wrapper `flex h-9 items-center gap-2 border-b px-3`, with
//!   Lucide's search icon `size-4 shrink-0 opacity-50`, and the input `flex
//!   h-10 w-full rounded-md bg-transparent py-3 text-sm outline-hidden
//!   placeholder:text-muted-foreground disabled:cursor-not-allowed
//!   disabled:opacity-50`;
//! - the list `max-h-[300px] scroll-py-1 overflow-x-hidden overflow-y-auto`;
//! - the empty element `py-6 text-center text-sm`;
//! - the group `overflow-hidden p-1 text-foreground`, its heading
//!   (`[&_[cmdk-group-heading]]:`) `px-2 py-1.5 text-xs font-medium
//!   text-muted-foreground`;
//! - the separator `-mx-1 h-px bg-border`;
//! - the item `relative flex cursor-default items-center gap-2 rounded-sm
//!   px-2 py-1.5 text-sm outline-hidden select-none
//!   data-[disabled=true]:pointer-events-none data-[disabled=true]:opacity-50
//!   data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground`,
//!   its icons `text-muted-foreground` unless they have a color of their own;
//! - the shortcut `ml-auto text-xs tracking-widest text-muted-foreground`.
//!
//! Inside a [`crate::Combobox`] the command is the combobox's, and its items
//! choose the combobox's value. Not built: `CommandDialog` (the command in a
//! dialog).

use div::prelude::*;
use div::typed_style::{Declaration, PseudoStyleTarget, Style, StyleProperty, StyleValue};

use crate::css::{set, set_border, set_color, styled};
use crate::current_theme;
use crate::icons::{icon_element, Icon};
use crate::primitives::command::OnCommandSelect;
use crate::primitives::{ComboboxState, CommandOptions, CommandState};
use crate::states::{theme_name, StateRules, Target, When};

/// The nearest command's state.
fn part_state(part: &str) -> CommandState {
    use_context::<CommandState>().unwrap_or_else(|| panic!("{part} must be inside a Command"))
}

fn holding(element: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The command root: provides its state (`state`; else, inside a
/// [`crate::Combobox`], the combobox's; else a new one) to the parts in
/// `children`.
#[allow(non_snake_case)]
#[component]
pub fn Command(
    #[prop(optional, into)] state: Option<CommandState>,
    children: Children,
) -> ViewNode {
    let state = state
        .or_else(|| use_context::<ComboboxState>().map(|combobox| combobox.command().clone()))
        .unwrap_or_else(|| CommandState::new(CommandOptions::default()));
    provide_context(state.clone());
    let theme = current_theme();
    let root = state.root();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    styled(
        &root,
        "command",
        &[
            ("display", "flex"),
            ("height", "100%"),
            ("width", "100%"),
            ("flex-direction", "column"),
            ("overflow", "hidden"),
            ("border-radius", &radius),
        ],
    );
    set_color(&root, "background-color", theme.popover);
    set_color(&root, "color", theme.popover_foreground);
    holding(root, children.build())
}

/// The search field, with `placeholder` while empty.
#[allow(non_snake_case)]
#[component]
pub fn CommandInput(
    #[prop(optional, into)] placeholder: Option<&'static str>,
    #[prop(optional)] disabled: bool,
) -> ViewNode {
    let state = part_state("CommandInput");
    let theme = current_theme();
    let wrapper = crate::css::element(
        "div",
        "command-input-wrapper",
        &[
            ("display", "flex"),
            ("height", "36px"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("padding", "0px 12px"),
            ("border-bottom-width", "1px"),
            ("border-bottom-style", "solid"),
        ],
    );
    set_color(&wrapper, "border-bottom-color", theme.border);
    // `<SearchIcon className="size-4 shrink-0 opacity-50" />`.
    let icon = icon_element(Icon::Search, 16.0);
    set(&icon, &[("flex-shrink", "0"), ("opacity", "0.5")]);
    wrapper.append_child(&icon).expect("hold the icon");
    let input = state.input();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    styled(
        &input,
        "command-input",
        &[
            ("display", "flex"),
            ("height", "40px"),
            ("width", "100%"),
            ("border-radius", &radius),
            ("padding", "12px 0px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("outline-style", "none"),
        ],
    );
    // An `input` loses its native look and border to Tailwind's preflight.
    input
        .set_native_appearance(false)
        .expect("authored input appearance");
    set_border(&input, "0");
    set_color(&input, "background-color", "transparent");
    set_color(&input, "color", theme.popover_foreground);
    if let Some(placeholder) = placeholder {
        input
            .set_attribute("placeholder", placeholder)
            .expect("set the placeholder");
    }
    if disabled {
        input.set_attribute("disabled", "").expect("disable");
        set(&input, &[("cursor", "not-allowed"), ("opacity", "0.5")]);
    }
    // `placeholder:text-muted-foreground`
    let placeholder_style: Style = [Declaration {
        property: StyleProperty::Color,
        value: StyleValue::Color(theme.muted_foreground.color()),
    }]
    .into_iter()
    .collect();
    input
        .set_pseudo_style(PseudoStyleTarget::Placeholder, &placeholder_style)
        .expect("set the placeholder style");
    wrapper.append_child(&input).expect("hold the input");
    ViewNode::Element(wrapper)
}

/// The list holding the groups, items, separators and the empty element.
#[allow(non_snake_case)]
#[component]
pub fn CommandList(children: Vec<ViewNode>) -> ViewNode {
    let list = part_state("CommandList").list();
    styled(
        &list,
        "command-list",
        &[
            ("max-height", "300px"),
            ("scroll-padding-top", "4px"),
            ("scroll-padding-bottom", "4px"),
            ("overflow-x", "hidden"),
            ("overflow-y", "auto"),
        ],
    );
    holding(list, children)
}

/// Shown when the search leaves no item.
#[allow(non_snake_case)]
#[component]
pub fn CommandEmpty(children: Vec<ViewNode>) -> ViewNode {
    let empty = part_state("CommandEmpty").empty();
    styled(
        &empty,
        "command-empty",
        &[
            ("padding", "24px 0px"),
            ("text-align", "center"),
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
        ],
    );
    holding(empty, children)
}

/// A group of items under `heading`.
#[allow(non_snake_case)]
#[component]
pub fn CommandGroup(
    #[prop(optional, into)] heading: Option<&'static str>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let group = part_state("CommandGroup").group(heading);
    styled(
        &group.element,
        "command-group",
        &[("overflow", "hidden"), ("padding", "4px")],
    );
    set_color(&group.element, "color", theme.foreground);
    if heading.is_some() {
        let heading = group
            .element
            .first_child()
            .ok()
            .flatten()
            .expect("the heading");
        set(
            &heading,
            &[
                ("padding", "6px 8px"),
                // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
                ("font-size", "12px"),
                ("line-height", "calc(1 / 0.75)"),
                ("font-weight", "500"),
            ],
        );
        set_color(&heading, "color", theme.muted_foreground);
    }
    for child in children {
        mount_view(&group.items, child);
    }
    ViewNode::Element(group.element)
}

/// A line between groups.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn CommandSeparator() -> ViewNode {
    let separator = part_state("CommandSeparator").separator();
    styled(
        &separator,
        "command-separator",
        &[("margin", "0px -4px"), ("height", "1px")],
    );
    set_color(&separator, "background-color", current_theme().border);
    ViewNode::Element(separator)
}

/// An item that the search matches by `value` and `keywords`; choosing it
/// runs `on_select` with its value (inside a [`crate::Combobox`], after
/// choosing the combobox's value).
#[allow(non_snake_case)]
#[component]
pub fn CommandItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] keywords: Vec<&'static str>,
    #[prop(optional)] disabled: bool,
    #[prop(optional, into)] on_select: Option<OnCommandSelect>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let item = match use_context::<ComboboxState>() {
        Some(combobox) => combobox.item(&value, &keywords, disabled, on_select),
        None => part_state("CommandItem").item(&value, &keywords, disabled, on_select),
    };
    style_item(&item);
    holding(item, children)
}

/// The item's classes.
pub(crate) fn style_item(item: &Element) {
    let theme = current_theme();
    // `rounded-sm`: calc(var(--radius) * 0.6).
    let radius = format!("{}px", theme.radius * 0.6);
    styled(
        item,
        "command-item",
        &[
            ("position", "relative"),
            ("cursor", "default"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("border-radius", &radius),
            ("padding", "6px 8px"),
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("outline-style", "none"),
            ("user-select", "none"),
        ],
    );
    // `flex` in the class: the primitive hides a filtered item with an
    // inline `display: none` and shows it again by removing that.
    StateRules::default()
        .rule(&[], |rule| {
            rule.set("display", "flex")
                .set("background-color", "transparent")
        })
        .rule(&[When::Attribute("data-selected", "true")], |rule| {
            rule.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[When::Attribute("data-disabled", "true")], |rule| {
            rule.set("pointer-events", "none").set("opacity", "0.5")
        })
        // `[&_svg:not([class*='text-'])]:text-muted-foreground`.
        .rule_on(Target::Descendant("svg"), &[], |rule| {
            rule.set("color", theme.muted_foreground)
        })
        .apply(item, &format!("div-command-item-{}", theme_name(theme)));
}

/// A keyboard shortcut shown at the end of an item.
#[allow(non_snake_case)]
#[component]
pub fn CommandShortcut(children: Vec<ViewNode>) -> ViewNode {
    let shortcut = crate::css::element(
        "span",
        "command-shortcut",
        &[
            ("margin-left", "auto"),
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
            // `tracking-widest`: 0.1em of the 12px text.
            ("letter-spacing", "1.2px"),
        ],
    );
    set_color(&shortcut, "color", current_theme().muted_foreground);
    holding(shortcut, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::test_support::slot;
    use crate::{with_theme, Theme};

    fn page() -> (Driver, CommandState) {
        let document = Document::new(800, 600).unwrap();
        let state = with_document(&document, || {
            let state = CommandState::new(CommandOptions::default());
            let held = state.clone();
            let view = with_theme(Theme::LIGHT, move || {
                let state = held;
                view! {
                    <div style="padding: 40px; width: 450px">
                        <Command state={state}>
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
                                </CommandGroup>
                            </CommandList>
                        </Command>
                    </div>
                }
            });
            mount_view(&document.body(), view);
            state
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        (driver, state)
    }

    fn shown(element: &Element) -> bool {
        element
            .bounding_rect()
            .unwrap()
            .is_some_and(|rect| rect.height > 0.0)
    }

    #[test]
    fn the_parts_have_the_pinned_sizes_and_colors() {
        let (driver, _) = page();
        let body = driver.document.body();
        let theme = Theme::LIGHT;
        let root = slot(&body, "command").expect("the root");
        let wrapper = slot(&root, "command-input-wrapper").unwrap();
        let input = slot(&root, "command-input").unwrap();
        let (r, w, i) = (
            root.bounding_rect().unwrap().unwrap(),
            wrapper.bounding_rect().unwrap().unwrap(),
            input.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(r.width, 450.0, "w-full");
        assert_eq!(w.height, 36.0, "h-9, the border-b inside (border-box)");
        assert_eq!(i.height, 40.0, "h-10");
        let icon = wrapper.first_child().unwrap().unwrap();
        let icon_box = icon.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (icon_box.x, icon_box.width),
            (r.x + 12.0, 16.0),
            "px-3, size-4"
        );
        assert_eq!(i.x, icon_box.x + 16.0 + 8.0, "gap-2");
        let group = slot(&root, "command-group").unwrap();
        let heading = group.first_child().unwrap().unwrap();
        assert_eq!(
            heading.computed_style().unwrap().color,
            theme.muted_foreground.color()
        );
        let calendar = slot(&root, "command-item").unwrap();
        let item = calendar.bounding_rect().unwrap().unwrap();
        assert_eq!(item.x, r.x + 4.0, "the group's p-1");
        assert_eq!(item.height, 32.0, "py-1.5 and text-sm");
        assert_eq!(
            calendar.get_attribute("data-selected").unwrap().as_deref(),
            Some("true"),
            "the first item is active"
        );
        assert_eq!(
            calendar.computed_style().unwrap().background_color,
            theme.accent.color()
        );
    }

    #[test]
    #[ignore = "engine gap: a flex column with `height: 100%` in an auto-height block lays out 0px tall (CSS 2 10.5 makes it auto), so the list collapses; reported to the engine lane"]
    fn the_list_takes_its_content_height_and_the_separator_spans_its_margins() {
        let (driver, _) = page();
        let body = driver.document.body();
        let root = slot(&body, "command").unwrap();
        let list = slot(&root, "command-list").unwrap();
        let r = root.bounding_rect().unwrap().unwrap();
        let l = list.bounding_rect().unwrap().unwrap();
        assert_eq!(
            l.height,
            list.scroll_height().unwrap() as f32,
            "no scrolling"
        );
        assert!(l.height > 150.0, "{l:?}");
        let separator = slot(&root, "command-separator").unwrap();
        let line = separator.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (line.x, line.width, line.height),
            (r.x - 4.0, 458.0, 1.0),
            "-mx-1 h-px"
        );
    }

    fn item(root: &Element, value: &str) -> Element {
        let mut stack = vec![root.clone()];
        while let Some(element) = stack.pop() {
            if element.get_attribute("data-value").unwrap().as_deref() == Some(value) {
                return element;
            }
            let mut child = element.first_child().unwrap();
            while let Some(node) = child {
                stack.push(node.clone());
                child = node.next_sibling().unwrap();
            }
        }
        panic!("no item {value:?}")
    }

    #[test]
    fn a_search_filters_and_the_empty_element_shows_when_nothing_is_left() {
        let (mut driver, state) = page();
        let body = driver.document.body();
        let empty = slot(&body, "command-empty").unwrap();
        assert!(empty.get_attribute("hidden").unwrap().is_some());
        with_document(&driver.document, || state.set_search("prof"));
        driver.frames(32.0);
        // The search reorders the groups: find the items by value.
        let (calendar, profile) = (item(&body, "Calendar"), item(&body, "Profile"));
        assert!(shown(&profile));
        assert!(!shown(&calendar), "filtered out");
        assert_eq!(
            calendar.get_attribute("hidden").unwrap().as_deref(),
            Some("")
        );
        with_document(&driver.document, || state.set_search("zzz"));
        driver.frames(32.0);
        assert_eq!(
            empty.get_attribute("hidden").unwrap(),
            None,
            "the empty element shows"
        );
    }
}
