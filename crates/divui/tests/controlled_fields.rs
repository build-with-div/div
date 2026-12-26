//! Fields that a view binds with `prop:value` to the state their own `input`
//! events write, while the user types.
//!
//! What a field shows and its value can differ: "1." and "+1" are the number
//! 1, "-" is no number yet, spaces around an email address are not part of
//! it, and a date without its month is no date. The HTML Standard's `value`
//! setter moves the caret only for a value that differs from the old one, and
//! "too short" and "too long" ask who changed the value last; a value the
//! field already has is therefore not written again.

#![cfg(feature = "testing")]

use div::prelude::*;
use div::{KeyEventType, Modifiers, StylePreset};

fn mounted<V: IntoView>(view: impl FnOnce() -> V) -> (HeadlessApp, Element) {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    app.document()
        .set_style_preset(StylePreset::BROWSER)
        .unwrap();
    app.mount(view).unwrap();
    let first = app.document().body().first_child().unwrap().unwrap();
    (app, first)
}

fn value(field: &Element) -> String {
    field.control_value().unwrap().unwrap()
}

/// What the target of an `input` event holds.
fn typed(event: &Event) -> String {
    value(&event.target().unwrap())
}

fn enter(app: &HeadlessApp, text: &str) {
    for character in text.chars() {
        app.document()
            .dispatch_text_input(&character.to_string())
            .unwrap();
    }
}

fn press(app: &HeadlessApp, code: i32, name: &str, text: Option<&str>) {
    for (event, text) in [(KeyEventType::Down, text), (KeyEventType::Up, None)] {
        app.document()
            .dispatch_key_input(event, code, Some(name), text, Modifiers::NONE)
            .unwrap();
    }
}

fn digits(app: &HeadlessApp, text: &str) {
    for digit in text.chars() {
        press(
            app,
            digit as i32,
            &digit.to_string(),
            Some(&digit.to_string()),
        );
    }
}

/// A field of `kind` bound to a text signal that starts with `start`.
fn text_field(kind: &'static str, start: &str) -> (HeadlessApp, Element, Signal<String>) {
    let state = create_signal(start.to_owned());
    let (app, field) = mounted(|| {
        view! {
            <input
                type={kind}
                prop:value={state.get()}
                on:input={move |event: &Event| state.set(typed(event))}
            />
        }
    });
    field.focus().unwrap();
    (app, field, state)
}

/// A number field bound to a signal of the number type `T`, which keeps its
/// last number while the field has none.
fn number_field<T>(start: T) -> (HeadlessApp, Element, Signal<T>)
where
    T: Copy + std::fmt::Display + std::str::FromStr + 'static,
{
    let state = create_signal(start);
    let (app, field) = mounted(|| {
        view! {
            <input
                type="number"
                prop:value={state}
                on:input={move |event: &Event| {
                    if let Ok(number) = typed(event).parse() {
                        state.set(number);
                    }
                }}
            />
        }
    });
    field.focus().unwrap();
    field.edit_text(EditCommand::SelectAll).unwrap();
    (app, field, state)
}

#[test]
fn a_number_is_typed_into_a_field_bound_to_text() {
    let numbers = [
        "1.5", "-5", "-0.25", "1.05", "1e5", "2.5e-3", ".5", "-.5", "1.e5",
    ];
    for number in numbers {
        let (app, field, state) = text_field("number", "");
        enter(&app, number);
        assert_eq!(value(&field), number);
        assert_eq!(state.get(), number);
    }
    let (app, field, state) = text_field("number", "");
    enter(&app, "+15");
    assert_eq!((value(&field), state.get()), ("15".into(), "15".into()));
}

#[test]
fn a_number_is_typed_into_a_field_bound_to_a_number() {
    for text in ["1.5", "-5", "-0.25", "1.05", "10.005", "1e5", "-.5"] {
        let (app, field, state) = number_field(7.0_f64);
        enter(&app, text);
        assert_eq!(value(&field), text);
        assert_eq!(state.get(), text.parse::<f64>().unwrap());
    }
    let (app, field, state) = number_field(7.0_f32);
    enter(&app, "0.10");
    assert_eq!((value(&field), state.get()), ("0.10".into(), 0.1));
    let (app, field, state) = number_field(7_i32);
    enter(&app, "-05");
    assert_eq!((value(&field), state.get()), ("-05".into(), -5));
}

#[test]
fn the_caret_stays_in_the_middle_of_a_field() {
    // Kind, start, caret, typed one by one, what the field holds, caret.
    let cases = [
        ("number", "25", 1, ".", "2.5", 2),
        ("number", "5", 0, "+1", "15", 2),
        ("number", "5", 0, "-1.", "-1.5", 3),
        ("email", "a@b", 0, " c", "ca@b", 2),
        ("email", "a@b", 3, " ", "a@b", 4),
        ("text", "ab", 1, " X", "a Xb", 3),
        ("search", "ab", 1, "X", "aXb", 2),
        ("url", "a:b", 2, "c", "a:cb", 3),
    ];
    for (kind, start, caret, text, held, after) in cases {
        let (app, field, state) = text_field(kind, start);
        field.set_selection(caret, caret).unwrap();
        enter(&app, text);
        assert_eq!(value(&field), held, "{kind} {start:?} {text:?}");
        assert_eq!(state.get(), held);
        let selection = field.selection().unwrap();
        assert_eq!(selection, Some((after, after)), "{kind} {start:?} {text:?}");
    }
}

#[test]
fn the_caret_stays_in_the_middle_of_a_text_area() {
    let state = create_signal("one\r\ntwo".to_owned());
    let (app, field) = mounted(|| {
        view! {
            <textarea
                prop:value={state.get()}
                on:input={move |event: &Event| state.set(typed(event))}
            />
        }
    });
    field.focus().unwrap();
    field.set_selection(1, 1).unwrap();
    enter(&app, "X");
    app.document().dispatch_text_input("\n").unwrap();
    assert_eq!(state.get(), "oX\nne\ntwo");
    assert_eq!(field.selection().unwrap(), Some((3, 3)));
}

/// The state of a whole form in one signal: every event of one field writes
/// the values of all of them.
#[test]
fn typing_in_one_field_leaves_an_unfinished_one_alone() {
    #[derive(Clone, Default)]
    struct Order {
        amount: String,
        day: String,
        name: String,
    }
    let order = create_signal(Order {
        day: "2026-12-25".into(),
        ..Order::default()
    });
    let (app, form) = mounted(|| {
        view! {
            <div>
                <input
                    type="number"
                    prop:value={order.get().amount}
                    on:input={move |event: &Event| {
                        let text = typed(event);
                        order.update(|order| order.amount = text);
                    }}
                />
                <input
                    type="date"
                    prop:value={order.get().day}
                    on:input={move |event: &Event| {
                        let text = typed(event);
                        order.update(|order| order.day = text);
                    }}
                />
                <input
                    prop:value={order.get().name}
                    on:input={move |event: &Event| {
                        let text = typed(event);
                        order.update(|order| order.name = text);
                    }}
                />
            </div>
        }
    });
    let amount = form.first_child().unwrap().unwrap();
    let day = amount.next_sibling().unwrap().unwrap();
    let name = day.next_sibling().unwrap().unwrap();
    amount.focus().unwrap();
    enter(&app, "-");
    day.focus().unwrap();
    press(&app, 8, "Backspace", None);
    name.focus().unwrap();
    enter(&app, "Ada");
    assert_eq!(value(&name), "Ada");
    let (parts, _) = app.document().date_field_parts(&day).unwrap();
    assert_eq!(parts, ["mm", "/", "25", "/", "2026"]);
    amount.focus().unwrap();
    amount.set_selection(1, 1).unwrap();
    enter(&app, "5");
    let order = order.get();
    assert_eq!((order.amount.as_str(), order.day.as_str()), ("-5", ""));
}

#[test]
fn a_date_is_typed_into_a_bound_field() {
    let (app, field, state) = text_field("date", "2026-12-25");
    // Without its month the date is no date; the day and the year stay.
    press(&app, 8, "Backspace", None);
    assert_eq!(state.get(), "");
    let (parts, edited) = app.document().date_field_parts(&field).unwrap();
    assert_eq!((parts[2].as_str(), parts[4].as_str()), ("25", "2026"));
    assert_eq!(edited, Some(0));
    digits(&app, "11");
    assert_eq!(state.get(), "2026-11-25");
    // Each digit of a year makes a date of its own.
    press(&app, 39, "ArrowRight", None);
    digits(&app, "2031");
    assert_eq!(state.get(), "2031-11-25");
    assert_eq!(value(&field), "2031-11-25");
}

/// A time type prints its seconds, which the field's own value leaves out.
#[test]
fn a_time_is_typed_into_a_field_bound_to_another_spelling() {
    let state = create_signal("05:45:00".to_owned());
    let (app, field) = mounted(|| {
        view! {
            <input
                type="time"
                prop:value={state.get()}
                on:input={move |event: &Event| {
                    let time = typed(event);
                    if !time.is_empty() {
                        state.set(format!("{}:00", &time[..5]));
                    }
                }}
            />
        }
    });
    field.focus().unwrap();
    digits(&app, "1145");
    assert_eq!(state.get(), "11:45:00");
    let (parts, _) = app.document().date_field_parts(&field).unwrap();
    assert_eq!((parts[0].as_str(), parts[2].as_str()), ("11", "45"));
}

#[test]
fn a_value_that_differs_is_written() {
    let (app, field, state) = text_field("number", "1");
    field.set_selection(1, 1).unwrap();
    enter(&app, ".");
    state.set("2".into());
    assert_eq!(value(&field), "2");
    // The point went with the old text.
    enter(&app, "5");
    assert_eq!(value(&field), "25");
    // The program's own spelling of the same number is a text of its own.
    state.set("25.00".into());
    assert_eq!(value(&field), "25.00");
    state.set(String::new());
    assert_eq!(value(&field), "");

    // A format for the finished number goes in when the edit is committed.
    let price = create_signal("1".to_owned());
    let (app, field) = mounted(|| {
        view! {
            <input
                type="number"
                prop:value={price.get()}
                on:change={move |event: &Event| {
                    let number: f64 = typed(event).parse().unwrap();
                    price.set(format!("{number:.2}"));
                }}
            />
        }
    });
    field.focus().unwrap();
    field.set_selection(1, 1).unwrap();
    enter(&app, ".5");
    field.blur().unwrap();
    assert_eq!(value(&field), "1.50");
}

#[test]
fn a_program_that_sets_the_value_itself_replaces_the_text() {
    // As recorded for a date field: "" empties one that is partly filled in.
    let (app, field, _) = text_field("date", "2026-12-25");
    press(&app, 8, "Backspace", None);
    field.set_control_value("").unwrap();
    let (parts, _) = app.document().date_field_parts(&field).unwrap();
    assert_eq!(parts, ["mm", "/", "dd", "/", "yyyy"]);
}

#[test]
fn a_bound_field_still_knows_that_the_user_changed_it() {
    let state = create_signal(String::new());
    let (app, field) = mounted(|| {
        view! {
            <input
                minlength="3"
                prop:value={state.get()}
                on:input={move |event: &Event| state.set(typed(event))}
            />
        }
    });
    field.focus().unwrap();
    enter(&app, "ab");
    assert!(field.validity().unwrap().too_short);
    // A value of the program's is never too short.
    state.set("x".into());
    assert!(!field.validity().unwrap().too_short);
}

#[test]
fn a_bound_value_parts_from_the_attribute_even_where_they_agree() {
    let state = create_signal("a".to_owned());
    let (_app, field) = mounted(|| view! { <input value="a" prop:value={state} /> });
    field.set_attribute("value", "b").unwrap();
    assert_eq!(value(&field), "a");
}

/// The ways to empty a field whose text is no number yet, which has the value
/// "" already.
#[test]
fn an_unfinished_number_is_emptied_by_a_program_or_a_reset() {
    let state = create_signal(String::new());
    let (app, form) = mounted(|| {
        view! {
            <form>
                <input
                    type="number"
                    prop:value={state.get()}
                    on:input={move |event: &Event| state.set(typed(event))}
                />
            </form>
        }
    });
    let field = form.first_child().unwrap().unwrap();
    field.focus().unwrap();
    let caret = || field.selection().unwrap().unwrap().1;
    enter(&app, "-");
    state.set(String::new());
    assert_eq!(caret(), 1);
    field.set_control_value("").unwrap();
    assert_eq!(caret(), 0);
    enter(&app, "-");
    assert_eq!(caret(), 1);
    form.reset().unwrap();
    assert_eq!(caret(), 0);
    enter(&app, "5");
    assert_eq!((value(&field), state.get()), ("5".into(), "5".into()));
}
