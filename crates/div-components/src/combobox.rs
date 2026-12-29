//! Combobox: shadcn/ui's combobox example, `examples/combobox-demo.tsx` of
//! shadcn/ui at tag `shadcn@4.23.0` (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/examples/`: a
//! [`crate::Popover`] whose trigger is an outline [`crate::Button`]
//! (`role="combobox"`, `w-[200px] justify-between`) showing the chosen
//! item's label or a placeholder, and whose content (`w-[200px] p-0`) holds a
//! [`crate::Command`] with an input, an empty element and a group of items.
//! Each item ends with Lucide's check (`ml-auto`), shown (`opacity-100`)
//! on the chosen item and hidden (`opacity-0`) on the others. Choosing the
//! chosen item clears the value, as the example's `onSelect` does.
//!
//! The behaviour is the combobox primitive's ([`ComboboxState`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::set;
use crate::dialog::part_button;
use crate::icons::{icon_element, unsized_icon, Icon};
use crate::popover::style_card;
use crate::primitives::command::OnCommandSelect;
use crate::primitives::tooltip::Side;
use crate::primitives::{Align, ComboboxOptions, ComboboxState};
use crate::states::{StateRules, Target, When};
use crate::{ButtonSize, ButtonVariant};

/// The items' labels by value, for the trigger.
#[derive(Clone)]
struct Labels {
    by_value: Rc<RefCell<HashMap<String, String>>>,
    version: Signal<u32>,
}

fn part_state(part: &str) -> (ComboboxState, Labels) {
    let state = use_context::<ComboboxState>()
        .unwrap_or_else(|| panic!("{part} must be inside a Combobox"));
    let labels = use_context::<Labels>().expect("a Combobox provides its labels");
    (state, labels)
}

/// The combobox root: provides its state (`state`, else a new one) to the
/// parts in `children`, as both a combobox and its popover. It renders no
/// element. While `disabled` is true, its trigger is disabled and its list
/// closed.
#[allow(non_snake_case)]
#[component]
pub fn Combobox(
    #[prop(optional, into)] state: Option<ComboboxState>,
    #[prop(optional, into)] disabled: BoolProp,
    children: Children,
) -> ViewNode {
    let state = state.unwrap_or_else(|| ComboboxState::new(ComboboxOptions::default()));
    state.disable_while(disabled.or(crate::form::field_disabled()));
    provide_context(state.popover().clone());
    provide_context(state.clone());
    provide_context(Labels {
        by_value: Rc::new(RefCell::new(HashMap::new())),
        version: create_signal(0),
    });
    ViewNode::Fragment(children.build())
}

/// The trigger: an outline button `width` wide (`w-[200px]`) showing the
/// chosen item's label, or `placeholder`, followed by a half-opacity icon.
#[allow(non_snake_case)]
#[component]
pub fn ComboboxTrigger(
    #[prop(optional, into)] placeholder: crate::TextProp,
    #[prop(default = String::from("200px"), into)] width: String,
) -> ViewNode {
    let (state, labels) = part_state("ComboboxTrigger");
    let trigger = state.trigger();
    part_button(
        &trigger,
        "popover-trigger",
        Some(ButtonVariant::Outline),
        Some(ButtonSize::Default),
    );
    set(
        &trigger,
        &[("width", &width), ("justify-content", "space-between")],
    );
    let label = Element::create(&current_document(), "span").expect("create the label");
    trigger.append_child(&label).expect("hold the label");
    let icon = unsized_icon(Icon::ChevronsUpDown);
    set(&icon, &[("opacity", "0.5")]);
    trigger.append_child(&icon).expect("hold the icon");
    let weak = label.downgrade();
    create_effect(move || {
        let value = state.value();
        labels.version.get();
        let text = labels
            .by_value
            .borrow()
            .get(&value)
            .cloned()
            .unwrap_or_else(|| placeholder.get());
        if let Some(label) = weak.upgrade() {
            let _ = label.set_text(&text);
        }
    });
    ViewNode::Element(trigger)
}

/// The popover's content, `width` wide (`w-[200px] p-0`), centred 4px
/// below the trigger; it holds a [`crate::Command`].
#[allow(non_snake_case)]
#[component]
pub fn ComboboxContent(
    #[prop(default = String::from("200px"), into)] width: String,
    children: Vec<ViewNode>,
) -> ViewNode {
    let (state, _) = part_state("ComboboxContent");
    state
        .popover()
        .set_placement(Side::Bottom, Align::Center, 4.0, 0.0);
    let content = state.content();
    style_card(&content, "popover-content", &width);
    set(&content, &[("padding", "0px")]);
    for child in children {
        mount_view(&content, child);
    }
    ViewNode::Element(content)
}

/// An item choosing `value`, showing `label` and the check of the chosen
/// item. The label defaults to the value. `on_select` runs after choosing.
#[allow(non_snake_case)]
#[component]
pub fn ComboboxItem(
    #[prop(into)] value: String,
    #[prop(builder_default = value.clone(), into)] label: String,
    #[prop(optional, into)] keywords: Vec<&'static str>,
    #[prop(optional, into)] disabled: BoolProp,
    #[prop(optional, into)] on_select: Option<OnCommandSelect>,
) -> ViewNode {
    let (state, labels) = part_state("ComboboxItem");
    labels
        .by_value
        .borrow_mut()
        .insert(value.clone(), label.clone());
    labels.version.update(|version| *version += 1);
    let item = state.item(&value, &keywords, disabled, on_select);
    crate::command::style_item(&item);
    item.create_text_child(&label).expect("hold the label");
    // `<Check className={cn("ml-auto", value === framework.value ?
    // "opacity-100" : "opacity-0")} />`.
    let check = icon_element(Icon::Check, 16.0);
    set(&check, &[("margin-left", "auto")]);
    item.append_child(&check).expect("hold the check");
    StateRules::default()
        .rule_on(Target::Descendant("svg"), &[], |rule| {
            rule.set("opacity", "0")
        })
        .rule_on(
            Target::DescendantWhile("svg"),
            &[When::Attribute("data-checked", "true")],
            |rule| rule.set("opacity", "1"),
        )
        .apply(&item, "div-combobox-item-check");
    ViewNode::Element(item)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;
    use crate::test_support::slot;
    use crate::{
        with_theme, Command, CommandEmpty, CommandEmptyProps, CommandGroup, CommandGroupProps,
        CommandInput, CommandInputProps, CommandList, CommandListProps, CommandProps, Theme,
    };

    const FRAMEWORKS: [(&str, &str); 5] = [
        ("next.js", "Next.js"),
        ("sveltekit", "SvelteKit"),
        ("nuxt.js", "Nuxt.js"),
        ("remix", "Remix"),
        ("astro", "Astro"),
    ];

    fn page() -> Driver {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 40px">
                        <Combobox>
                            <ComboboxTrigger placeholder={"Select framework..."} />
                            <ComboboxContent>
                                <Command>
                                    <CommandInput placeholder={"Search framework..."} />
                                    <CommandList>
                                        <CommandEmpty>"No framework found."</CommandEmpty>
                                        <CommandGroup>
                                            {FRAMEWORKS
                                                .iter()
                                                .map(|(value, label)| view! { <ComboboxItem value={*value} label={*label} /> })
                                                .collect::<Vec<_>>()}
                                        </CommandGroup>
                                    </CommandList>
                                </Command>
                            </ComboboxContent>
                        </Combobox>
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

    fn checks(element: &Element, found: &mut Vec<f32>) {
        if element.local_name().unwrap().as_deref() == Some("svg")
            && element.get_attribute("class").unwrap().as_deref() == Some("lucide lucide-check")
        {
            found.push(element.computed_style().unwrap().opacity);
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            checks(&node, found);
            child = node.next_sibling().unwrap();
        }
    }

    fn opacities(content: &Element) -> Vec<f32> {
        let mut found = Vec::new();
        checks(content, &mut found);
        found
    }

    #[test]
    fn the_trigger_places_a_decorative_icon_at_the_right() {
        let driver = page();
        let document = &driver.document;
        let trigger = slot(&document.body(), "popover-trigger").expect("the trigger");
        let label = trigger.first_child().unwrap().expect("the label");
        let icon = label
            .next_sibling()
            .unwrap()
            .expect("the icon after the label");
        assert!(icon.next_sibling().unwrap().is_none());
        assert_eq!(icon.local_name().unwrap().as_deref(), Some("svg"));
        assert_eq!(
            icon.get_attribute("class").unwrap().as_deref(),
            Some("lucide lucide-chevrons-up-down")
        );
        assert_eq!(
            icon.get_attribute("aria-hidden").unwrap().as_deref(),
            Some("true")
        );
        assert_eq!(icon.computed_style().unwrap().opacity, 0.5);

        let button = trigger.bounding_rect().unwrap().unwrap();
        let label = label.bounding_rect().unwrap().unwrap();
        let rect = icon.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.width, rect.height), (16.0, 16.0));
        assert!(label.x + label.width < rect.x);
        // Outline border (1px) plus px-3 on a button with a direct SVG child.
        assert_eq!(rect.x + rect.width, button.x + button.width - 13.0);
        assert_eq!(rect.y + rect.height / 2.0, button.y + button.height / 2.0);

        // On the upper chevron's stroke, the hit goes to the button instead.
        let (x, y) = (rect.x + 6.0, rect.y + 14.0 / 3.0);
        let hit = document.hit_test(x, y).unwrap().expect("a hit at the icon");
        assert_eq!(
            hit.get_attribute("data-slot").unwrap().as_deref(),
            Some("popover-trigger")
        );
        // Negative control: the same point really can hit the SVG with pointer events enabled.
        set(&icon, &[("pointer-events", "auto")]);
        document.update_all().unwrap();
        let hit = document
            .hit_test(x, y)
            .unwrap()
            .expect("a hit with pointer events enabled");
        assert!(icon.contains(&hit).unwrap());
    }

    #[test]
    fn it_shows_the_chosen_label_and_checks_the_chosen_item() {
        let mut driver = page();
        let body = driver.document.body();
        let trigger = slot(&body, "popover-trigger").expect("the trigger");
        assert_eq!(
            trigger.get_attribute("role").unwrap().as_deref(),
            Some("combobox")
        );
        assert_eq!(trigger.text_content().unwrap(), "Select framework...");
        let rect = trigger.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.width, 200.0, "w-[200px]");
        driver.click(&trigger);
        driver.frames(300.0);
        let content = slot(&body, "popover-content").unwrap();
        let card = content.bounding_rect().unwrap().unwrap();
        assert_eq!(card.width, 200.0);
        let root = slot(&content, "command").unwrap();
        let inner = root.bounding_rect().unwrap().unwrap();
        assert_eq!((inner.x, inner.y), (card.x + 1.0, card.y + 1.0), "p-0");
        assert_eq!(opacities(&content), vec![0.0; 5], "nothing chosen");
        driver.press(Key::ArrowDown);
        driver.press(Key::Enter);
        driver.frames(300.0);
        assert_eq!(trigger.text_content().unwrap(), "SvelteKit");
        driver.click(&trigger);
        driver.frames(300.0);
        assert_eq!(opacities(&content), vec![0.0, 1.0, 0.0, 0.0, 0.0]);
        // Choosing it again clears it, as the example does.
        driver.press(Key::ArrowDown);
        driver.press(Key::Enter);
        driver.frames(300.0);
        assert_eq!(trigger.text_content().unwrap(), "Select framework...");
    }
}
