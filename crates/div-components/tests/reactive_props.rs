//! `disabled` and `invalid` that follow a signal: the attribute, the look,
//! focus, clicks and the form's data change with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;
use div::typed_style::PointerEvents;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{
    CheckboxOptions, CheckboxState, Key, RadioGroupOptions, RadioGroupState, SelectOptions,
    SelectState, SliderOptions, SliderState, SwitchOptions, SwitchState, TabsOptions, TabsState,
    ToggleOptions, ToggleState,
};
use div_components::*;

fn settle(document: &Document) {
    document.update_all().unwrap();
    // Every transition of shadcn's takes 150 ms.
    document.advance_time_by(150.0).unwrap();
    document.update_all().unwrap();
}

/// A document with `build`'s view, in a scope that lives as long as the test.
fn page(build: impl FnOnce() -> ViewNode) -> Document {
    let document = Document::new(800, 600).unwrap();
    with_document(&document, || {
        create_scope(|| {
            let view = build();
            mount_view(&document.body(), view);
        });
    });
    settle(&document);
    document
}

fn by_slot(document: &Document, slot: &str) -> Element {
    fn walk(root: &Element, slot: &str) -> Option<Element> {
        if root.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
            return Some(root.clone());
        }
        let mut child = root.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = walk(&node, slot) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }
    walk(&document.body(), slot).unwrap_or_else(|| panic!("no {slot}"))
}

fn click(document: &Document, element: &Element) {
    let rect = element.bounding_rect().unwrap().unwrap();
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    for (kind, button) in [
        (MouseEventType::Move, MouseButton::Main),
        (MouseEventType::Down, MouseButton::Main),
        (MouseEventType::Up, MouseButton::Main),
    ] {
        document
            .dispatch_mouse_event(kind, x, y, button, Modifiers::NONE)
            .unwrap();
    }
    settle(document);
}

fn press(document: &Document, name: &str) {
    let key = Key::from_text(name).unwrap();
    let (code, text) = (key.code(), key.text());
    for (kind, typed) in [(KeyEventType::Down, text), (KeyEventType::Up, None)] {
        document
            .dispatch_key_input(kind, code, text, typed, Modifiers::NONE)
            .unwrap();
    }
    settle(document);
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

fn opacity(element: &Element) -> f32 {
    element.computed_style().unwrap().opacity
}

/// The task's form: the button is off until the form has a name, and while it
/// saves.
#[test]
fn a_form_switches_its_button_with_a_signal() {
    let clicks = Rc::new(Cell::new(0));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let ready = Rc::new(Cell::new(None));
    let document = page(|| {
        let enabled = create_signal(false);
        ready.set(Some(enabled));
        let (clicks, sent) = (clicks.clone(), sent.clone());
        let form = FormState::new(move |data| {
            sent.borrow_mut()
                .push(data.get("name").unwrap_or_default().to_owned())
        });
        view! {
            <Form state={form}>
                <Input input_type={"text"} name="name" default_value={"Ada"} />
                <Button disabled={move || !enabled.get()}
                        on:click={move |_: &Event| clicks.set(clicks.get() + 1)}>"Save"</Button>
            </Form>
        }
    });
    let enabled = ready.get().unwrap();
    let button = by_slot(&document, "button");
    let input = by_slot(&document, "input");

    // Off: faded, out of the pointer's and Tab's way.
    assert_eq!(attribute(&button, "disabled").as_deref(), Some(""));
    assert_eq!(opacity(&button), 0.5);
    assert_eq!(
        button.computed_style().unwrap().pointer_events,
        PointerEvents::None
    );
    click(&document, &button);
    assert_eq!((clicks.get(), sent.borrow().len()), (0, 0));
    input.focus().unwrap();
    press(&document, "Tab");
    assert!(!button.has_focus().unwrap());

    enabled.set(true);
    settle(&document);
    assert_eq!(attribute(&button, "disabled"), None);
    assert_eq!(opacity(&button), 1.0);
    input.focus().unwrap();
    press(&document, "Tab");
    assert!(button.has_focus().unwrap(), "Tab reaches it");
    click(&document, &button);
    assert_eq!(
        (clicks.get(), sent.borrow().as_slice()),
        (1, &["Ada".to_owned()][..])
    );

    // Off again while it has focus: HTML's focus fixup takes the focus away
    // (`focus-fixup-v1`).
    button.focus().unwrap();
    enabled.set(false);
    settle(&document);
    assert_eq!(attribute(&button, "disabled").as_deref(), Some(""));
    assert_eq!(opacity(&button), 0.5);
    assert!(!button.has_focus().unwrap());
    press(&document, "Enter");
    click(&document, &button);
    assert_eq!((clicks.get(), sent.borrow().len()), (1, 1));
}

#[test]
fn a_bool_prop_takes_a_bool_a_signal_a_memo_and_a_closure() {
    let document = page(|| {
        let yes = create_signal(true);
        let memo = create_memo(move || yes.get());
        view! {
            <div>
                <Button disabled=true>"1"</Button>
                <Button disabled={"x".len() == 1}>"2"</Button>
                <Button disabled={yes}>"3"</Button>
                <Button disabled={memo}>"4"</Button>
                <Button disabled={move || yes.get()}>"5"</Button>
                <Button disabled={yes.get()}>"6"</Button>
                <Button disabled={BoolProp::from(true)}>"7"</Button>
                <Button>"on"</Button>
                <Button disabled=false>"on"</Button>
            </div>
        }
    });
    let mut child = by_slot(&document, "button")
        .parent()
        .unwrap()
        .unwrap()
        .first_child()
        .unwrap();
    let mut count = 0;
    while let Some(button) = child {
        let on = button.text_content().unwrap() == "on";
        assert_eq!(attribute(&button, "disabled").is_none(), on);
        count += 1;
        child = button.next_sibling().unwrap();
    }
    assert_eq!(count, 9);
}

/// Each control on a page of its own, built with `disabled` and `invalid`.
type Build = Box<dyn Fn(BoolProp, BoolProp) -> ViewNode>;

fn controls() -> Vec<(&'static str, Build)> {
    vec![
        (
            "input",
            Box::new(|disabled, invalid| {
                view! { <Input input_type={"text"} name="field" default_value={"yes"} disabled={disabled} invalid={invalid} /> }
            }),
        ),
        (
            "textarea",
            Box::new(|disabled, invalid| {
                view! { <Textarea name="field" default_value={"yes"} disabled={disabled} invalid={invalid} /> }
            }),
        ),
        (
            "checkbox",
            Box::new(|disabled, invalid| {
                let state = CheckboxState::new(CheckboxOptions {
                    default_checked: true.into(),
                    name: Some("field".into()),
                    value: "yes".into(),
                    ..CheckboxOptions::default()
                });
                view! { <Checkbox state={state} disabled={disabled} invalid={invalid} /> }
            }),
        ),
        (
            "switch",
            Box::new(|disabled, invalid| {
                let state = SwitchState::new(SwitchOptions {
                    default_checked: true,
                    name: Some("field".into()),
                    value: "yes".into(),
                    ..SwitchOptions::default()
                });
                view! { <Switch state={state} disabled={disabled} invalid={invalid} /> }
            }),
        ),
        (
            "radio-group-item",
            Box::new(|disabled, invalid| {
                let state = RadioGroupState::new(RadioGroupOptions {
                    default_value: Some("yes".into()),
                    name: Some("field".into()),
                    ..RadioGroupOptions::default()
                });
                view! {
                    <RadioGroup state={state} disabled={disabled}>
                        <RadioGroupItem value={"yes"} invalid={invalid} />
                    </RadioGroup>
                }
            }),
        ),
        (
            "select-trigger",
            Box::new(|disabled, invalid| {
                let state = SelectState::new(SelectOptions {
                    default_value: Some("yes".into()),
                    name: Some("field".into()),
                    ..SelectOptions::default()
                });
                view! {
                    <Select state={state} disabled={disabled}>
                        <SelectTrigger invalid={invalid}><SelectValue /></SelectTrigger>
                    </Select>
                }
            }),
        ),
    ]
}

/// What a control's `disabled` changes: its attributes, its look, whether Tab
/// reaches it, and whether its value is sent.
#[test]
fn every_form_control_follows_disabled() {
    for (slot, build) in controls() {
        let signal = Rc::new(Cell::new(None));
        let document = page(|| {
            let disabled = create_signal(false);
            signal.set(Some(disabled));
            view! { <form>{build(disabled.into(), false.into())}</form> }
        });
        let disabled = signal.get().unwrap();
        let control = by_slot(&document, slot);
        let form = document.body().first_child().unwrap().unwrap();
        for off in [false, true, false, true] {
            disabled.set(off);
            settle(&document);
            assert_eq!(
                attribute(&control, "disabled").is_some(),
                off,
                "{slot}: disabled"
            );
            assert_eq!(
                opacity(&control),
                if off { 0.5 } else { 1.0 },
                "{slot}: opacity"
            );
            document.body().focus().ok();
            control.blur().unwrap();
            press(&document, "Tab");
            assert_eq!(control.has_focus().unwrap(), !off, "{slot}: focus");
            let data = form.form_data(None).unwrap();
            assert_eq!(
                data.get("field"),
                (!off).then_some("yes"),
                "{slot}: the form's data"
            );
        }
    }
}

#[test]
fn every_form_control_follows_invalid() {
    for (slot, build) in controls() {
        let signal = Rc::new(Cell::new(None));
        let document = page(|| {
            let invalid = create_signal(false);
            signal.set(Some(invalid));
            build(false.into(), invalid.into())
        });
        let invalid = signal.get().unwrap();
        let control = by_slot(&document, slot);
        for on in [false, true, false] {
            invalid.set(on);
            settle(&document);
            assert_eq!(
                attribute(&control, "aria-invalid").as_deref(),
                on.then_some("true"),
                "{slot}"
            );
        }
    }
}

/// A click on a control that a signal has disabled does nothing.
#[test]
fn clicks_follow_disabled() {
    let parts = Rc::new(RefCell::new(None));
    let document = page(|| {
        let disabled = create_signal(false);
        let checkbox = CheckboxState::new(CheckboxOptions::default());
        let switch = SwitchState::new(SwitchOptions::default());
        let radio = RadioGroupState::new(RadioGroupOptions::default());
        let toggle = ToggleState::new(ToggleOptions::default());
        let select = SelectState::new(SelectOptions::default());
        *parts.borrow_mut() = Some((
            disabled,
            checkbox.clone(),
            switch.clone(),
            radio.clone(),
            toggle.clone(),
            select.clone(),
        ));
        view! {
            <div>
                <Checkbox state={checkbox} disabled={disabled} />
                <Switch state={switch} disabled={disabled} />
                <RadioGroup state={radio}>
                    <RadioGroupItem value={"a"} disabled={disabled} />
                </RadioGroup>
                <Toggle state={toggle} disabled={disabled}>"B"</Toggle>
                <Select state={select} disabled={disabled}>
                    <SelectTrigger><SelectValue placeholder="Pick" /></SelectTrigger>
                </Select>
            </div>
        }
    });
    let (disabled, checkbox, switch, radio, toggle, select) = parts.borrow().clone().unwrap();
    let state = || {
        (
            checkbox.checked().name(),
            switch.is_checked(),
            radio.value(),
            toggle.is_pressed(),
            select.is_open(),
        )
    };
    let slots = [
        "checkbox",
        "switch",
        "radio-group-item",
        "toggle",
        "select-trigger",
    ];
    let before = state();
    disabled.set(true);
    settle(&document);
    for slot in slots {
        click(&document, &by_slot(&document, slot));
    }
    assert_eq!(state(), before);
    disabled.set(false);
    settle(&document);
    for slot in slots {
        click(&document, &by_slot(&document, slot));
    }
    assert_eq!(state(), ("checked", true, Some("a".into()), true, true));
}

/// Arrow keys skip an item that a signal has disabled, and reach it again.
#[test]
fn arrow_keys_follow_disabled() {
    let parts = Rc::new(RefCell::new(None));
    let document = page(|| {
        let disabled = create_signal(false);
        let radio = RadioGroupState::new(RadioGroupOptions {
            default_value: Some("a".into()),
            ..RadioGroupOptions::default()
        });
        let tabs = TabsState::new(TabsOptions {
            default_value: Some("a".to_owned()),
            ..TabsOptions::default()
        });
        *parts.borrow_mut() = Some((disabled, radio.clone(), tabs.clone()));
        view! {
            <div>
                <RadioGroup state={radio}>
                    <RadioGroupItem value={"a"} id="a" />
                    <RadioGroupItem value={"b"} disabled={disabled} />
                    <RadioGroupItem value={"c"} />
                </RadioGroup>
                <Tabs state={tabs}>
                    <TabsList>
                        <TabsTrigger value={"a"}>"A"</TabsTrigger>
                        <TabsTrigger value={"b"} disabled={disabled}>"B"</TabsTrigger>
                        <TabsTrigger value={"c"}>"C"</TabsTrigger>
                    </TabsList>
                </Tabs>
            </div>
        }
    });
    let (disabled, radio, tabs) = parts.borrow().clone().unwrap();
    for (off, next) in [(true, "c"), (false, "b"), (true, "c")] {
        disabled.set(off);
        radio.select("a");
        tabs.select("a");
        settle(&document);
        by_slot(&document, "radio-group-item").focus().unwrap();
        press(&document, "ArrowDown");
        assert_eq!(radio.value().as_deref(), Some(next));
        by_slot(&document, "tabs-trigger").focus().unwrap();
        press(&document, "ArrowRight");
        assert_eq!(tabs.value(), next);
    }
}

#[test]
fn a_slider_follows_disabled() {
    let parts = Rc::new(RefCell::new(None));
    let document = page(|| {
        let disabled = create_signal(true);
        let slider = SliderState::new(SliderOptions {
            default_value: vec![50.0],
            ..SliderOptions::default()
        });
        *parts.borrow_mut() = Some((disabled, slider.clone()));
        view! { <Slider state={slider} labels={vec!["Volume".to_owned()]} disabled={disabled} /> }
    });
    let (disabled, slider) = parts.borrow().clone().unwrap();
    let thumb = by_slot(&document, "slider-thumb");
    press(&document, "Tab");
    assert!(!thumb.has_focus().unwrap());
    assert_eq!(opacity(&by_slot(&document, "slider")), 0.5);
    disabled.set(false);
    settle(&document);
    assert_eq!(opacity(&by_slot(&document, "slider")), 1.0);
    press(&document, "Tab");
    assert!(thumb.has_focus().unwrap());
    press(&document, "ArrowRight");
    assert_eq!(slider.value(), [51.0]);
    disabled.set(true);
    settle(&document);
    assert_eq!(attribute(&thumb, "aria-disabled").as_deref(), Some("true"));
    click(&document, &by_slot(&document, "slider-track"));
    assert_eq!(slider.value(), [51.0]);
}

/// A component's `disabled` ends with the component, not with the state it
/// shows.
#[test]
fn a_removed_component_stops_disabling_its_state() {
    let parts = Rc::new(RefCell::new(None));
    let _document = page(|| {
        let shown = create_signal(true);
        let state = CheckboxState::new(CheckboxOptions::default());
        *parts.borrow_mut() = Some((shown, state.clone()));
        Show(
            move || shown.get(),
            || view! { <span>"none"</span> },
            move || view! { <Checkbox state={state.clone()} disabled=true /> },
        )
    });
    let (shown, state) = parts.borrow().clone().unwrap();
    assert!(state.disabled());
    shown.set(false);
    assert!(!state.disabled());
}

/// A disabled field disables its control and fades its label; a disabled
/// fieldset does what it does to native controls.
#[test]
fn a_field_and_a_fieldset_disable_what_is_in_them() {
    let parts = Rc::new(RefCell::new(None));
    let document = page(|| {
        let disabled = create_signal(false);
        let inside = CheckboxState::new(CheckboxOptions::default());
        *parts.borrow_mut() = Some((disabled, inside.clone()));
        view! {
            <div>
                <Field name="email" disabled={disabled}>
                    <FieldLabel>"Email"</FieldLabel>
                    <Input input_type={"email"} />
                </Field>
                <fieldset disabled="">
                    {view! { <Checkbox state={inside} /> }}
                </fieldset>
            </div>
        }
    });
    let (disabled, inside) = parts.borrow().clone().unwrap();
    let (label, input) = (
        by_slot(&document, "field-label"),
        by_slot(&document, "input"),
    );
    for off in [false, true, false] {
        disabled.set(off);
        settle(&document);
        assert_eq!(attribute(&input, "disabled").is_some(), off);
        assert_eq!(opacity(&label), if off { 0.5 } else { 1.0 });
    }
    let checkbox = by_slot(&document, "checkbox");
    assert_eq!(opacity(&checkbox), 0.5);
    click(&document, &checkbox);
    assert_eq!(inside.checked().name(), "unchecked");
}
