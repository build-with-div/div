//! Tabs: shadcn/ui `tabs.tsx`, the default variant, over the tabs primitive
//! ([`TabsState`]).
//!
//! `Tabs`: `flex gap-2`, plus `flex-col` when horizontal. `TabsList`:
//! `inline-flex w-fit items-center justify-center rounded-lg p-[3px]
//! text-muted-foreground bg-muted`, `h-9` when horizontal and `h-fit
//! flex-col` when vertical. `TabsTrigger`: `relative inline-flex
//! h-[calc(100%-1px)] flex-1 items-center justify-center gap-1.5 rounded-md
//! border border-transparent px-2 py-1 text-sm font-medium whitespace-nowrap
//! text-foreground/60`, `w-full justify-start` when vertical,
//! `disabled:pointer-events-none disabled:opacity-50`, and when active
//! `shadow-sm bg-background text-foreground` (dark: `border-input
//! bg-input/30`; inactive dark text is `text-muted-foreground`).
//! `TabsContent`: `flex-1 outline-none`.
//!
//! The root provides its [`TabsState`] to the parts built inside it (RFC
//! 0003, the amendment of 11 December 2026); a part may also be given
//! `state`, which it then uses instead. The trigger's `hover:`,
//! `focus-visible:` and `data-[state=active]:` styles are style rules on a
//! state class ([`crate::states`]). The `line` variant is not built: its
//! active indicator is an `::after` box, which Div cannot draw.

use div::prelude::*;
use div::typed_style::{Length, RendererStyleValue, StyleProperty};

use crate::css::{
    black_shadow, set, set_border, set_color, set_transition, set_typed, styled, with_opacity,
};
use crate::primitives::TabsState;
use crate::states::{ring, theme_name, translucent, StateRules, When};
use crate::{current_theme, Orientation};

/// `flex-1`: `flex: 1`, that is `1 1 0%`, written as longhands (Div has
/// no `flex` shorthand) with an `auto` basis.
///
/// Interim: Div sizes a `0%` basis as zero when the flex container's main
/// size is indefinite, where CSS treats it as `content`, and so lays out a
/// `w-fit` list of zero-basis triggers 6px wide. Here an `auto` basis gives
/// Chromium's sizes: the triggers' text does not wrap, so each ends at its
/// content size either way, and the panel's and the vertical list's main
/// sizes are indefinite, where `0%` is `content`. It goes back to `0%`
/// once the engine resolves it as CSS does.
const FLEX_1: [(&str, &str); 3] = [
    ("flex-grow", "1"),
    ("flex-shrink", "1"),
    ("flex-basis", "auto"),
];

/// The given state, else the nearest [`Tabs`]'s.
///
/// # Panics
///
/// If neither exists, naming the part.
fn part_state(state: Option<TabsState>, part: &str) -> TabsState {
    state.unwrap_or_else(|| {
        use_context::<TabsState>()
            .unwrap_or_else(|| panic!("{part} must be inside a Tabs, or be given state"))
    })
}

fn mount(parent: &Element, children: Vec<ViewNode>) {
    for child in children {
        mount_view(parent, child);
    }
}

/// The tabs root. `state` is the tabs' state, which it provides to the
/// parts in `children`.
#[allow(non_snake_case)]
#[component]
pub fn Tabs(state: TabsState, children: Children) -> ViewNode {
    let root = state.root();
    styled(&root, "tabs", &[("display", "flex"), ("gap", "8px")]);
    if state.orientation() == Orientation::Horizontal {
        set(&root, &[("flex-direction", "column")]);
    }
    provide_context(state);
    mount(&root, children.build());
    ViewNode::Element(root)
}

/// The list of triggers, in the default variant. It must be inside a
/// [`Tabs`] unless it is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn TabsList(
    #[prop(optional, into)] state: Option<TabsState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "TabsList");
    let theme = current_theme();
    let list = state.list();
    // `rounded-lg`: var(--radius).
    let radius = format!("{}px", theme.radius);
    styled(
        &list,
        "tabs-list",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("border-radius", &radius),
            ("padding", "3px"),
        ],
    );
    list.set_attribute("data-variant", "default")
        .expect("set data-variant");
    // w-fit and, when vertical, h-fit. Interim: Div's it-content
    // length is it-content(0px), which sizes the list to its padding.
    // The list is a flex item of the root, so the size it fits to is its
    // cross size there, and lign-self: flex-start gives the same box:
    // it-content on the cross axis, unstretched, at the start.
    set(&list, &[("align-self", "flex-start")]);
    set_color(&list, "color", theme.muted_foreground);
    set_color(&list, "background-color", theme.muted);
    match state.orientation() {
        Orientation::Horizontal => set(&list, &[("height", "36px")]),
        Orientation::Vertical => set(&list, &[("flex-direction", "column")]),
    }
    mount(&list, children);
    ViewNode::Element(list)
}

/// The trigger of the tab `value`, holding `children`. It must be inside a
/// [`Tabs`] unless it is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn TabsTrigger(
    #[prop(optional, into)] state: Option<TabsState>,
    value: &'static str,
    disabled: bool,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "TabsTrigger");
    let theme = current_theme();
    let trigger = state.trigger(value, disabled);
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    styled(
        &trigger,
        "tabs-trigger",
        &[
            // Preflight's `background-color: transparent` is the state
            // class's base rule, below.
            ("position", "relative"),
            ("display", "inline-flex"),
            // `flex-1` (`flex: 1`); see [`FLEX_1`].
            FLEX_1[0],
            FLEX_1[1],
            FLEX_1[2],
            ("align-items", "center"),
            ("justify-content", "center"),
            ("gap", "6px"),
            ("border-radius", &radius),
            ("padding", "4px 8px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
        ],
    );
    trigger
        .set_native_appearance(false)
        .expect("authored button appearance");
    set_border(&trigger, "1");
    match state.orientation() {
        // h-[calc(100%-1px)], as a typed value: Div's height literal
        // accepts no calc().
        Orientation::Horizontal => set_typed(
            &trigger,
            StyleProperty::Height,
            RendererStyleValue::Height(Length::calc_percent_px(100.0, -1.0)),
        ),
        // The vertical list's height is its content's, so the percentage
        // has nothing to resolve against and CSS treats the height as
        // uto. Interim: Div resolves it against zero, so it is left
        // uto here.
        Orientation::Vertical => set(
            &trigger,
            &[("width", "100%"), ("justify-content", "flex-start")],
        ),
    }
    if disabled {
        set(&trigger, &[("pointer-events", "none"), ("opacity", "0.5")]);
    }

    // The colors, border color and shadow are the state class's: the
    // base rule, `hover:text-foreground`, the `focus-visible:` ring and
    // outline, then the `data-[state=active]:` rules, which Tailwind puts
    // after them. The primitive keeps `data-state` current.
    let active = When::Attribute("data-state", "active");
    // `shadow-sm`: 0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)
    let shadow_sm = vec![
        black_shadow(0.0, 1.0, 3.0, 0.0, 0.1),
        black_shadow(0.0, 1.0, 2.0, -1.0, 0.1),
    ];
    let ring_layer = ring(translucent(theme.ring, 0.5));
    let mut active_focused = vec![ring_layer.clone()];
    active_focused.extend(shadow_sm.clone());
    StateRules::default()
        .rule(&[], |rule| {
            let text = if theme.dark {
                theme.muted_foreground.css().to_owned()
            } else {
                with_opacity(theme.foreground, 60)
            };
            rule.set("color", text)
                .set("background-color", "transparent")
                .border_color("transparent")
                .shadow(Vec::new())
        })
        .rule(&[When::Hover], |rule| rule.set("color", theme.foreground))
        // `focus-visible:outline-1 focus-visible:outline-ring`
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring_layer])
                .set("outline-style", "solid")
                .set("outline-width", "1")
                .set("outline-color", theme.ring)
        })
        .rule(&[active], |rule| {
            let rule = rule.set("color", theme.foreground).shadow(shadow_sm);
            if theme.dark {
                rule.border_color(theme.input)
                    .set("background-color", with_opacity(theme.input, 30))
            } else {
                rule.set("background-color", theme.background)
            }
        })
        .rule(&[active, When::FocusVisible], |rule| {
            // The ring stays over `shadow-sm`; in dark mode
            // `dark:data-[state=active]:border-input` outranks the ring's
            // border color.
            let rule = rule.shadow(active_focused);
            if theme.dark {
                rule.border_color(theme.input)
            } else {
                rule.border_color(theme.ring)
            }
        })
        .apply(
            &trigger,
            &format!("div-tabs-trigger-{}", theme_name(theme.dark)),
        );
    set_transition(&trigger, "color, box-shadow");

    mount(&trigger, children);
    ViewNode::Element(trigger)
}

/// The panel of the tab `value`, holding `children` while it is selected.
/// It must be inside a [`Tabs`] unless it is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn TabsContent(
    #[prop(optional, into)] state: Option<TabsState>,
    value: &'static str,
    children: Vec<ViewNode>,
) -> ViewNode {
    let content = part_state(state, "TabsContent").content(value, children);
    styled(
        &content,
        "tabs-content",
        &[
            // `flex-1` (`flex: 1`); see [`FLEX_1`].
            FLEX_1[0],
            FLEX_1[1],
            FLEX_1[2],
            ("outline-style", "none"),
        ],
    );
    ViewNode::Element(content)
}

#[cfg(test)]
mod tests {
    use div::prelude::{with_document, Document};
    use div::{Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::TabsOptions;

    fn tabs(default_value: &str) -> TabsState {
        TabsState::new(TabsOptions {
            default_value: Some(default_value.into()),
            ..TabsOptions::default()
        })
    }

    fn child(element: &Element, index: usize) -> Element {
        let mut node = element.first_child().unwrap().expect("a first child");
        for _ in 0..index {
            node = node.next_sibling().unwrap().expect("a next sibling");
        }
        node
    }

    /// The tree under `element`: each node's name, attributes and text.
    fn dump(element: &Element) -> String {
        let mut out = format!(
            "<{:?} {:?} {:?}>",
            element.local_name().unwrap(),
            element.attributes().unwrap(),
            element.text_content().unwrap()
        );
        let mut next = element.first_child().unwrap();
        while let Some(node) = next {
            out.push_str(&dump(&node));
            next = node.next_sibling().unwrap();
        }
        out
    }

    fn click(document: &Document, element: &Element) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
    }

    /// Two tabs, the second disabled, with `state={..}` on every part
    /// (`explicit`) or on the root only.
    fn example(document: &Document, explicit: bool) -> TabsState {
        with_document(document, || {
            let state = tabs("account");
            let view = if explicit {
                view! {
                    <Tabs state={state.clone()}>
                        <TabsList state={state.clone()}>
                            <TabsTrigger state={state.clone()} value={"account"} disabled={false}>
                                "Account"
                            </TabsTrigger>
                            <TabsTrigger state={state.clone()} value={"password"} disabled={false}>
                                "Password"
                            </TabsTrigger>
                        </TabsList>
                        <TabsContent state={state.clone()} value={"account"}>"Account panel"</TabsContent>
                        <TabsContent state={state.clone()} value={"password"}>"Password panel"</TabsContent>
                    </Tabs>
                }
            } else {
                view! {
                    <Tabs state={state.clone()}>
                        <TabsList>
                            <TabsTrigger value={"account"} disabled={false}>"Account"</TabsTrigger>
                            <TabsTrigger value={"password"} disabled={false}>"Password"</TabsTrigger>
                        </TabsList>
                        <TabsContent value={"account"}>"Account panel"</TabsContent>
                        <TabsContent value={"password"}>"Password panel"</TabsContent>
                    </Tabs>
                }
            };
            mount_view(&document.body(), view);
            state
        })
    }

    /// `text` with each number in a generated id (a quoted value starting
    /// `div-`) replaced by the order of its first appearance, so two trees
    /// that differ only in their unique ids' counters compare equal.
    fn canonical_numbers(text: &str) -> String {
        let mut seen: Vec<String> = Vec::new();
        let mut out = String::new();
        let mut digits = String::new();
        let mut flush = |digits: &mut String, out: &mut String| {
            let quoted = out.rsplit('"').next().unwrap_or_default();
            if !digits.is_empty() && !quoted.starts_with("div-") {
                out.push_str(digits);
                digits.clear();
            } else if !digits.is_empty() {
                let index = seen
                    .iter()
                    .position(|seen| seen == digits)
                    .unwrap_or_else(|| {
                        seen.push(digits.clone());
                        seen.len() - 1
                    });
                out.push_str(&format!("#{index}"));
                digits.clear();
            }
        };
        for character in text.chars() {
            if character.is_ascii_digit() {
                digits.push(character);
            } else {
                flush(&mut digits, &mut out);
                out.push(character);
            }
        }
        flush(&mut digits, &mut out);
        out
    }

    #[test]
    fn parts_in_a_root_build_the_same_dom_as_parts_given_state() {
        let build = |explicit| {
            let document = Document::new(800, 600).unwrap();
            example(&document, explicit);
            canonical_numbers(&dump(&document.body()))
        };
        assert_eq!(build(true), build(false));
    }

    #[test]
    fn a_trigger_in_a_root_selects_its_tab() {
        let document = Document::new(800, 600).unwrap();
        let state = example(&document, false);
        document.begin_frame(16.0).unwrap();
        let list = child(&child(&document.body(), 0), 0);
        click(&document, &child(&list, 1));
        document.begin_frame(33.0).unwrap();
        assert!(state.is_selected("password"));
        assert!(!state.is_selected("account"));
    }

    /// The id prefix of the tabs an element belongs to: its `name`
    /// attribute (an id or `aria-controls`) without `suffix`.
    fn prefix(element: &Element, name: &str, suffix: &str) -> String {
        let value = element.get_attribute(name).unwrap().expect(name);
        value.strip_suffix(suffix).expect(suffix).to_owned()
    }

    #[test]
    fn nested_tabs_each_find_their_own_root() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = view! {
                <Tabs state={tabs("a")}>
                    <TabsList>
                        <TabsTrigger value={"a"} disabled={false}>"A"</TabsTrigger>
                    </TabsList>
                    <TabsContent value={"a"}>
                        <Tabs state={tabs("x")}>
                            <TabsList>
                                <TabsTrigger value={"x"} disabled={false}>"X"</TabsTrigger>
                            </TabsList>
                            <TabsContent value={"x"}>"X"</TabsContent>
                        </Tabs>
                    </TabsContent>
                    <TabsContent value={"b"}>"B"</TabsContent>
                </Tabs>
            };
            mount_view(&document.body(), view);
        });
        let root = child(&document.body(), 0);
        let outer_trigger = child(&child(&root, 0), 0);
        let inner = child(&child(&root, 1), 0);
        let inner_trigger = child(&child(&inner, 0), 0);
        let inner_content = child(&inner, 1);
        let after = child(&root, 2);
        let outer_prefix = prefix(&outer_trigger, "aria-controls", "-content-a");
        let inner_prefix = prefix(&inner_trigger, "aria-controls", "-content-x");
        assert_ne!(outer_prefix, inner_prefix);
        assert_eq!(prefix(&inner_content, "id", "-content-x"), inner_prefix);
        // A part after the inner root finds the outer one again.
        assert_eq!(prefix(&after, "id", "-content-b"), outer_prefix);
    }

    #[test]
    fn a_given_state_overrides_the_root() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let given = tabs("x");
            let view = view! {
                <div>
                    <Tabs state={tabs("a")}>
                        <TabsList>
                            <TabsTrigger state={given.clone()} value={"x"} disabled={false}>
                                "X"
                            </TabsTrigger>
                        </TabsList>
                        <TabsContent value={"a"}>"A"</TabsContent>
                    </Tabs>
                    <TabsContent state={given.clone()} value={"x"}>"X"</TabsContent>
                </div>
            };
            mount_view(&document.body(), view);
        });
        let wrapper = child(&document.body(), 0);
        let root = child(&wrapper, 0);
        let trigger = child(&child(&root, 0), 0);
        let given = prefix(&trigger, "aria-controls", "-content-x");
        assert_eq!(prefix(&child(&wrapper, 1), "id", "-content-x"), given);
        assert_ne!(prefix(&child(&root, 1), "id", "-content-a"), given);
    }

    #[test]
    #[should_panic(expected = "TabsList must be inside a Tabs, or be given state")]
    fn a_list_outside_a_tabs_panics() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || view! { <TabsList>"List"</TabsList> });
    }

    #[test]
    #[should_panic(expected = "TabsTrigger must be inside a Tabs, or be given state")]
    fn a_trigger_outside_a_tabs_panics() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            view! { <TabsTrigger value={"a"} disabled={false}>"A"</TabsTrigger> }
        });
    }

    #[test]
    #[should_panic(expected = "TabsContent must be inside a Tabs, or be given state")]
    fn content_outside_a_tabs_panics() {
        let document = Document::new(800, 600).unwrap();
        with_document(
            &document,
            || view! { <TabsContent value={"a"}>"A"</TabsContent> },
        );
    }
}
