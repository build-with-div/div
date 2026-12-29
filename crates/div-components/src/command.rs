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
//! choose the combobox's value.
//!
//! [`CommandDialog`] is the command in a [`crate::Dialog`]: its title and
//! description in an `sr-only` header, the content `overflow-hidden p-0`,
//! and the command's classes `**:data-[slot=command-input-wrapper]:h-12`,
//! group headings `px-2 font-medium text-muted-foreground`, groups `px-2`
//! and `pt-0` after a group that is not hidden, the input's and the items'
//! icons `h-5 w-5`, the input `h-12` and the items `px-2 py-3`.

use div::prelude::*;
use div::typed_style::{PseudoStyleTarget, Style};

use crate::bool_prop::BoolProp;
use crate::css::{set, set_border, set_color, styled};
use crate::dialog::{
    Dialog, DialogContent, DialogContentProps, DialogDescription, DialogDescriptionProps,
    DialogHeader, DialogHeaderProps, DialogProps, DialogTitle, DialogTitleProps,
};
use crate::icons::{icon_element, Icon};
use crate::primitives::command::OnCommandSelect;
use crate::primitives::DialogState;
use crate::primitives::{ComboboxState, CommandOptions, CommandState};
use crate::states::{adopt_once, declarations, theme_name, StateRules, Target, When};
use crate::theme::look;

/// Provided by [`CommandDialog`]: its parts take the dialog's sizes.
#[derive(Clone, Copy)]
struct InDialog;

fn in_dialog() -> bool {
    use_context::<InDialog>().is_some()
}

// `[&_[cmdk-group]:not([hidden])_~[cmdk-group]]:pt-0`: in a dialog, a group
// after a group that is not hidden has no top padding. The dialog's groups
// leave `padding-top` to this sheet; the others set it inline, which wins.
div::stylesheet!(dialog_groups {
    [data-slot="command-group"] { padding-top: 4px }
    [data-slot="command-group"]:not([hidden]) ~ [data-slot="command-group"] { padding-top: 0 }
});

/// `[&_[cmdk-input-wrapper]_svg]:h-5 w-5` and `[&_[cmdk-item]_svg]:h-5 w-5`.
fn dialog_icons(element: &Element) {
    let mut stack = vec![element.clone()];
    while let Some(next) = stack.pop() {
        if next.local_name().ok().flatten().as_deref() == Some("svg") {
            set(&next, &[("width", "20px"), ("height", "20px")]);
            continue;
        }
        let mut child = next.first_child().ok().flatten();
        while let Some(found) = child {
            child = found.next_sibling().ok().flatten();
            stack.push(found);
        }
    }
}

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
    let theme = look();
    let root = state.root();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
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

/// The command in a dialog: shadcn's `CommandDialog`. `state` is the
/// dialog's, `command` the command's; `title` (default "Command Palette")
/// and `description` (default "Search for a command to run...") name the
/// dialog for assistive technology only; `show_close_button` (default true)
/// keeps the dialog's X. Closing it forgets the search, unless the caller
/// holds that ([`CommandOptions::search`]).
#[allow(non_snake_case)]
#[component]
pub fn CommandDialog(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] command: Option<CommandState>,
    #[prop(optional, into)] title: Option<&'static str>,
    #[prop(optional, into)] description: Option<&'static str>,
    #[prop(optional, into)] show_close_button: Option<bool>,
    children: Children,
) -> ViewNode {
    let title = title.unwrap_or("Command Palette");
    let description = description.unwrap_or("Search for a command to run...");
    let show_close_button = show_close_button.unwrap_or(true);
    let state = state.unwrap_or_else(|| DialogState::new(Default::default()));
    let command = command.unwrap_or_else(|| CommandState::new(CommandOptions::default()));
    adopt_once("command-dialog-groups", &dialog_groups::SHEET);
    // Seen by the parts built below, in this component's scope.
    provide_context(InDialog);
    provide_context(crate::dialog::BareContent);
    let (dialog, again) = (state.clone(), command.clone());
    let view = view! {
        <Dialog state={state}>
            <DialogContent show_close_button={show_close_button}>
                {dialog_command(command, children)}
                {sr_only_header(title, description)}
            </DialogContent>
        </Dialog>
    };
    // shadcn's content leaves the page when it has closed, and its command
    // with the search. This one stays, so it starts again.
    dialog.on_closed(move || again.start_again());
    view
}

/// `<DialogHeader className="sr-only">` with the title and description.
fn sr_only_header(title: &'static str, description: &'static str) -> ViewNode {
    let header = view! {
        <DialogHeader>
            <DialogTitle>{title}</DialogTitle>
            <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
    };
    if let ViewNode::Element(element) = &header {
        // Tailwind's `sr-only`, without `clip-path: inset(50%)`, which Div
        // does not have yet: the 1px box clips it.
        set(
            element,
            &[
                ("position", "absolute"),
                ("width", "1px"),
                ("height", "1px"),
                ("padding", "0"),
                ("margin", "-1px"),
                ("overflow", "hidden"),
                ("white-space", "nowrap"),
            ],
        );
        set_border(element, "0");
    }
    header
}

/// The command inside the dialog's content.
fn dialog_command(command: CommandState, children: Children) -> ViewNode {
    view! { <Command state={command}>{children}</Command> }
}

/// The search field, with `placeholder` while empty.
/// `value` sets the search text and follows changes to its source. A
/// `Signal<String>` also receives searches. Omit `value` when managing
/// the search through `CommandOptions::search`.
#[allow(non_snake_case)]
#[component]
pub fn CommandInput(
    #[prop(optional, into)] placeholder: crate::TextProp,
    #[prop(optional, into)] value: crate::TextProp,
    #[prop(optional, into)] disabled: BoolProp,
) -> ViewNode {
    let state = part_state("CommandInput");
    let theme = look();
    let dialog = in_dialog();
    let wrapper = crate::css::element(
        "div",
        "command-input-wrapper",
        &[
            ("display", "flex"),
            ("height", if dialog { "48px" } else { "36px" }),
            ("align-items", "center"),
            ("gap", "8px"),
            ("padding", "0px 12px"),
            ("border-bottom-width", "1px"),
            ("border-bottom-style", "solid"),
        ],
    );
    set_color(&wrapper, "border-bottom-color", theme.border);
    // `<SearchIcon className="size-4 shrink-0 opacity-50" />`.
    let icon = icon_element(Icon::Search, if dialog { 20.0 } else { 16.0 });
    set(&icon, &[("flex-shrink", "0"), ("opacity", "0.5")]);
    wrapper.append_child(&icon).expect("hold the icon");
    let input = state.input();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        &input,
        "command-input",
        &[
            ("display", "flex"),
            ("height", if dialog { "48px" } else { "40px" }),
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
    placeholder.set_placeholder(&input);
    value.set_search(&input, state);
    disabled.attributes(&input, &[("disabled", "")]);
    StateRules::default()
        .rule(&[When::Disabled], |rule| {
            rule.set("cursor", "not-allowed").set("opacity", "0.5")
        })
        .apply(&input, "div-command-input");
    // `placeholder:text-muted-foreground`
    let placeholder_style: Style = declarations("color", theme.muted_foreground.css())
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
    let theme = look();
    let group = part_state("CommandGroup").group(heading);
    if in_dialog() {
        // As `styled`, but without `padding-top`, which comes from the
        // dialog's sheet (an inline value would win over it).
        group
            .element
            .set_attribute("data-slot", "command-group")
            .expect("set data-slot");
        set(
            &group.element,
            &[
                ("box-sizing", "border-box"),
                ("margin", "0"),
                ("overflow", "hidden"),
                ("padding-right", "8px"),
                ("padding-bottom", "4px"),
                ("padding-left", "8px"),
            ],
        );
        set_border(&group.element, "0");
    } else {
        styled(
            &group.element,
            "command-group",
            &[("overflow", "hidden"), ("padding", "4px")],
        );
    }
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
    set_color(&separator, "background-color", look().border);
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
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: Option<OnCommandSelect>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let item = match use_context::<ComboboxState>() {
        Some(combobox) => combobox.item(&value, &keywords, disabled, on_select),
        None => part_state("CommandItem").item(&value, &keywords, disabled, on_select),
    };
    style_item(&item);
    let dialog = in_dialog();
    if dialog {
        set(&item, &[("padding", "12px 8px")]);
    }
    let item = holding(item, children);
    if let (true, ViewNode::Element(element)) = (dialog, &item) {
        dialog_icons(element);
    }
    item
}

/// The item's classes.
pub(crate) fn style_item(item: &Element) {
    let theme = look();
    // `rounded-sm`: calc(var(--radius) * 0.6).
    let radius = theme.radius(0.6);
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
    set_color(&shortcut, "color", look().muted_foreground);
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

    fn dialog_page() -> (Driver, CommandState) {
        let document = Document::new(800, 600).unwrap();
        let state = with_document(&document, || {
            let command = CommandState::new(CommandOptions::default());
            let held = command.clone();
            let view = with_theme(Theme::LIGHT, move || {
                let dialog = DialogState::new(crate::primitives::DialogOptions {
                    default_open: true,
                    ..Default::default()
                });
                view! {
                    <CommandDialog state={dialog} command={held}>
                        <CommandInput placeholder={"Type a command or search..."} />
                        <CommandList>
                            <CommandEmpty>"No results found."</CommandEmpty>
                            <CommandGroup heading={"Suggestions"}>
                                <CommandItem value={"Calendar"}>
                                    {ViewNode::Element(icon_element(Icon::Search, 16.0))}
                                    "Calendar"
                                </CommandItem>
                            </CommandGroup>
                            <CommandGroup heading={"Settings"}>
                                <CommandItem value={"Profile"}>"Profile"</CommandItem>
                            </CommandGroup>
                        </CommandList>
                    </CommandDialog>
                }
            });
            mount_view(&document.body(), view);
            command
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(400.0);
        (driver, state)
    }

    /// A closed dialog over Profile and Calendar, with a command that has
    /// the caller's `search`, or with the dialog's own command.
    fn closed_dialog(search: Option<Signal<String>>) -> (Driver, DialogState) {
        let document = Document::new(800, 600).unwrap();
        let dialog = with_document(&document, || {
            let command = search.map(|search| {
                CommandState::new(CommandOptions {
                    search: Some(search),
                    ..CommandOptions::default()
                })
            });
            let dialog = DialogState::new(Default::default());
            let held = dialog.clone();
            let view = with_theme(Theme::LIGHT, move || {
                view! {
                    <CommandDialog state={held} command={command}>
                        <CommandInput />
                        <CommandList>
                            <CommandItem value={"Profile"}>"Profile"</CommandItem>
                            <CommandItem value={"Calendar"}>"Calendar"</CommandItem>
                        </CommandList>
                    </CommandDialog>
                }
            });
            mount_view(&document.body(), view);
            dialog
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        (driver, dialog)
    }

    #[test]
    fn a_command_dialog_opens_again_without_the_last_search() {
        let (mut driver, dialog) = closed_dialog(None);
        let body = driver.document.body();
        let input = slot(&body, "command-input").unwrap();
        let search = || input.control_value().unwrap().unwrap();
        for _ in 0..2 {
            with_document(&driver.document, || dialog.set_open(true));
            driver.frames(400.0);
            assert_eq!(search(), "");
            let (calendar, profile) = (item(&body, "Calendar"), item(&body, "Profile"));
            assert!(shown(&calendar) && shown(&profile));
            assert_eq!(
                profile.get_attribute("data-selected").unwrap().as_deref(),
                Some("true"),
                "the first item is active"
            );
            input.focus().unwrap();
            driver.document.dispatch_text_input("cal").unwrap();
            driver.frames(32.0);
            assert!(shown(&calendar) && !shown(&profile));
            with_document(&driver.document, || dialog.set_open(false));
            driver.frames(32.0);
            assert_eq!(search(), "cal", "the list stays as it is as it fades");
            assert!(shown(&calendar) && !shown(&profile));
            driver.frames(600.0);
            assert!(!shown(&calendar), "closed");
        }
    }

    #[test]
    fn a_command_dialog_keeps_a_search_that_the_caller_holds() {
        let search = create_signal("cal".to_owned());
        let (mut driver, dialog) = closed_dialog(Some(search));
        for _ in 0..2 {
            with_document(&driver.document, || dialog.set_open(true));
            driver.frames(400.0);
            let body = driver.document.body();
            assert!(shown(&item(&body, "Calendar")) && !shown(&item(&body, "Profile")));
            with_document(&driver.document, || dialog.set_open(false));
            driver.frames(600.0);
        }
        assert_eq!(search.get(), "cal");
    }

    /// The gap above the first child: the padding-top (and border-top).
    fn padding_top(element: &Element) -> f32 {
        let outer = element.bounding_rect().unwrap().unwrap();
        let first = element.first_child().unwrap().expect("a child");
        (first.bounding_rect().unwrap().unwrap().y - outer.y) as f32
    }

    #[test]
    fn the_command_dialog_has_the_pinned_sizes() {
        let (driver, state) = dialog_page();
        let body = driver.document.body();
        let content = slot(&body, "dialog-content").expect("the content");
        assert!(shown(&content), "open");
        assert_eq!(padding_top(&content), 1.0, "p-0: only the border");
        let root = slot(&content, "command").expect("the command in the content");
        let content_box = content.bounding_rect().unwrap().unwrap();
        let root_box = root.bounding_rect().unwrap().unwrap();
        assert_eq!(
            root_box.x,
            content_box.x + 1.0,
            "no padding, inside the border"
        );
        let wrapper = slot(&root, "command-input-wrapper").unwrap();
        let input = slot(&root, "command-input").unwrap();
        assert_eq!(
            wrapper.bounding_rect().unwrap().unwrap().height,
            48.0,
            "h-12"
        );
        assert_eq!(input.bounding_rect().unwrap().unwrap().height, 48.0, "h-12");
        let search = wrapper.first_child().unwrap().unwrap();
        assert_eq!(search.bounding_rect().unwrap().unwrap().width, 20.0, "w-5");
        let calendar = item(&root, "Calendar");
        assert_eq!(padding_top(&calendar), 12.0, "py-3");
        let icon = calendar.first_child().unwrap().unwrap();
        assert_eq!(icon.bounding_rect().unwrap().unwrap().width, 20.0, "w-5");
        let groups: Vec<Element> = {
            let mut found = Vec::new();
            let mut stack = vec![root.clone()];
            while let Some(next) = stack.pop() {
                if next.get_attribute("data-slot").unwrap().as_deref() == Some("command-group") {
                    found.push(next.clone());
                }
                let mut children = Vec::new();
                let mut child = next.first_child().unwrap();
                while let Some(found_child) = child {
                    child = found_child.next_sibling().unwrap();
                    children.push(found_child);
                }
                stack.extend(children.into_iter().rev());
            }
            found
        };
        assert_eq!(groups.len(), 2);
        assert_eq!(padding_top(&groups[0]), 4.0, "p-1");
        assert_eq!(padding_top(&groups[1]), 0.0, "pt-0 after a shown group");
        // Only the second group is left: no shown group before it.
        with_document(&driver.document, || state.set_search("prof"));
        let mut driver = driver;
        driver.frames(32.0);
        let settings = groups
            .iter()
            .find(|group| shown(group))
            .expect("the Settings group");
        assert_eq!(padding_top(settings), 4.0, "p-1 again");
        // The title and description name the dialog but take no room.
        let title = slot(&body, "dialog-title").expect("the title");
        assert_eq!(title.text_content().unwrap(), "Command Palette");
        let header = slot(&body, "dialog-header").unwrap();
        assert_eq!(
            header.bounding_rect().unwrap().unwrap().width,
            1.0,
            "sr-only"
        );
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
