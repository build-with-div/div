//! Attributes, classes, styles, refs and listener options in `view!`.
//!
//! What a boolean, an enumerated and a text attribute mean is the HTML
//! Standard's ("Boolean attributes", "Keywords and enumerated attributes")
//! and WAI-ARIA's; that a control's live value and checkedness part from the
//! attributes once the user or a program has set them is its "dirty value
//! flag" and "dirty checkedness flag".

use div::prelude::*;
use div::typed_style::{Color, Length, LengthValue, Visibility};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn mounted<V: IntoView>(view: impl FnOnce() -> V) -> (HeadlessApp, Element) {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    app.mount(view).unwrap();
    let first = app.document().body().first_child().unwrap().unwrap();
    (app, first)
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    element.get_attribute(name).unwrap()
}

#[test]
fn each_kind_of_value_is_the_attribute_it_means() {
    struct Level(u8);
    impl std::fmt::Display for Level {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "level-{}", self.0)
        }
    }
    let label = String::from("Save");
    let missing: Option<&str> = None;
    let level = Level(2);
    let (_app, button) = mounted(|| {
        view! {
            <button
                disabled={false}
                autofocus={true}
                title={label}
                aria-label={label}
                id={Some("save")}
                lang={missing}
                data-level={level}
                data-next={Some(Level(3))}
                tabindex={-1}
                aria-pressed={false}
                data-open={true}
                draggable={false}
                role={format!("{label}-{}", 1 + 1)}
            />
        }
    });
    // A boolean attribute is true when present, so `false` leaves it out.
    assert_eq!(attribute(&button, "disabled"), None);
    assert!(!button.is_effectively_disabled().unwrap());
    assert_eq!(attribute(&button, "autofocus").as_deref(), Some(""));
    // One variable can be used twice, and afterwards.
    assert_eq!(attribute(&button, "title"), Some(label.clone()));
    assert_eq!(attribute(&button, "aria-label"), Some(label));
    assert_eq!(attribute(&button, "id").as_deref(), Some("save"));
    assert_eq!(attribute(&button, "lang"), None);
    assert_eq!(attribute(&button, "data-level").as_deref(), Some("level-2"));
    assert_eq!(attribute(&button, "data-next").as_deref(), Some("level-3"));
    assert_eq!(attribute(&button, "tabindex").as_deref(), Some("-1"));
    // These have the words `true` and `false` as values.
    assert_eq!(attribute(&button, "aria-pressed").as_deref(), Some("false"));
    assert_eq!(attribute(&button, "data-open").as_deref(), Some("true"));
    assert_eq!(attribute(&button, "draggable").as_deref(), Some("false"));
    assert_eq!(attribute(&button, "role").as_deref(), Some("Save-2"));
}

#[test]
fn attributes_follow_signals_memos_and_closures() {
    let count = create_signal(0_i32);
    let busy = create_signal(false);
    let hint = create_signal(None::<String>);
    let (_app, button) = mounted(|| {
        let double = create_memo(move || count.get() * 2);
        let name = move || format!("n{}", count.get());
        view! {
            <button
                disabled={count.get() > 1}
                aria-busy={busy}
                title={hint}
                data-double={double}
                name={name}
                id={move || format!("id{}", count.get())}
            />
        }
    });
    let read = |names: &[&str]| {
        names
            .iter()
            .map(|name| attribute(&button, name))
            .collect::<Vec<_>>()
    };
    let text = |text: &str| Some(text.to_owned());
    let names = [
        "disabled",
        "aria-busy",
        "title",
        "data-double",
        "name",
        "id",
    ];
    assert_eq!(
        read(&names),
        [
            None,
            text("false"),
            None,
            text("0"),
            text("n0"),
            text("id0")
        ]
    );
    count.set(2);
    busy.set(true);
    hint.set(Some("Wait".into()));
    assert_eq!(
        read(&names),
        [
            text(""),
            text("true"),
            text("Wait"),
            text("4"),
            text("n2"),
            text("id2")
        ]
    );
    count.set(0);
    hint.set(None);
    assert_eq!(read(&["disabled", "title"]), [None, None]);
}

#[test]
fn a_value_without_signals_is_read_once() {
    let reads = Rc::new(Cell::new(0));
    let counted = reads.clone();
    let other = create_signal(0);
    let (_app, _) = mounted(|| {
        view! {
            <div id={{ counted.set(counted.get() + 1); "a" }} data-other={other.get()} />
        }
    });
    other.set(1);
    assert_eq!(reads.get(), 1);
    // Its effect is gone, and with it what the closure held.
    assert_eq!(Rc::strong_count(&reads), 1);
}

/// A method of the user's own type can read a signal, whatever its name is.
#[test]
fn a_method_that_reads_a_signal_is_followed() {
    #[derive(Clone, Copy)]
    struct Cart {
        items: Signal<Vec<i32>>,
    }
    impl Cart {
        fn is_empty(&self) -> bool {
            self.items.get().is_empty()
        }
        fn len(&self) -> usize {
            self.items.get().len()
        }
        fn is_some(&self) -> bool {
            !self.is_empty()
        }
        fn is_none(&self) -> bool {
            self.is_empty()
        }
    }
    let cart = Cart {
        items: create_signal(Vec::new()),
    };
    let (_app, element) = mounted(|| {
        view! {
            <p
                class:empty={cart.is_empty()}
                data-len={cart.len()}
                data-some={cart.is_some()}
                data-none={cart.is_none()}
                style:display={if cart.is_empty() { Display::None } else { Display::Block }}
            />
        }
    });
    let read = || {
        (
            ["class", "data-len", "data-some", "data-none"].map(|name| attribute(&element, name)),
            element.computed_style().unwrap().display,
        )
    };
    let before = read();
    assert_eq!(before.0[0].as_deref(), Some("empty"));
    assert_eq!(before.1, Display::None);
    cart.items.set(vec![1]);
    let after = read();
    assert_ne!(after.0[0].as_deref(), Some("empty"));
    assert_eq!(after.1, Display::Block);
    for index in 1..4 {
        assert_ne!(before.0[index], after.0[index], "{index}");
    }
}

#[test]
fn class_sources_do_not_overwrite_each_other() {
    let active = create_signal(false);
    let size = create_signal("sm");
    let wide = true;
    let (_app, item) = mounted(|| {
        view! {
            <div
                class="item hidden"
                class={format!("size-{}", size.get())}
                class:active={active}
                class:"md:flex"={wide}
                class:hidden={active.get()}
            />
        }
    });
    assert_eq!(
        attribute(&item, "class").as_deref(),
        Some("item size-sm md:flex")
    );
    active.set(true);
    assert_eq!(
        attribute(&item, "class").as_deref(),
        Some("item size-sm active md:flex hidden")
    );
    size.set("lg");
    active.set(false);
    assert_eq!(
        attribute(&item, "class").as_deref(),
        Some("item size-lg md:flex")
    );
}

#[test]
fn a_class_takes_lists_and_options() {
    let extra = create_signal(None::<&'static str>);
    let (_app, item) = mounted(|| view! { <div class={("card", extra.get(), ["p-4", "m-2"])} /> });
    assert_eq!(attribute(&item, "class").as_deref(), Some("card p-4 m-2"));
    extra.set(Some("raised"));
    assert_eq!(
        attribute(&item, "class").as_deref(),
        Some("card raised p-4 m-2")
    );
}

#[test]
fn a_live_value_and_its_attribute_stay_apart() {
    let default = create_signal("draft".to_owned());
    let (app, input) = mounted(|| view! { <input value={default} /> });
    assert_eq!(input.control_value().unwrap().as_deref(), Some("draft"));
    default.set("second".into());
    assert_eq!(input.control_value().unwrap().as_deref(), Some("second"));
    // The user types: from now on the attribute is only the default.
    input.focus().unwrap();
    input.edit_text(EditCommand::SelectAll).unwrap();
    app.document().dispatch_text_input("mine").unwrap();
    default.set("third".into());
    assert_eq!(input.control_value().unwrap().as_deref(), Some("mine"));
}

#[test]
fn a_controlled_field_keeps_the_caret_of_the_user() {
    let text = create_signal("abcd".to_owned());
    let (app, input) = mounted(|| {
        view! {
            <input
                prop:value={text}
                on:input={move |event: &Event| {
                    let input = event.target().unwrap();
                    text.set(input.control_value().unwrap().unwrap());
                }}
            />
        }
    });
    assert_eq!(input.control_value().unwrap().as_deref(), Some("abcd"));
    input.focus().unwrap();
    input.set_selection(2, 2).unwrap();
    app.document().dispatch_text_input("X").unwrap();
    assert_eq!(text.get(), "abXcd");
    assert_eq!(input.selection().unwrap(), Some((3, 3)));
    // The program's own change shows, though the user has edited the field.
    text.set("new".into());
    assert_eq!(input.control_value().unwrap().as_deref(), Some("new"));
}

#[test]
fn live_checkedness_and_a_select_with_its_options() {
    let on = create_signal(true);
    let choice = create_signal("b".to_owned());
    let (_app, form) = mounted(|| {
        view! {
            <div>
                <input type="checkbox" prop:checked={on} prop:indeterminate={!on.get()} />
                <select prop:value={choice}>
                    <option value="a">"A"</option>
                    <option value="b">"B"</option>
                </select>
            </div>
        }
    });
    let checkbox = form.first_child().unwrap().unwrap();
    let select = checkbox.next_sibling().unwrap().unwrap();
    assert!(checkbox.is_checked().unwrap());
    assert_eq!(attribute(&checkbox, "checked"), None);
    assert_eq!(select.control_value().unwrap().as_deref(), Some("b"));
    checkbox.click().unwrap();
    assert!(!checkbox.is_checked().unwrap());
    on.set(false);
    assert!(checkbox.is_indeterminate().unwrap());
    on.set(true);
    assert!(checkbox.is_checked().unwrap());
    choice.set("a".into());
    assert_eq!(select.control_value().unwrap().as_deref(), Some("a"));
}

#[component]
fn Field(label: String) -> impl IntoView {
    view! { <label>{label}</label> }
}

#[test]
fn a_ref_names_its_element() {
    let field = create_node_ref();
    let from_component = create_node_ref();
    let seen = Rc::new(RefCell::new(None));
    let mut later = None;
    assert!(field.get().is_none());
    let (_app, root) = mounted(|| {
        let seen = seen.clone();
        view! {
            <div>
                <input ref={field} id="name" />
                <Field label="Name" ref={from_component} />
                <p ref={|element| *seen.borrow_mut() = Some(element.text_content().unwrap())}>"done"</p>
                <button on:click={move |_| field.get().unwrap().focus().unwrap()} />
            </div>
        }
    });
    let input = field.get().unwrap();
    assert_eq!(attribute(&input, "id").as_deref(), Some("name"));
    assert_eq!(
        from_component.get().unwrap().text_content().unwrap(),
        "Name"
    );
    // A closure gets the element with its children.
    assert_eq!(seen.borrow().as_deref(), Some("done"));
    for child in std::iter::successors(root.first_child().unwrap(), |last| {
        last.next_sibling().unwrap()
    }) {
        later = Some(child);
    }
    later.unwrap().click().unwrap();
    assert!(input.has_focus().unwrap());
}

#[test]
fn listener_options_come_after_the_event_name() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let write = |name: &'static str| {
        let log = log.clone();
        move |event: &Event| {
            event.prevent_default();
            log.borrow_mut()
                .push(format!("{name}:{}", event.default_prevented()));
        }
    };
    let (_app, outer) = mounted(|| {
        view! {
            <div on:click={write("bubble")} on:click:capture={write("capture")}>
                <button
                    on:click:once={write("once")}
                    on:click:passive={write("passive")}
                />
            </div>
        }
    });
    let button = outer.first_child().unwrap().unwrap();
    button.click().unwrap();
    button.click().unwrap();
    assert_eq!(
        *log.borrow(),
        [
            "capture:true",
            "once:true",
            "passive:true",
            "bubble:true",
            "capture:true",
            "passive:true",
            "bubble:true",
        ]
    );
}

/// DOM, "inner invoke": `preventDefault` does nothing in a passive listener.
#[test]
fn a_passive_listener_cannot_prevent_the_event() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (passive, plain) = (log.clone(), log.clone());
    let (_app, button) = mounted(|| {
        view! {
            <button
                on:click:passive={move |event: &Event| {
                    event.prevent_default();
                    passive.borrow_mut().push(event.default_prevented());
                }}
                on:click={move |event: &Event| {
                    event.prevent_default();
                    plain.borrow_mut().push(event.default_prevented());
                }}
            />
        }
    });
    button.click().unwrap();
    assert_eq!(*log.borrow(), [false, true]);
}

#[test]
fn styles_take_typed_values_text_and_options() {
    let width = create_signal(10);
    let tint = create_signal(None::<&'static str>);
    let gap = LengthValue::px(3.0);
    let (_app, item) = mounted(|| {
        view! {
            <div
                style:width={format!("{}px", width.get())}
                style:padding={"1px 2px"}
                style:overflow={"hidden"}
                style:background-color={tint}
                style:opacity={0.5}
                style:z-index={3}
                style:--accent={tint.get().unwrap_or("rgb(0, 128, 0)")}
                style:color="var(--accent)"
                style:min-height={gap}
            />
        }
    });
    let style = item.computed_style().unwrap();
    assert_eq!(*style.width(), Length::px(10.0));
    assert_eq!(*style.padding_left(), Length::px(2.0));
    assert_eq!(*style.overflow_x(), div::typed_style::Overflow::Hidden);
    assert_eq!(*style.opacity(), 0.5);
    assert_eq!(*style.color(), Color::from_rgba8(0, 128, 0, 255));
    assert_eq!(*style.background_color(), Color::TRANSPARENT);
    width.set(25);
    tint.set(Some("rgb(255, 0, 0)"));
    let style = item.computed_style().unwrap();
    assert_eq!(*style.width(), Length::px(25.0));
    assert_eq!(*style.color(), Color::from_rgba8(255, 0, 0, 255));
    assert_eq!(*style.background_color(), Color::from_rgba8(255, 0, 0, 255));
    tint.set(None);
    let style = item.computed_style().unwrap();
    assert_eq!(*style.background_color(), Color::TRANSPARENT);
}

/// An inset, and a property whose value is a list, take text that follows a
/// signal as every other property does.
#[test]
fn insets_and_lists_take_text_too() {
    let left = create_signal(10);
    let (_app, item) = mounted(|| {
        view! {
            <div
                style:position="absolute"
                style:left={format!("{}px", left.get())}
                style:top={LengthValue::px(4.0)}
                style:grid-template-columns={"10px 20px"}
                style:visibility={if left.get() > 20 { "hidden" } else { "visible" }}
            />
        }
    });
    let place = || {
        let style = item.computed_style().unwrap();
        (*style.left(), *style.top(), *style.visibility())
    };
    let px = Length::px;
    assert_eq!(place(), (px(10.0), px(4.0), Visibility::Visible));
    left.set(25);
    assert_eq!(place(), (px(25.0), px(4.0), Visibility::Hidden));
}

#[test]
fn a_style_block_follows_a_signal_and_bad_text_is_reported() {
    let compact = create_signal(false);
    let width = create_signal("10px".to_owned());
    let (app, item) = mounted(|| {
        view! {
            <div
                style={if compact.get() {
                    style! { padding-left: 2px }
                } else {
                    style! { padding-left: 8px; margin-left: 5px; --size: 1px }
                }}
                style:width={width}
            />
        }
    });
    let errors = Rc::new(RefCell::new(Vec::new()));
    let log = errors.clone();
    app.document()
        .on_error(move |error| log.borrow_mut().push(error.message.clone()));
    let style = item.computed_style().unwrap();
    assert_eq!(*style.padding_left(), Length::px(8.0));
    assert_eq!(*style.margin_left(), Length::px(5.0));
    assert_eq!(
        item.custom_property("--size").unwrap().as_deref(),
        Some("1px")
    );
    compact.set(true);
    let style = item.computed_style().unwrap();
    assert_eq!(*style.padding_left(), Length::px(2.0));
    assert_eq!(*style.margin_left(), Length::px(0.0));
    assert_eq!(item.custom_property("--size").unwrap(), None);
    width.set("ten".into());
    assert_eq!(*item.computed_style().unwrap().width(), Length::px(10.0));
    assert_eq!(errors.borrow().len(), 1);
    assert!(errors.borrow()[0].contains("`width: ten`"), "{errors:?}");
}

/// The examples of `site/src/content/docs/docs/concepts/elements.mdx` and
/// `events-and-state.mdx`.
#[test]
fn the_examples_in_the_docs_work() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap();
    app.mount(|| {
        let field = create_node_ref();
        let left = create_signal(2);
        let (busy, open, chosen) = (create_signal(true), create_signal(false), create_signal(1));
        let id = 1;
        view! {
            <input id="field" ref={field} placeholder="Search" />
            <button id="search" on:click=move |_| {
                if let Some(input) = field.get() { input.focus().unwrap(); }
            }>"Search"</button>
            <button
                id="row"
                disabled={busy}
                title={move || format!("{} left", left.get())}
                aria-expanded={open.get()}
                class="row" class:selected={move || chosen.get() == id}
            />
            <a href="https://div.build" on:click=|_| { let _ = div::shell::open_url("https://div.build"); }>"Website"</a>
        }
    })
    .unwrap();
    let element = |id: &str| app.document().element_by_id(id).unwrap().unwrap();
    element("search").click().unwrap();
    assert!(element("field").has_focus().unwrap());
    let row = element("row");
    let attribute = |name: &str| row.get_attribute(name).unwrap();
    assert_eq!(attribute("disabled").as_deref(), Some(""));
    assert_eq!(attribute("title").as_deref(), Some("2 left"));
    assert_eq!(attribute("aria-expanded").as_deref(), Some("false"));
    assert_eq!(attribute("class").as_deref(), Some("row selected"));
}
