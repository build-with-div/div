//! Select: shadcn/ui `select.tsx` over the select primitive
//! ([`SelectState`]), with the list in the item-aligned position by
//! default, as shadcn's, or in the popper position.
//!
//! Classes (new-york-v4): the trigger `flex w-fit items-center
//! justify-between gap-2 rounded-md border border-input bg-transparent px-3
//! py-2 text-sm whitespace-nowrap shadow-xs outline-none
//! focus-visible:border-ring focus-visible:ring-[3px]
//! focus-visible:ring-ring/50 disabled:cursor-not-allowed
//! disabled:opacity-50 aria-invalid:border-destructive
//! aria-invalid:ring-destructive/20 data-[placeholder]:text-muted-foreground
//! data-[size=default]:h-9 data-[size=sm]:h-8 dark:bg-input/30
//! dark:hover:bg-input/50 dark:aria-invalid:ring-destructive/40`, and on its
//! value `line-clamp-1 flex items-center gap-2`; the content `relative z-50
//! max-h-(--available-height) min-w-[8rem] overflow-x-hidden
//! overflow-y-auto rounded-md border bg-popover text-popover-foreground
//! shadow-md`, with popper's `data-[side=bottom]:translate-y-1`; the
//! viewport `p-1` and, in the popper position, `w-full
//! min-w-[var(--radix-select-trigger-width)] scroll-my-1`; the label `px-2
//! py-1.5 text-xs text-muted-foreground`; the item `relative flex w-full
//! cursor-default items-center gap-2 rounded-sm py-1.5 pr-8 pl-2 text-sm
//! outline-hidden select-none focus:bg-accent focus:text-accent-foreground
//! data-[disabled]:pointer-events-none data-[disabled]:opacity-50`; the
//! separator `pointer-events-none -mx-1 my-1 h-px bg-border`.
//!
//! The popper's 4px `translate-y-1` (`-translate-y-1` above) is the popup's
//! side offset here: the list is drawn at the same place, but its room in
//! the viewport is measured from the moved edge.
//!
//! In the item-aligned position the list lies over the trigger, at least as
//! wide, the chosen item's text where the value's text is; where that does
//! not fit in the viewport it is placed as in the popper position.
//!
//! The trigger ends in Lucide's chevron and the chosen item shows a check.
//! Not built: the popper
//! viewport's `h-[var(--radix-select-trigger-height)]`, which its `flex: 1`
//! overrides in a column content; the scroll buttons;
//! animations; scrolling an item-aligned list to keep the chosen item
//! over the trigger near the viewport's edges.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{
    black_shadow, set, set_border, set_border_color, set_box_shadow, set_color, set_transition,
    styled, with_opacity,
};
use crate::icons::{icon_element, item_indicator, Icon};
use crate::primitives::select::SelectState;
use crate::states::{ring, theme_name, StateRules, Target, When};
use crate::theme::look;

/// The height of a [`SelectTrigger`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectSize {
    /// `h-9`, 36px.
    #[default]
    Default,
    /// `h-8`, 32px.
    Sm,
}

impl SelectSize {
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
        }
    }
}

/// The nearest [`Select`]'s state.
fn part_state(part: &str) -> SelectState {
    use_context::<SelectState>().unwrap_or_else(|| panic!("{part} must be inside a Select"))
}

fn holding(element: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The select root: provides `state` to the parts in `children`. It
/// renders no element of its own. `disabled` keeps the list closed, as the
/// state's option does.
#[allow(non_snake_case)]
#[component]
pub fn Select(
    #[prop(builder_default = SelectState::new(Default::default()))] state: SelectState,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    state.disable_while(disabled.or(crate::form::field_disabled()));
    provide_context(state);
    ViewNode::Fragment(children.build())
}

/// The button showing the value, holding a [`SelectValue`]. `invalid` sets
/// `aria-invalid="true"`; `width` is a CSS width for the trigger (shadcn's
/// usage gives it `w-[180px]`), else it fits its content. `id` lets a
/// `<label for>` name it. Use `aria_label` without a visible label.
/// With a name, `required` or a field around it, a
/// hidden native select follows it for the form.
#[allow(non_snake_case)]
#[component]
pub fn SelectTrigger(
    #[prop(optional, into)] aria_label: String,
    #[prop(optional)] size: SelectSize,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] width: String,
    #[prop(optional, into)] id: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("SelectTrigger");
    let theme = look();
    let trigger = state.trigger();
    if !aria_label.is_empty() {
        trigger
            .set_attribute("aria-label", &aria_label)
            .expect("label the select");
    }
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        &trigger,
        "select-trigger",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "space-between"),
            ("gap", "8px"),
            ("border-radius", &radius),
            ("padding", "8px 12px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("white-space", "nowrap"),
            ("outline-style", "none"),
            (
                "height",
                match size {
                    SelectSize::Default => "36px",
                    SelectSize::Sm => "32px",
                },
            ),
        ],
    );
    trigger
        .set_native_appearance(false)
        .expect("authored button appearance");
    trigger
        .set_attribute("data-size", size.name())
        .expect("set data-size");
    if !id.is_empty() {
        trigger.set_id(&id).expect("set the id");
    }
    // `w-fit`, unless the page sets a width.
    let width = if width.is_empty() {
        "fit-content"
    } else {
        width.as_str()
    };
    set(&trigger, &[("width", width)]);
    set_border(&trigger, "1");
    // Base, `dark:`, `dark:hover:`, `focus-visible:`, `aria-invalid:`, then
    // `data-[placeholder]:`, as in shadcn's sheet.
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let invalid_ring = |percent| ring(with_opacity(theme.destructive, percent));
    let invalid_state = When::Attribute("aria-invalid", "true");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color(theme.input)
                .shadow(vec![shadow.clone()])
                .set("background-color", "transparent")
                .set("color", theme.foreground)
        })
        .rule(&[When::Dark], |rule| {
            rule.set("background-color", with_opacity(theme.input, 30))
        })
        .rule(&[When::Dark, When::Hover], |rule| {
            rule.set("background-color", with_opacity(theme.input, 50))
        })
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring(with_opacity(theme.ring, 50)), shadow.clone()])
        })
        .rule(&[When::Disabled], |rule| {
            rule.set("cursor", "not-allowed").set("opacity", "0.5")
        })
        .rule(&[invalid_state], |rule| {
            rule.border_color(theme.destructive)
        })
        .rule(&[invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![invalid_ring(20), shadow.clone()])
        })
        .rule(&[When::Dark, invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![invalid_ring(40), shadow.clone()])
        })
        .rule(&[When::Attribute("data-placeholder", "")], |rule| {
            rule.set("color", theme.muted_foreground)
        })
        // `[&_svg:not([class*='text-'])]:text-muted-foreground`.
        .rule_on(Target::Descendant("svg"), &[], |rule| {
            rule.set("color", theme.muted_foreground)
        })
        .apply(
            &trigger,
            &format!("div-select-trigger-{}", theme_name(theme)),
        );
    // `transition-[color,box-shadow]`.
    set_transition(&trigger, "color, box-shadow");
    holding(trigger.clone(), children);
    // `<ChevronDownIcon className="size-4 opacity-50" />` after the value.
    let chevron = icon_element(Icon::ChevronDown, 16.0);
    set(&chevron, &[("opacity", "0.5"), ("pointer-events", "none")]);
    trigger.append_child(&chevron).expect("attach the chevron");
    let input = state.form_input(&trigger, crate::form::field_name().as_deref());
    crate::form::connect(&trigger, input.as_ref(), invalid);
    crate::css::with_form_input(trigger, input)
}

/// The chosen option's text, else `placeholder`.
#[allow(non_snake_case)]
#[component]
pub fn SelectValue(#[prop(optional, into)] placeholder: crate::TextProp) -> ViewNode {
    let value = part_state("SelectValue").value_text_prop(placeholder);
    styled(
        &value,
        "select-value",
        &[
            // `line-clamp-1`'s overflow, then `flex`, which comes later in
            // the sheet and replaces its `display: -webkit-box`.
            ("overflow", "hidden"),
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("pointer-events", "none"),
        ],
    );
    ViewNode::Element(value)
}

/// Where a [`SelectContent`] shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectPosition {
    /// Over the trigger, the chosen item level with it (shadcn's default).
    #[default]
    ItemAligned,
    /// Below the trigger, 4px away, flipped above when it fits only there.
    Popper,
}

/// The list of options, shown over the page while the select is open, in
/// `position`; in place it renders nothing.
#[allow(non_snake_case)]
#[component]
pub fn SelectContent(
    #[prop(optional)] position: SelectPosition,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("SelectContent");
    let theme = look();
    state.set_item_aligned(position == SelectPosition::ItemAligned);
    let content = state.content();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        &content,
        "select-content",
        &[
            ("position", "relative"),
            ("z-index", "50"),
            // The list's own layout: a column whose viewport grows.
            ("display", "flex"),
            ("flex-direction", "column"),
            ("min-width", "128px"),
            ("overflow-x", "hidden"),
            ("overflow-y", "auto"),
            ("border-radius", &radius),
            ("outline-style", "none"),
        ],
    );
    set_border(&content, "1");
    set_border_color(&content, theme.border);
    set_color(&content, "background-color", theme.popover);
    set_color(&content, "color", theme.popover_foreground);
    // `data-[state=open]:animate-in fade-in-0 zoom-in-95`, the side's
    // `slide-in-from-*-2`, and the closing `fade-out-0 zoom-out-95`.
    crate::motion::animate(&content, crate::motion::Motion::Popup);
    // `shadow-md`.
    set_box_shadow(
        &content,
        vec![
            black_shadow(0.0, 4.0, 6.0, -1.0, 0.1),
            black_shadow(0.0, 2.0, 4.0, -2.0, 0.1),
        ],
    );
    let viewport = Element::create(&current_document(), "div").expect("create the viewport");
    // Radix's viewport has no `data-slot`.
    styled(
        &viewport,
        "",
        &[
            ("position", "relative"),
            ("flex-grow", "1"),
            ("flex-shrink", "1"),
            ("flex-basis", "auto"),
            ("overflow-x", "hidden"),
            ("overflow-y", "auto"),
            ("padding", "4px"),
            ("width", "100%"),
        ],
    );
    viewport
        .set_attribute("role", "presentation")
        .expect("set role");
    let _ = viewport.remove_attribute("data-slot");
    content.append_child(&viewport).expect("hold the viewport");
    // `min-w-[var(--radix-select-trigger-width)]` in the popper position;
    // item-aligned, the list covers the trigger too.
    let sized = viewport.clone();
    state.before_place(move |_, trigger| {
        set(&sized, &[("min-width", &format!("{}px", trigger.width))]);
    });
    for child in children {
        mount_view(&viewport, child);
    }
    state.refresh_value_text();
    ViewNode::Empty
}

/// A group of options with a [`SelectLabel`].
#[allow(non_snake_case)]
#[component]
pub fn SelectGroup(children: Vec<ViewNode>) -> ViewNode {
    let group = Element::create(&current_document(), "div").expect("create the group");
    styled(&group, "select-group", &[]);
    group.set_attribute("role", "group").expect("set role");
    holding(group, children)
}

/// A heading inside the list.
#[allow(non_snake_case)]
#[component]
pub fn SelectLabel(children: Vec<ViewNode>) -> ViewNode {
    let label = Element::create(&current_document(), "div").expect("create the label");
    styled(
        &label,
        "select-label",
        &[
            ("padding", "6px 8px"),
            // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
        ],
    );
    set_color(&label, "color", look().muted_foreground);
    holding(label, children)
}

/// The option choosing `value`, holding its text.
#[allow(non_snake_case)]
#[component]
pub fn SelectItem(
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state("SelectItem");
    let theme = look();
    let item = state.option(&value, disabled);
    // `rounded-sm`: calc(var(--radius) * 0.6).
    let radius = theme.radius(0.6);
    styled(
        &item,
        "select-item",
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("width", "100%"),
            ("cursor", "default"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("border-radius", &radius),
            ("padding", "6px 32px 6px 8px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            // `outline-hidden`: `outline-style: none` outside forced colors.
            ("outline-style", "none"),
            ("user-select", "none"),
        ],
    );
    StateRules::default()
        .rule(&[], |rule| rule.set("background-color", "transparent"))
        .rule(&[When::Focus], |rule| {
            rule.set("background-color", theme.accent)
                .set("color", theme.accent_foreground)
        })
        .rule(&[When::Present("data-disabled")], |rule| {
            rule.set("pointer-events", "none").set("opacity", "0.5")
        })
        // `[&_svg:not([class*='text-'])]:text-muted-foreground`: the check
        // too, whose class is only `size-4`.
        .rule_on(Target::Descendant("svg"), &[], |rule| {
            rule.set("color", theme.muted_foreground)
        })
        .apply(&item, &format!("div-select-item-{}", theme_name(theme)));
    // `<span className="absolute right-2 flex size-3.5 items-center
    // justify-center"><ItemIndicator><CheckIcon className="size-4" />`.
    item_indicator(&item, true, Icon::Check, 16.0, false, "aria-selected");
    let view = holding(item, children);
    // The trigger shows the chosen option's text: an option built after
    // the content (a list that loads later) may be the one it names.
    state.refresh_value_text();
    view
}

/// A line between groups of options.
// `#[component]` names an unused `props` parameter for a component
// without props.
#[allow(non_snake_case, unused_variables)]
#[component]
pub fn SelectSeparator() -> ViewNode {
    let separator = Element::create(&current_document(), "div").expect("create the separator");
    styled(
        &separator,
        "select-separator",
        &[
            ("pointer-events", "none"),
            ("margin", "4px -4px"),
            ("height", "1px"),
        ],
    );
    set_color(&separator, "background-color", look().border);
    ViewNode::Element(separator)
}

#[cfg(test)]
mod tests {
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::select::SelectOptions;
    use crate::primitives::Key;
    use crate::{with_theme, Theme};

    struct Page {
        document: Document,
        trigger: Element,
        state: SelectState,
    }

    /// shadcn's usage example: a 180px trigger with the placeholder
    /// "Theme" over Light, Dark and System, plus a disabled option, 100px
    /// from the top.
    fn select(theme: Theme, options: SelectOptions) -> Page {
        select_with(theme, options, SelectPosition::Popper, "100px 200px")
    }

    /// The same list in `position`, its wrapper given `padding`.
    fn select_with(
        theme: Theme,
        options: SelectOptions,
        position: SelectPosition,
        padding: &str,
    ) -> Page {
        let document = Document::new(800, 600).unwrap();
        let padding = padding.to_owned();
        let state = with_document(&document, || SelectState::new(options));
        let given = state.clone();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! {
                    <div style:padding={padding}>
                        <Select state={given}>
                            <SelectTrigger width={"180px"}>
                                <SelectValue placeholder={"Theme"} />
                            </SelectTrigger>
                            <SelectContent position={position}>
                                <SelectItem value={"light"}>"Light"</SelectItem>
                                <SelectItem value={"dark"}>"Dark"</SelectItem>
                                <SelectItem value={"high-contrast"} disabled={true}>"High contrast"</SelectItem>
                                <SelectItem value={"system"}>"System"</SelectItem>
                            </SelectContent>
                        </Select>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("select-trigger")
        })
        .expect("a trigger");
        Page {
            document,
            trigger,
            state,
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

    impl Page {
        fn listbox(&self) -> Option<Element> {
            find(&self.document.body(), &|element| {
                attr(element, "role").as_deref() == Some("listbox")
            })
        }

        fn option(&self, text: &str) -> Element {
            let listbox = self.listbox().expect("an open list");
            find(&listbox, &|element| {
                attr(element, "role").as_deref() == Some("option")
                    && element.text_content().unwrap() == text
            })
            .unwrap_or_else(|| panic!("no option {text:?}"))
        }

        fn shown(&self) -> String {
            self.trigger.text_content().unwrap()
        }

        fn focused(&self) -> String {
            let focused = self.document.focused_element().unwrap().expect("focus");
            if focused.is_same_node(&self.trigger).unwrap() {
                return "trigger".to_owned();
            }
            match attr(&focused, "role").as_deref() {
                Some("listbox") => "listbox".to_owned(),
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

    /// A choice closes the list at once for the pointer, though the list is
    /// still fading: the next press reaches the page and chooses nothing.
    #[test]
    fn a_closing_list_takes_no_press() {
        let page = select(Theme::LIGHT, SelectOptions::default());
        page.trigger.focus().unwrap();
        page.press(Key::ArrowDown);
        page.press(Key::Enter);
        assert!(!page.is_open());
        assert_eq!(page.shown(), "Light");
        assert!(page.listbox().is_some(), "still fading");
        page.click_at(&page.option("System"));
        assert_eq!(page.shown(), "Light");
        page.settle();
        assert!(page.listbox().is_none());
        // Opened again, it takes the pointer again.
        page.trigger.focus().unwrap();
        page.press(Key::ArrowDown);
        page.settle();
        page.click_at(&page.option("System"));
        assert_eq!(page.shown(), "System");
        // The pointer left the option when the list let it through; the
        // focus stays on the trigger, also once the list is gone.
        assert!(page.trigger.has_focus().unwrap());
        page.settle();
        assert!(page.listbox().is_none());
        assert!(page.trigger.has_focus().unwrap());
    }

    #[test]
    fn select_trigger_is_a_combobox_showing_the_placeholder() {
        let page = select(Theme::LIGHT, SelectOptions::default());
        let trigger = &page.trigger;
        assert_eq!(attr(trigger, "role").as_deref(), Some("combobox"));
        assert_eq!(attr(trigger, "aria-expanded").as_deref(), Some("false"));
        assert_eq!(attr(trigger, "aria-autocomplete").as_deref(), Some("none"));
        assert_eq!(attr(trigger, "data-placeholder").as_deref(), Some(""));
        assert_eq!(attr(trigger, "data-size").as_deref(), Some("default"));
        assert_eq!(page.shown(), "Theme");
        assert_eq!(
            trigger.computed_style().unwrap().color,
            Theme::LIGHT.muted_foreground.color(),
            "data-[placeholder]:text-muted-foreground"
        );
        let rect = trigger.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.width, rect.height), (180.0, 36.0));
        assert!(
            page.listbox().is_none(),
            "a closed list is not in the document"
        );

        trigger.focus().unwrap();
        page.press(Key::Enter);
        let listbox = page.listbox().expect("open");
        assert_eq!(attr(trigger, "aria-controls"), attr(&listbox, "id"));
        assert_eq!(attr(trigger, "aria-expanded").as_deref(), Some("true"));
        let disabled = page.option("High contrast");
        assert_eq!(attr(&disabled, "aria-disabled").as_deref(), Some("true"));
        assert_eq!(attr(&disabled, "data-disabled").as_deref(), Some(""));
        assert_eq!(
            attr(&page.option("Light"), "aria-selected").as_deref(),
            Some("false")
        );
    }

    #[test]
    fn the_icons_are_muted_and_the_indicator_has_the_pinned_slot() {
        let page = select(Theme::LIGHT, SelectOptions::default());
        let muted = Theme::LIGHT.muted_foreground.color();
        let chevron = find(&page.trigger, &|element| {
            element.local_name().unwrap().as_deref() == Some("svg")
        })
        .expect("the chevron");
        assert_eq!(chevron.computed_style().unwrap().color, muted);
        page.trigger.focus().unwrap();
        page.press(Key::Enter);
        let light = page.option("Light");
        let indicator = find(&light, &|element| {
            attr(element, "data-slot").as_deref() == Some("select-item-indicator")
        })
        .expect("select-item-indicator");
        let check = indicator.first_child().unwrap().unwrap();
        assert_eq!(check.computed_style().unwrap().color, muted);
        let listbox = page.listbox().unwrap();
        assert!(
            find(&listbox, &|element| attr(element, "data-slot").as_deref()
                == Some("select-viewport"))
            .is_none(),
            "Radix's viewport has no slot"
        );
    }

    #[test]
    fn a_trigger_without_a_width_fits_its_content() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let state = SelectState::new(SelectOptions::default());
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="width: 400px">
                        <Select state={state}>
                            <SelectTrigger><SelectValue placeholder={"Theme"} /></SelectTrigger>
                            <SelectContent><SelectItem value={"light"}>"Light"</SelectItem></SelectContent>
                        </Select>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("select-trigger")
        })
        .unwrap();
        let width = trigger.bounding_rect().unwrap().unwrap().width;
        assert!(width < 120.0, "w-fit, not the 400px of its parent: {width}");
    }

    #[test]
    fn select_keyboard_opens_moves_without_wrapping_and_chooses() {
        let page = select(Theme::LIGHT, SelectOptions::default());
        page.trigger.focus().unwrap();
        page.press(Key::ArrowDown);
        assert!(page.is_open());
        assert_eq!(page.focused(), "Light", "no value: the first option");
        page.press(Key::ArrowUp);
        assert_eq!(page.focused(), "Light", "ArrowUp stops at the first");
        page.press(Key::ArrowDown);
        page.press(Key::ArrowDown);
        assert_eq!(page.focused(), "System", "the disabled option is skipped");
        page.press(Key::ArrowDown);
        assert_eq!(page.focused(), "System", "ArrowDown stops at the last");
        page.press(Key::Home);
        assert_eq!(page.focused(), "Light");
        page.press(Key::End);
        page.press(Key::Enter);
        assert!(!page.is_open());
        page.settle();
        assert!(page.listbox().is_none());
        assert_eq!(page.focused(), "trigger");
        assert_eq!(page.state.value().as_deref(), Some("system"));
        assert_eq!(page.shown(), "System");
        assert_eq!(attr(&page.trigger, "data-placeholder"), None);
        // The color transitions (`transition-[color,box-shadow]`).
        crate::states::settle(&page.document);
        assert_eq!(
            page.trigger.computed_style().unwrap().color,
            Theme::LIGHT.foreground.color()
        );

        // Opening again focuses the chosen option, which is selected.
        page.press(Key::Space);
        assert_eq!(page.focused(), "System");
        assert_eq!(
            attr(&page.option("System"), "aria-selected").as_deref(),
            Some("true")
        );
        assert_eq!(
            attr(&page.option("System"), "data-state").as_deref(),
            Some("checked")
        );
        page.press(Key::ArrowUp);
        page.press(Key::Escape);
        assert!(!page.is_open());
        assert_eq!(page.focused(), "trigger");
        assert_eq!(page.shown(), "System", "Escape does not choose");
    }

    #[test]
    fn select_typeahead_chooses_on_the_closed_trigger_and_focuses_in_the_list() {
        let page = select(Theme::LIGHT, SelectOptions::default());
        page.trigger.focus().unwrap();
        page.type_key(68, Some("d"));
        assert!(!page.is_open());
        assert_eq!(page.shown(), "Dark");
        page.document.advance_time_by(1500.0).unwrap();
        page.type_key(83, Some("s"));
        assert_eq!(page.shown(), "System");
        page.document.advance_time_by(1500.0).unwrap();
        page.press(Key::Enter);
        assert_eq!(page.focused(), "System");
        page.type_key(76, Some("l"));
        assert_eq!(page.focused(), "Light");
        assert_eq!(
            page.shown(),
            "System",
            "moving focus in the list does not choose"
        );
    }

    #[test]
    fn select_pointer_opens_chooses_and_an_outside_press_closes() {
        let page = select(
            Theme::LIGHT,
            SelectOptions {
                default_value: Some("dark".into()),
                ..SelectOptions::default()
            },
        );
        assert_eq!(page.shown(), "Dark");
        page.click_at(&page.trigger);
        assert!(page.is_open());
        assert_eq!(page.focused(), "Dark", "the chosen option takes focus");
        page.settle();
        let listbox = page.listbox().unwrap();
        let anchor = page.trigger.bounding_rect().unwrap().unwrap();
        let rect = listbox.bounding_rect().unwrap().unwrap();
        assert_eq!(
            rect.y,
            anchor.y + anchor.height + 4.0,
            "translate-y-1 below"
        );
        assert_eq!(rect.x, anchor.x);
        assert!(
            rect.width >= anchor.width,
            "at least as wide as the trigger"
        );

        let light = page.option("Light");
        let target = light.bounding_rect().unwrap().unwrap();
        page.mouse(&[MouseEventType::Move], target.x + 4.0, target.y + 4.0);
        assert_eq!(page.focused(), "Light");
        assert_eq!(
            light.computed_style().unwrap().background_color,
            Theme::LIGHT.accent.color(),
            "focus:bg-accent"
        );
        page.click_at(&light);
        assert!(!page.is_open());
        assert_eq!(page.shown(), "Light");

        page.click_at(&page.trigger);
        assert!(page.is_open());
        page.mouse(&[MouseEventType::Down, MouseEventType::Up], 790.0, 590.0);
        assert!(!page.is_open());
        assert_eq!(page.focused(), "trigger");
        assert_eq!(page.shown(), "Light");
    }

    #[test]
    fn select_disabled_does_not_open() {
        let page = select(
            Theme::DARK,
            SelectOptions {
                disabled: true,
                ..SelectOptions::default()
            },
        );
        assert_eq!(attr(&page.trigger, "disabled").as_deref(), Some(""));
        assert_eq!(page.trigger.computed_style().unwrap().opacity, 0.5);
        page.click_at(&page.trigger);
        assert!(!page.is_open());
        assert!(
            page.trigger.focus().is_err(),
            "a disabled button takes no focus"
        );
        page.press(Key::Enter);
        assert!(!page.is_open());
        assert!(page.listbox().is_none());
    }

    /// A long list scrolled by the user keeps its scroll: the popup's
    /// scroll listener ignores the list's own scrolling (and placing again
    /// keeps the offset).
    #[test]
    fn a_long_list_keeps_its_scroll() {
        let document = Document::new(800, 300).unwrap();
        let state = with_document(&document, || SelectState::new(SelectOptions::default()));
        let given = state.clone();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style:padding="20px">
                        <Select state={given}>
                            <SelectTrigger width={"180px"}>
                                <SelectValue placeholder={"Time zone"} />
                            </SelectTrigger>
                            <SelectContent>
                                {(0..40)
                                    .map(|index| view! {
                                        <SelectItem value={format!("zone-{index}")}>{format!("Zone {index}")}</SelectItem>
                                    })
                                    .collect::<Vec<_>>()}
                            </SelectContent>
                        </Select>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        with_document(&document, || state.set_open(true));
        document.begin_frame(16.0).unwrap();
        let listbox = find(&document.body(), &|element| {
            attr(element, "role").as_deref() == Some("listbox")
        })
        .expect("an open list");
        let rect = listbox.bounding_rect().unwrap().expect("a box");
        assert!(rect.height < 300.0, "the list is clamped: {rect:?}");
        let viewport = find(&listbox, &|element| {
            attr(element, "role").as_deref() == Some("presentation")
        })
        .expect("the viewport");
        with_document(&document, || viewport.scroll_to(0.0, 200.0).unwrap());
        document.begin_frame(33.0).unwrap();
        document.update_all().unwrap();
        assert_eq!(viewport.scroll_top().unwrap(), 200.0);
        // Placing again, as a page scroll does, keeps it too.
        with_document(&document, || state.place_popup());
        document.update_all().unwrap();
        assert_eq!(viewport.scroll_top().unwrap(), 200.0);
    }

    /// A select that goes away while its list is open takes the list with
    /// it, and the page takes presses again.
    #[test]
    fn a_select_disposed_while_open_leaves_nothing_behind() {
        let document = Document::new(800, 600).unwrap();
        let mut wrapper = None;
        let scope = with_document(&document, || {
            div::prelude::create_scope(|| {
                let state = SelectState::new(SelectOptions::default());
                let view = with_theme(Theme::LIGHT, || {
                    view! {
                        <div>
                            <Select state={state}>
                                <SelectTrigger width={"180px"}>
                                    <SelectValue placeholder={"Theme"} />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={"light"}>"Light"</SelectItem>
                                </SelectContent>
                            </Select>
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
            attr(element, "data-slot").as_deref() == Some("select-trigger")
        })
        .expect("a trigger");
        let page = Page {
            document: document.clone(),
            trigger: trigger.clone(),
            state: with_document(&document, || SelectState::new(SelectOptions::default())),
        };
        page.click_at(&trigger);
        assert!(page.listbox().is_some(), "the list opens");
        // Outside any document, as when the app goes away with it open.
        wrapper.detach().unwrap();
        div::prelude::dispose_scope(scope);
        assert!(page.listbox().is_none(), "the list went with the select");
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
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
        page.click_at(&button);
        assert_eq!(clicks.get(), 1, "the page takes presses again");
        document.begin_frame(16.0).unwrap();
    }

    /// Options built again, or built after the content, still name the
    /// chosen value in the trigger.
    #[test]
    fn options_built_later_or_again_name_the_value() {
        let document = Document::new(800, 600).unwrap();
        let loaded = with_document(&document, || create_signal(false));
        let state = with_document(&document, || {
            SelectState::new(SelectOptions {
                default_value: Some("dark".to_owned()),
                ..SelectOptions::default()
            })
        });
        let given = state.clone();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div>
                        <Select state={given}>
                            <SelectTrigger width={"180px"}>
                                <SelectValue placeholder={"Theme"} />
                            </SelectTrigger>
                            <SelectContent>
                                {Show(
                                    move || loaded.get(),
                                    || ViewNode::Empty,
                                    || view! {
                                        <div>
                                            <SelectItem value={"light"}>"Light"</SelectItem>
                                            <SelectItem value={"dark"}>"Dark"</SelectItem>
                                        </div>
                                    },
                                )}
                            </SelectContent>
                        </Select>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("select-trigger")
        })
        .expect("a trigger");
        assert_eq!(trigger.text_content().unwrap(), "Theme", "no options yet");
        with_document(&document, || loaded.set(true));
        document.update_all().unwrap();
        assert_eq!(
            trigger.text_content().unwrap(),
            "Dark",
            "the options loaded"
        );
        // Reload the same values: the old options go, new ones come.
        with_document(&document, || {
            loaded.set(false);
            loaded.set(true);
            state.set_value(Some("light".to_owned()));
        });
        document.update_all().unwrap();
        assert_eq!(trigger.text_content().unwrap(), "Light");
        with_document(&document, || state.set_value(Some("dark".to_owned())));
        document.update_all().unwrap();
        assert_eq!(trigger.text_content().unwrap(), "Dark");
    }

    /// A select inside an open dialog opens its list in the dialog, below
    /// its trigger, where it can take focus and presses.
    #[test]
    fn a_select_in_a_dialog_opens_in_the_dialog() {
        use crate::primitives::{DialogOptions, DialogState};
        use crate::{
            Dialog, DialogContent, DialogContentProps, DialogProps, DialogTitle, DialogTitleProps,
        };
        let document = Document::new(800, 600).unwrap();
        let dialog = with_document(&document, || DialogState::new(DialogOptions::default()));
        let given = dialog.clone();
        let role = with_document(&document, || SelectState::new(SelectOptions::default()));
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div>
                        <Dialog state={given}>
                            <DialogContent>
                                <DialogTitle>"Edit profile"</DialogTitle>
                                <Select state={role}>
                                    <SelectTrigger width={"180px"}>
                                        <SelectValue placeholder={"Role"} />
                                    </SelectTrigger>
                                    <SelectContent position={SelectPosition::Popper}>
                                        <SelectItem value={"admin"}>"Admin"</SelectItem>
                                        <SelectItem value={"member"}>"Member"</SelectItem>
                                    </SelectContent>
                                </Select>
                            </DialogContent>
                        </Dialog>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        with_document(&document, || dialog.set_open(true));
        crate::test_support::end_motion(&document);
        let trigger = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("select-trigger")
        })
        .expect("a trigger");
        let page = Page {
            document: document.clone(),
            trigger: trigger.clone(),
            state: with_document(&document, || SelectState::new(SelectOptions::default())),
        };
        page.click_at(&trigger);
        page.settle();
        let listbox = page.listbox().expect("an open list");
        let content = find(&document.body(), &|element| {
            attr(element, "data-slot").as_deref() == Some("dialog-content")
        })
        .expect("the dialog");
        assert!(
            content.contains(&listbox).unwrap(),
            "the list is in the dialog"
        );
        let below = trigger.bounding_rect().unwrap().unwrap();
        let list = listbox.bounding_rect().unwrap().unwrap();
        assert!(
            (list.y - (below.y + below.height + 4.0)).abs() < 0.5 && (list.x - below.x).abs() < 0.5,
            "the list sits 4px below the trigger: {list:?} under {below:?}"
        );
        assert_eq!(page.focused(), "Admin", "focus moves into the list");
        page.click_at(&page.option("Member"));
        assert_eq!(page.shown(), "Member");
        assert!(dialog.is_open(), "the dialog stays open");
    }

    /// The value's text and the item's text: where each starts, and the
    /// item's vertical middle against the trigger's.
    fn text_start(element: &Element) -> f32 {
        let rect = element.bounding_rect().unwrap().unwrap();
        let padding = element.computed_style().unwrap().padding_left.value();
        rect.x + padding
    }

    #[test]
    fn an_item_aligned_list_puts_the_chosen_item_over_the_value() {
        let page = select_with(
            Theme::LIGHT,
            SelectOptions {
                default_value: Some("dark".into()),
                ..SelectOptions::default()
            },
            SelectPosition::ItemAligned,
            "250px 200px",
        );
        page.click_at(&page.trigger);
        assert_eq!(page.focused(), "Dark");
        page.settle();
        let listbox = page.listbox().unwrap();
        assert_eq!(
            attr(&listbox, "data-side"),
            None,
            "over the trigger, no side"
        );
        let trigger = page.trigger.bounding_rect().unwrap().unwrap();
        let dark = page.option("Dark");
        let item = dark.bounding_rect().unwrap().unwrap();
        assert!(
            ((item.y + item.height / 2.0) - (trigger.y + trigger.height / 2.0)).abs() < 0.5,
            "the chosen item is level with the trigger: {item:?}, {trigger:?}"
        );
        let value = find(&page.trigger, &|element| {
            attr(element, "data-slot").as_deref() == Some("select-value")
        })
        .unwrap();
        let value_start = value.bounding_rect().unwrap().unwrap().x;
        assert!(
            (text_start(&dark) - value_start).abs() < 0.5,
            "its text starts where the value's does"
        );
        let list = listbox.bounding_rect().unwrap().unwrap();
        assert!(list.width >= trigger.width, "it covers the trigger");
        page.click_at(&page.option("System"));
        assert_eq!(page.shown(), "System");
        // The closing list still covers the trigger until its exit ends.
        page.settle();
        page.click_at(&page.trigger);
        page.settle();
        let system = page.option("System").bounding_rect().unwrap().unwrap();
        assert!(
            ((system.y + system.height / 2.0) - (trigger.y + trigger.height / 2.0)).abs() < 0.5,
            "the newly chosen item is the one over the trigger"
        );
    }

    #[test]
    fn an_item_aligned_list_without_a_value_aligns_the_first_item() {
        let page = select_with(
            Theme::LIGHT,
            SelectOptions::default(),
            SelectPosition::ItemAligned,
            "250px 200px",
        );
        page.click_at(&page.trigger);
        page.settle();
        let trigger = page.trigger.bounding_rect().unwrap().unwrap();
        let light = page.option("Light").bounding_rect().unwrap().unwrap();
        assert!(((light.y + light.height / 2.0) - (trigger.y + trigger.height / 2.0)).abs() < 0.5);
    }

    #[test]
    fn an_item_aligned_list_that_does_not_fit_goes_below() {
        // The last item level with a trigger near the top would put the list's
        // top above the viewport.
        let page = select_with(
            Theme::LIGHT,
            SelectOptions {
                default_value: Some("system".into()),
                ..SelectOptions::default()
            },
            SelectPosition::ItemAligned,
            "10px 200px",
        );
        page.click_at(&page.trigger);
        page.settle();
        let listbox = page.listbox().unwrap();
        assert_eq!(attr(&listbox, "data-side").as_deref(), Some("bottom"));
        let trigger = page.trigger.bounding_rect().unwrap().unwrap();
        let list = listbox.bounding_rect().unwrap().unwrap();
        assert_eq!(
            list.y,
            trigger.y + trigger.height + 4.0,
            "as in the popper position"
        );
    }
}
