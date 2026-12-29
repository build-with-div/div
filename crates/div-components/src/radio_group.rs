//! Radio group: shadcn/ui `radio-group.tsx` over the radio group primitive
//! ([`RadioGroupState`]).
//!
//! Root (`data-slot="radio-group"`): `grid gap-3`. Item
//! (`data-slot="radio-group-item"`): `aspect-square size-4 shrink-0
//! rounded-full border border-input text-primary shadow-xs outline-none
//! focus-visible:border-ring focus-visible:ring-[3px]
//! focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50
//! aria-invalid:border-destructive aria-invalid:ring-destructive/20
//! dark:bg-input/30 dark:aria-invalid:ring-destructive/40`. Indicator
//! (`data-slot="radio-group-indicator"`, only while checked): `relative flex
//! items-center justify-center`, holding Lucide's `CircleIcon` with
//! `absolute top-1/2 left-1/2 size-2 -translate-x-1/2 -translate-y-1/2
//! fill-primary`.
//!
//! The root provides its [`RadioGroupState`] to the items built inside it;
//! an item may also be given `state`. The item's border color and shadow,
//! which `focus-visible` and `aria-invalid` change, are style rules on a
//! state class ([`crate::states`]); `aria-invalid` is the item's `invalid`
//! prop and `disabled` its `disabled` prop or the group's.
//!
//! Lucide's circle is an inline
//! `<svg>` holding one `<circle>`; Div creates the `svg` element, a replaced
//! box, but draws no SVG shapes yet (RFC 0009), so the indicator's box is
//! laid out and its filled circle is not drawn. `aspect-square` is left out:
//! `size-4` already gives the item equal sides.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set, set_border, set_color, set_transition, styled, with_opacity};
use crate::primitives::RadioGroupState;
use crate::states::{ring, theme_name, StateRules, When};
use crate::theme::look;

/// The given state, else the nearest [`RadioGroup`]'s.
///
/// # Panics
///
/// If neither exists.
fn part_state(state: Option<RadioGroupState>) -> RadioGroupState {
    state.unwrap_or_else(|| {
        use_context::<RadioGroupState>().unwrap_or_else(|| {
            panic!("RadioGroupItem must be inside a RadioGroup, or be given state")
        })
    })
}

/// A shadcn/ui radio group. `state` holds which item is checked; see
/// [`RadioGroupState`]. It provides the state to the items in `children`,
/// which may be nested in other elements (each item beside its label).
/// `disabled` disables every item, as the state's option does.
#[allow(non_snake_case)]
#[component]
pub fn RadioGroup(
    #[prop(builder_default = RadioGroupState::new(Default::default()))] state: RadioGroupState,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    state.disable_while(disabled.or(crate::form::field_disabled()));
    let root = state.root();
    styled(
        &root,
        "radio-group",
        &[("display", "grid"), ("gap", "12px")],
    );
    crate::form::connect_group(&root);
    provide_context(state);
    for child in children.build() {
        mount_view(&root, child);
    }
    ViewNode::Element(root)
}

/// The radio button of the item `value`. It must be inside a [`RadioGroup`]
/// unless it is given `state`. `disabled` disables this item (the group's
/// `disabled` disables all of them); `invalid` sets
/// `aria-invalid="true"`; `id` lets a `<label for>` name it.
#[allow(non_snake_case)]
#[component]
pub fn RadioGroupItem(
    #[prop(optional, into)] state: Option<RadioGroupState>,
    #[prop(into)] value: String,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] invalid: BoolProp,
    #[prop(optional, into)] id: String,
) -> ViewNode {
    let state = part_state(state);
    let theme = look();
    let item = state.item(&value, disabled.clone());
    styled(
        &item,
        "radio-group-item",
        &[
            ("width", "16px"),
            ("height", "16px"),
            ("flex-shrink", "0"),
            // `rounded-full` is calc(infinity * 1px); any radius of at least
            // half the side draws the same circle.
            ("border-radius", "9999px"),
            ("outline-style", "none"),
        ],
    );
    item.set_native_appearance(false)
        .expect("authored button appearance");
    if !id.is_empty() {
        item.set_id(&id).expect("set the item id");
    }
    set_border(&item, "1");
    // `text-primary`
    set_color(&item, "color", theme.primary);
    // `border-input`, preflight's `bg-transparent` for buttons and
    // `shadow-xs`, then `dark:bg-input/30`, then the `focus-visible:` ring, then
    // `aria-invalid:border-destructive aria-invalid:ring-destructive/20`
    // (`dark:` /40), in Tailwind's order.
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let invalid_ring = |percent| ring(with_opacity(theme.destructive, percent));
    let invalid_state = When::Attribute("aria-invalid", "true");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color(theme.input)
                .shadow(vec![shadow.clone()])
                .set("background-color", "transparent")
        })
        .rule(&[When::Dark], |rule| {
            rule.set("background-color", with_opacity(theme.input, 30))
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
        .apply(
            &item,
            &format!("div-radio-group-item-{}", theme_name(theme)),
        );
    set_transition(&item, "color, box-shadow");

    state.indicator(&item, &value, |indicator| {
        styled(
            indicator,
            "radio-group-indicator",
            &[
                ("position", "relative"),
                ("display", "flex"),
                ("align-items", "center"),
                ("justify-content", "center"),
            ],
        );
        indicator
            .append_child(&circle_icon())
            .expect("attach the circle icon");
    });

    let input = state.form_input(
        &item,
        &value,
        disabled,
        crate::form::field_name().as_deref(),
    );
    crate::form::connect(&item, input.as_ref(), invalid);
    crate::css::with_form_input(item, input)
}

/// Lucide's `CircleIcon` with `absolute top-1/2 left-1/2 size-2
/// -translate-x-1/2 -translate-y-1/2 fill-primary`.
fn circle_icon() -> Element {
    let svg = crate::icons::icon_element(crate::icons::Icon::Circle, 8.0);
    set(
        &svg,
        &[
            ("position", "absolute"),
            ("top", "50%"),
            ("left", "50%"),
            ("transform", "translate(-50%, -50%)"),
        ],
    );
    set_color(&svg, "fill", look().primary);
    svg
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use div::prelude::*;
    use div::typed_style::StyleColor;
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use crate::primitives::{Key, RadioGroupOptions, RadioGroupState};
    use crate::states::{settle, translucent};
    use crate::Theme;
    use crate::{with_theme, RadioGroup, RadioGroupItem, RadioGroupItemProps, RadioGroupProps};

    /// A group of three items, `a`, `b` (disabled) and `c`, each beside a
    /// `<label for>`, after a button that holds the focus first.
    fn page(theme: Theme, options: RadioGroupOptions, invalid: bool) -> (Document, Vec<Element>) {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, || {
                let state = RadioGroupState::new(options);
                view! {
                    <div>
                        <RadioGroup state={state}>
                            <div>
                                <RadioGroupItem value={"a"} disabled={false} invalid={invalid} id={"item-a".to_owned()} />
                                <label for="item-a">"A"</label>
                            </div>
                            <div>
                                <RadioGroupItem value={"b"} disabled={true} invalid={invalid} />
                            </div>
                            <div>
                                <RadioGroupItem value={"c"} disabled={false} invalid={invalid} />
                            </div>
                        </RadioGroup>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let root = document
            .body()
            .first_child()
            .unwrap()
            .and_then(|wrapper| wrapper.first_child().unwrap())
            .expect("the group");
        let mut items = Vec::new();
        let mut row = root.first_child().unwrap();
        while let Some(current) = row {
            items.push(current.first_child().unwrap().expect("an item"));
            row = current.next_sibling().unwrap();
        }
        (document, items)
    }

    fn press(document: &Document, key: Key) {
        let (code, text) = (key.code(), key.text());
        document
            .dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
            .unwrap();
        document
            .dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
            .unwrap();
        settle(document);
    }

    fn click(document: &Document, element: &Element) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for kind in [
            MouseEventType::Move,
            MouseEventType::Down,
            MouseEventType::Up,
        ] {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        settle(document);
    }

    fn focused(document: &Document, element: &Element) -> bool {
        document
            .focused_element()
            .unwrap()
            .is_some_and(|focused| focused.is_same_node(element).unwrap())
    }

    fn checked(item: &Element) -> (String, String) {
        (
            item.get_attribute("aria-checked").unwrap().unwrap(),
            item.get_attribute("data-state").unwrap().unwrap(),
        )
    }

    fn is_checked(item: &Element) -> bool {
        checked(item) == ("true".to_owned(), "checked".to_owned())
    }

    #[test]
    fn the_group_and_items_carry_the_radio_roles() {
        let (_document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        let root = items[0]
            .parent()
            .unwrap()
            .unwrap()
            .parent()
            .unwrap()
            .unwrap();
        assert_eq!(
            root.get_attribute("role").unwrap().as_deref(),
            Some("radiogroup")
        );
        for item in &items {
            assert_eq!(
                item.get_attribute("role").unwrap().as_deref(),
                Some("radio")
            );
            assert_eq!(checked(item), ("false".to_owned(), "unchecked".to_owned()));
        }
        assert!(items[1].get_attribute("disabled").unwrap().is_some());
    }

    #[test]
    fn arrow_keys_move_focus_and_check_skipping_the_disabled_item() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        // With nothing checked, Tab enters on the first radio without
        // checking it.
        press(&document, Key::Tab);
        assert!(focused(&document, &items[0]));
        assert!(!is_checked(&items[0]));

        press(&document, Key::ArrowDown);
        assert!(focused(&document, &items[2]), "b is disabled and skipped");
        assert!(is_checked(&items[2]));
        assert!(!is_checked(&items[0]));

        press(&document, Key::ArrowRight);
        assert!(focused(&document, &items[0]), "wraps to the first");
        assert!(is_checked(&items[0]));
        assert!(!is_checked(&items[2]));

        press(&document, Key::ArrowUp);
        assert!(focused(&document, &items[2]), "wraps to the last");
        assert!(is_checked(&items[2]));

        press(&document, Key::ArrowLeft);
        assert!(focused(&document, &items[0]));
        assert!(is_checked(&items[0]));
        // Only the checked radio is in the tab order.
        assert_eq!(
            items[0].get_attribute("tabindex").unwrap().as_deref(),
            Some("0")
        );
        assert_eq!(
            items[2].get_attribute("tabindex").unwrap().as_deref(),
            Some("-1")
        );
    }

    #[test]
    fn space_checks_the_focused_radio_and_enter_does_not() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        press(&document, Key::Tab);
        press(&document, Key::Enter);
        assert!(!is_checked(&items[0]));
        press(&document, Key::Space);
        assert!(is_checked(&items[0]));
    }

    #[test]
    fn tab_enters_the_group_on_the_checked_radio() {
        let options = RadioGroupOptions {
            default_value: Some("c".into()),
            ..RadioGroupOptions::default()
        };
        let (document, items) = page(Theme::LIGHT, options, false);
        assert!(is_checked(&items[2]));
        press(&document, Key::Tab);
        assert!(focused(&document, &items[2]));
    }

    #[test]
    fn clicks_check_an_item_but_not_a_disabled_one() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        click(&document, &items[2]);
        assert!(is_checked(&items[2]));
        click(&document, &items[1]);
        assert!(!is_checked(&items[1]));
        assert!(is_checked(&items[2]));
        // A `<label for>` click activates its radio.
        let label = items[0].next_sibling().unwrap().expect("the label");
        click(&document, &label);
        assert!(is_checked(&items[0]));
    }

    #[test]
    fn a_controlled_group_reports_and_waits_for_the_caller() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        let value = create_signal(Some("a".to_owned()));
        let options = RadioGroupOptions {
            value: Some(value),
            on_value_change: Some(Rc::new(move |next: String| sink.borrow_mut().push(next))),
            ..RadioGroupOptions::default()
        };
        let (document, items) = page(Theme::LIGHT, options, false);
        click(&document, &items[2]);
        assert_eq!(*seen.borrow(), ["c"]);
        assert!(
            is_checked(&items[0]),
            "the caller has not updated the value"
        );
        value.set(Some("c".to_owned()));
        settle(&document);
        assert!(is_checked(&items[2]));
        assert!(!is_checked(&items[0]));
    }

    #[test]
    fn the_checked_item_holds_the_indicator() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        let indicator = |item: &Element| {
            item.first_child()
                .unwrap()
                .and_then(|child| child.get_attribute("data-slot").unwrap())
        };
        assert_eq!(indicator(&items[0]), None);
        click(&document, &items[0]);
        assert_eq!(
            indicator(&items[0]).as_deref(),
            Some("radio-group-indicator")
        );
        click(&document, &items[2]);
        assert_eq!(indicator(&items[0]), None);
        assert_eq!(
            indicator(&items[2]).as_deref(),
            Some("radio-group-indicator")
        );
    }

    #[test]
    fn keyboard_focus_rings_an_item_and_invalid_items_are_destructive() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        let style = items[0].computed_style().unwrap();
        assert_eq!(
            style.border_top_color,
            StyleColor::Resolved(Theme::LIGHT.input.color())
        );
        assert_eq!(style.box_shadow.len(), 1, "shadow-xs only");
        assert_eq!(style.color, Theme::LIGHT.primary.color());
        assert_eq!(items[1].computed_style().unwrap().opacity, 0.5);
        press(&document, Key::Tab);
        let style = items[0].computed_style().unwrap();
        assert_eq!(
            style.border_top_color,
            StyleColor::Resolved(Theme::LIGHT.ring.color())
        );
        assert_eq!(
            style.box_shadow[0].color,
            translucent(Theme::LIGHT.ring, 0.5)
        );

        let (document, items) = page(Theme::DARK, RadioGroupOptions::default(), true);
        let destructive = StyleColor::Resolved(Theme::DARK.destructive.color());
        assert_eq!(
            items[0].computed_style().unwrap().border_top_color,
            destructive
        );
        press(&document, Key::Tab);
        let style = items[0].computed_style().unwrap();
        assert_eq!(style.border_top_color, destructive);
        assert_eq!(
            style.box_shadow[0].color,
            translucent(Theme::DARK.destructive, 0.4)
        );
    }

    /// The checked item's dot is Lucide's circle, 8px, centred in the
    /// item, as a button centres its content.
    #[test]
    fn the_checked_item_draws_a_centred_dot() {
        let (document, items) = page(Theme::LIGHT, RadioGroupOptions::default(), false);
        click(&document, &items[0]);
        let item = items[0].bounding_rect().unwrap().expect("a box");
        let indicator = items[0].first_child().unwrap().expect("the indicator");
        let svg = indicator.first_child().unwrap().expect("the dot");
        assert_eq!(svg.local_name().unwrap().as_deref(), Some("svg"));
        let dot = svg.bounding_rect().unwrap().expect("a box");
        assert_eq!((dot.width, dot.height), (8.0, 8.0));
        let centre = |rect: &div::Rect| (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        assert_eq!(
            centre(&dot),
            centre(&item),
            "indicator {:?}",
            indicator.bounding_rect()
        );
    }
}
