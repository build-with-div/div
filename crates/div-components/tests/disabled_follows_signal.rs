//! `disabled` that follows a signal in the command menu, the combobox, the
//! navigation menu, the accordion, the collapsible and a button that is a
//! link; an open select closes; and labels dim beside a disabled control.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::typed_style::PointerEvents;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{
    AccordionOptions, AccordionState, AccordionType, CheckboxState, CollapsibleOptions,
    CollapsibleState, ComboboxOptions, ComboboxState, Key, PopoverOptions, RadioGroupState,
    SelectOptions, SelectState, SwitchState,
};
use div_components::*;

/// A document with `build`'s view, in a scope that lives as long as the test,
/// and the signal it is given.
fn page(build: impl FnOnce(Signal<bool>) -> ViewNode) -> (Document, Signal<bool>) {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(PRESET).unwrap();
    let signal = Rc::new(RefCell::new(None));
    let given = signal.clone();
    with_document(&document, || {
        create_scope(|| {
            let disabled = create_signal(false);
            *given.borrow_mut() = Some(disabled);
            mount_view(&document.body(), build(disabled));
        });
    });
    settle(&document);
    let disabled = signal.borrow().unwrap();
    (document, disabled)
}

fn settle(document: &Document) {
    document.update_all().unwrap();
    let start = document.get_time().unwrap();
    for frame in [16.0, 400.0, 416.0, 432.0] {
        document.begin_frame(start + frame).unwrap();
    }
}

fn find(root: &Element, test: &dyn Fn(&Element) -> bool) -> Option<Element> {
    if test(root) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = find(&node, test) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

fn slot(document: &Document, name: &str) -> Element {
    find(&document.body(), &|element| {
        attribute(element, "data-slot").as_deref() == Some(name)
    })
    .unwrap_or_else(|| panic!("no {name}"))
}

fn with_text(document: &Document, name: &str, text: &str) -> Element {
    find(&document.body(), &|element| {
        attribute(element, "data-slot").as_deref() == Some(name)
            && element.text_content().unwrap() == text
    })
    .unwrap_or_else(|| panic!("no {name} {text}"))
}

fn click(document: &Document, element: &Element) {
    let rect = element.bounding_rect().unwrap().unwrap();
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

fn press(document: &Document, key: Key) {
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document
            .dispatch_key_input(kind, key.code(), key.text(), None, Modifiers::NONE)
            .unwrap();
    }
    settle(document);
}

/// `disabled:pointer-events-none disabled:opacity-50`, and what goes with it.
fn assert_disabled(element: &Element, disabled: bool) {
    let style = element.computed_style().unwrap();
    assert_eq!(style.opacity, if disabled { 0.5 } else { 1.0 });
    assert_eq!(
        *style.pointer_events() == PointerEvents::None,
        disabled,
        "pointer-events"
    );
    assert_eq!(element.focus().is_err(), disabled, "takes focus");
}

#[test]
fn an_accordion_and_its_items_follow_disabled() {
    let state = Rc::new(RefCell::new(None));
    let kept = state.clone();
    let (document, one) = page(move |disabled| {
        let accordion = AccordionState::new(AccordionOptions {
            kind: AccordionType::Multiple,
            default_value: vec!["b".to_owned()],
            ..AccordionOptions::default()
        });
        let all = create_signal(false);
        *kept.borrow_mut() = Some((accordion.clone(), all));
        view! {
            <Accordion state={accordion} disabled={all}>
                <AccordionItem value={"a"} disabled={disabled}>
                    <AccordionTrigger>"A"</AccordionTrigger>
                    <AccordionContent>"First"</AccordionContent>
                </AccordionItem>
                <AccordionItem value={"b"}>
                    <AccordionTrigger>"B"</AccordionTrigger>
                    <AccordionContent>"Second"</AccordionContent>
                </AccordionItem>
            </Accordion>
        }
    });
    let (accordion, all) = state.borrow().clone().unwrap();
    let [a, b] = ["A", "B"].map(|text| with_text(&document, "accordion-trigger", text));
    one.set(true);
    settle(&document);
    assert_disabled(&a, true);
    assert_disabled(&b, false);
    let item = slot(&document, "accordion-item");
    assert_eq!(attribute(&item, "data-disabled").as_deref(), Some(""));
    a.click().unwrap();
    assert_eq!(accordion.value(), ["b"]);
    one.set(false);
    all.set(true);
    settle(&document);
    assert_disabled(&a, true);
    assert_disabled(&b, true);
    assert_eq!(accordion.value(), ["b"], "an open section stays open");
    all.set(false);
    settle(&document);
    assert_disabled(&a, false);
    assert_eq!(attribute(&item, "data-disabled"), None);
    click(&document, &a);
    assert_eq!(accordion.value(), ["b", "a"]);
}

#[test]
fn a_collapsible_follows_disabled() {
    let state = Rc::new(RefCell::new(None));
    let kept = state.clone();
    let (document, disabled) = page(move |disabled| {
        let collapsible = CollapsibleState::new(CollapsibleOptions::default());
        *kept.borrow_mut() = Some(collapsible.clone());
        view! {
            <Collapsible state={collapsible} disabled={disabled}>
                <CollapsibleTrigger>"More"</CollapsibleTrigger>
                <CollapsibleContent>"Text"</CollapsibleContent>
            </Collapsible>
        }
    });
    let collapsible = state.borrow().clone().unwrap();
    let trigger = slot(&document, "collapsible-trigger");
    let content = slot(&document, "collapsible-content");
    disabled.set(true);
    settle(&document);
    assert!(trigger.focus().is_err());
    assert_eq!(attribute(&content, "data-disabled").as_deref(), Some(""));
    click(&document, &trigger);
    assert!(!collapsible.is_open());
    disabled.set(false);
    settle(&document);
    assert_eq!(attribute(&content, "data-disabled"), None);
    click(&document, &trigger);
    assert!(collapsible.is_open());
}

#[test]
fn a_command_menus_items_and_input_follow_disabled() {
    let chosen = Rc::new(RefCell::new(Vec::new()));
    let record = chosen.clone();
    let (document, disabled) = page(move |disabled| {
        let on_select: Rc<dyn Fn(&str)> =
            Rc::new(move |value: &str| record.borrow_mut().push(value.to_owned()));
        let other = on_select.clone();
        view! {
            <Command>
                <CommandInput placeholder={"Search"} disabled={disabled} />
                <CommandList>
                    <CommandItem value={"calendar"} disabled={disabled} on_select={on_select}>"Calendar"</CommandItem>
                    <CommandItem value={"mail"} on_select={other}>"Mail"</CommandItem>
                </CommandList>
            </Command>
        }
    });
    let input = slot(&document, "command-input");
    let [calendar, mail] =
        ["Calendar", "Mail"].map(|text| with_text(&document, "command-item", text));
    let active = |item: &Element| attribute(item, "data-selected").as_deref() == Some("true");
    assert!(active(&calendar), "the first item");
    disabled.set(true);
    settle(&document);
    assert!(input.focus().is_err());
    assert_eq!(input.computed_style().unwrap().opacity, 0.5);
    assert_eq!(calendar.computed_style().unwrap().opacity, 0.5);
    assert_eq!(
        attribute(&calendar, "aria-disabled").as_deref(),
        Some("true")
    );
    assert!(active(&mail) && !active(&calendar), "the next one instead");
    calendar.click().unwrap();
    assert!(chosen.borrow().is_empty());
    disabled.set(false);
    settle(&document);
    assert_eq!(attribute(&calendar, "aria-disabled"), None);
    click(&document, &calendar);
    assert_eq!(*chosen.borrow(), ["calendar"]);
    input.focus().unwrap();
    press(&document, Key::ArrowDown);
    press(&document, Key::Enter);
    assert_eq!(*chosen.borrow(), ["calendar", "mail"]);
}

#[test]
fn a_combobox_and_its_items_follow_disabled() {
    let kept = Rc::new(RefCell::new(None));
    let given = kept.clone();
    let (document, disabled) = page(move |disabled| {
        let state = ComboboxState::new(ComboboxOptions {
            popover: PopoverOptions::default(),
            ..ComboboxOptions::default()
        });
        let item = create_signal(false);
        *given.borrow_mut() = Some((state.clone(), item));
        view! {
            <Combobox state={state} disabled={disabled}>
                <ComboboxTrigger placeholder={"Pick"} />
                <ComboboxContent>
                    <Command>
                        <CommandList>
                            <ComboboxItem value={"astro"} label={"Astro"} disabled={item} />
                        </CommandList>
                    </Command>
                </ComboboxContent>
            </Combobox>
        }
    });
    let (state, item) = kept.borrow().clone().unwrap();
    let trigger = slot(&document, "popover-trigger");
    click(&document, &trigger);
    assert!(state.is_open());
    item.set(true);
    settle(&document);
    slot(&document, "command-item").click().unwrap();
    assert_eq!(state.value(), "");
    disabled.set(true);
    settle(&document);
    assert!(!state.is_open(), "an open list closes");
    assert_disabled(&trigger, true);
    click(&document, &trigger);
    assert!(!state.is_open());
    disabled.set(false);
    item.set(false);
    settle(&document);
    click(&document, &trigger);
    assert!(state.is_open());
    slot(&document, "command-item").click().unwrap();
    assert_eq!(state.value(), "astro");
}

#[test]
fn a_navigation_menus_trigger_follows_disabled() {
    let (document, disabled) = page(|disabled| {
        view! {
            <NavigationMenu>
                <NavigationMenuList>
                    <NavigationMenuItem>
                        <NavigationMenuTrigger disabled={disabled}>"Docs"</NavigationMenuTrigger>
                        <NavigationMenuContent>
                            <NavigationMenuLink href="#a">"Start"</NavigationMenuLink>
                        </NavigationMenuContent>
                    </NavigationMenuItem>
                </NavigationMenuList>
            </NavigationMenu>
        }
    });
    let trigger = slot(&document, "navigation-menu-trigger");
    let open = || attribute(&trigger, "aria-expanded").as_deref() == Some("true");
    disabled.set(true);
    settle(&document);
    assert_disabled(&trigger, true);
    click(&document, &trigger);
    assert!(!open());
    disabled.set(false);
    settle(&document);
    click(&document, &trigger);
    assert!(open());
}

#[test]
fn an_open_select_closes_when_it_is_disabled() {
    let kept = Rc::new(RefCell::new(None));
    let given = kept.clone();
    let (document, disabled) = page(move |disabled| {
        let state = SelectState::new(SelectOptions {
            default_value: Some("light".to_owned()),
            ..SelectOptions::default()
        });
        *given.borrow_mut() = Some(state.clone());
        view! {
            <Select state={state} disabled={disabled}>
                <SelectTrigger><SelectValue placeholder={"Theme"} /></SelectTrigger>
                <SelectContent>
                    <SelectItem value={"light"}>"Light"</SelectItem>
                    <SelectItem value={"dark"}>"Dark"</SelectItem>
                </SelectContent>
            </Select>
        }
    });
    let state = kept.borrow().clone().unwrap();
    let trigger = slot(&document, "select-trigger");
    let listbox = || {
        find(&document.body(), &|element| {
            attribute(element, "role").as_deref() == Some("listbox")
        })
    };
    click(&document, &trigger);
    assert!(state.is_open());
    let dark = with_text(&document, "select-item", "Dark");
    disabled.set(true);
    assert!(!state.is_open());
    // The list is still fading out: it takes neither a click nor a key.
    document.update_all().unwrap();
    dark.click().unwrap();
    assert!(document.focused_element().unwrap().is_none());
    settle(&document);
    assert!(listbox().is_none());
    assert_eq!(state.value().as_deref(), Some("light"));
    assert_eq!(
        document.body().computed_style().unwrap().pointer_events(),
        &PointerEvents::Auto,
        "the page takes the pointer again"
    );
    disabled.set(false);
    settle(&document);
    click(&document, &trigger);
    assert!(listbox().is_some());
}

/// `peer-disabled:cursor-not-allowed peer-disabled:opacity-50` on the label:
/// shadcn's checkbox and switch are its `peer`, its radio is not.
#[test]
fn a_label_after_a_disabled_checkbox_or_switch_is_dimmed() {
    let (document, disabled) = page(|disabled| {
        view! {
            <div>
                <div>
                    <Checkbox state={CheckboxState::new(Default::default())} disabled={disabled} id="a" />
                    <Label html_for="a">"Checkbox"</Label>
                </div>
                <div>
                    <Switch state={SwitchState::new(Default::default())} disabled={disabled} id="b" />
                    <Label html_for="b">"Switch"</Label>
                </div>
                <RadioGroup state={RadioGroupState::new(Default::default())}>
                    <div>
                        <RadioGroupItem value={"c"} disabled={disabled} id="c" />
                        <Label html_for="c">"Radio"</Label>
                    </div>
                </RadioGroup>
            </div>
        }
    });
    let looks = || {
        ["Checkbox", "Switch", "Radio"].map(|text| {
            let label = with_text(&document, "label", text);
            (
                label.computed_style().unwrap().opacity,
                label.computed_cursor().unwrap() == div::typed_style::Cursor::NotAllowed,
            )
        })
    };
    assert_eq!(looks(), [(1.0, false); 3]);
    disabled.set(true);
    settle(&document);
    assert_eq!(looks(), [(0.5, true), (0.5, true), (1.0, false)]);
    disabled.set(false);
    settle(&document);
    assert_eq!(looks(), [(1.0, false); 3]);
}

#[test]
fn a_button_with_an_href_is_a_link_with_the_same_look() {
    let pressed = Rc::new(RefCell::new(0));
    let count = pressed.clone();
    let (document, disabled) = page(move |disabled| {
        let count = move |_: &Event| *count.borrow_mut() += 1;
        view! {
            <div on:click={count}>
                <Button variant={ButtonVariant::Outline} id="button">"Docs"</Button>
                <Button variant={ButtonVariant::Outline} href="/docs" id="link" disabled={disabled}>"Docs"</Button>
                <Button variant={ButtonVariant::Link} href="/docs" id="text">"Docs"</Button>
            </div>
        }
    });
    let by_id = |id: &str| document.element_by_id(id).unwrap().unwrap();
    let (button, link, text) = (by_id("button"), by_id("link"), by_id("text"));
    assert_eq!(link.local_name().unwrap().as_deref(), Some("a"));
    assert_eq!(attribute(&link, "href").as_deref(), Some("/docs"));
    assert_eq!(attribute(&link, "data-slot").as_deref(), Some("button"));
    assert_eq!(attribute(&link, "type"), None);
    let look = |element: &Element| {
        let rect = element.bounding_rect().unwrap().unwrap();
        let style = element.computed_style().unwrap();
        (
            (rect.width, rect.height),
            style.color,
            style.background_color,
            style.border_top_left_radius,
            style.box_shadow.clone(),
            *style.text_decoration_line(),
        )
    };
    assert_eq!(look(&link), look(&button));
    let rect = text.bounding_rect().unwrap().unwrap();
    let plain = *button.computed_style().unwrap().text_decoration_line();
    let line = |element: &Element| *element.computed_style().unwrap().text_decoration_line();
    assert_eq!(line(&text), plain);
    document
        .dispatch_mouse_event(
            MouseEventType::Move,
            rect.x + 5.0,
            rect.y + 5.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    settle(&document);
    assert_ne!(line(&text), plain, "hover:underline");

    link.focus().unwrap();
    press(&document, Key::Enter);
    assert_eq!(*pressed.borrow(), 1, "Enter follows a link");
    disabled.set(true);
    settle(&document);
    assert_disabled(&link, true);
    assert_eq!(attribute(&link, "href"), None);
    assert_eq!(attribute(&link, "aria-disabled").as_deref(), Some("true"));
    click(&document, &link);
    assert_eq!(*pressed.borrow(), 2, "the click falls through to the box");
    disabled.set(false);
    settle(&document);
    assert_disabled(&link, false);
    assert_eq!(attribute(&link, "href").as_deref(), Some("/docs"));
    assert_eq!(attribute(&link, "aria-disabled"), None);
}
