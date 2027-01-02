use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::{Element, KeyEventType, MouseButton, MouseEventType};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CONTROL: Modifiers = Modifiers::CTRL;
const OPTION: Modifiers = Modifiers::ALT;
const COMMAND: Modifiers = Modifiers::META;

fn press(document: &Document, code: i32, key: &str, modifiers: Modifiers) {
    document
        .dispatch_key_event(KeyEventType::Down, code, Some(key), modifiers)
        .unwrap();
}

fn field(document: &Document, tag: &str, text: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    document.body().append_child(&element).unwrap();
    element.set_control_value(text).unwrap();
    element.focus().unwrap();
    element
}

fn value(element: &Element) -> String {
    element.control_value().unwrap().unwrap()
}

/// The `inputType` of every `input` event at `element`.
fn inputs(element: &Element) -> Rc<RefCell<Vec<&'static str>>> {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let into = heard.clone();
    element
        .on("input", move |event| {
            into.borrow_mut()
                .push(event.input_info().unwrap().input_type().as_str());
        })
        .unwrap();
    heard
}

/// Apple's list from the caret in "one two three", and the selection after it,
/// in order.
#[test]
fn a_field_has_the_keys_of_macos() {
    let document = Document::new(400, 200).unwrap();
    document.use_mac_keys().unwrap();
    let input = field(&document, "input", "one two three");
    for (from, (code, key, modifiers), to) in [
        (5, (37, "ArrowLeft", OPTION), (4, 4)),
        (5, (39, "ArrowRight", OPTION), (7, 7)),
        (5, (37, "ArrowLeft", COMMAND), (0, 0)),
        (5, (39, "ArrowRight", COMMAND), (13, 13)),
        (5, (38, "ArrowUp", COMMAND), (0, 0)),
        (5, (40, "ArrowDown", COMMAND), (13, 13)),
        (5, (37, "ArrowLeft", OPTION | SHIFT), (4, 5)),
        (5, (39, "ArrowRight", COMMAND | SHIFT), (5, 13)),
        (5, (38, "ArrowUp", COMMAND | SHIFT), (0, 5)),
        (5, (65, "a", CONTROL), (0, 0)),
        (5, (69, "e", CONTROL), (13, 13)),
        (5, (70, "f", CONTROL), (6, 6)),
        (5, (66, "b", CONTROL), (4, 4)),
        (5, (65, "a", COMMAND), (0, 13)),
        // The caret stays; the page scrolls.
        (5, (36, "Home", NONE), (5, 5)),
        (5, (35, "End", NONE), (5, 5)),
        (5, (37, "ArrowLeft", NONE), (4, 4)),
    ] {
        input.set_selection(from, from).unwrap();
        press(&document, code, key, modifiers);
        assert_eq!(input.selection().unwrap(), Some(to), "{key} {modifiers:?}");
    }
}

/// Option goes to the edges of the paragraph, not of the line that the reader
/// sees, and from an edge to the next one. With Shift it goes up or down by a
/// paragraph and stays in the column. The places are those in the text.
#[test]
fn option_moves_by_paragraphs() {
    const TEXT: &str = "one two three four five six\nseven\n\nten eleven";
    let document = Document::new(400, 300).unwrap();
    document.use_mac_keys().unwrap();
    let area = field(&document, "textarea", TEXT);
    area.set_attribute("style", "width: 90px; height: 200px")
        .unwrap();
    let at = |place: usize| (place, place);
    let up = (38, "ArrowUp");
    let down = (40, "ArrowDown");
    for (from, (code, key), modifiers, to) in [
        (at(20), up, OPTION, at(0)),
        (at(0), up, OPTION, at(0)),
        (at(4), down, OPTION, at(27)),
        (at(27), down, OPTION, at(33)),
        (at(33), down, OPTION, at(34)),
        (at(34), down, OPTION, at(45)),
        (at(45), down, OPTION, at(45)),
        (at(40), up, OPTION, at(35)),
        (at(35), up, OPTION, at(34)),
        (at(34), up, OPTION, at(28)),
        (at(30), up, OPTION | SHIFT, (22, 30)),
        (at(30), down, OPTION | SHIFT, (30, 34)),
        ((28, 30), down, OPTION | SHIFT, (28, 34)),
    ] {
        area.set_selection(from.0, from.1).unwrap();
        press(&document, code, key, modifiers);
        assert_eq!(area.selection().unwrap(), Some(to), "{from:?} {key}");
    }
    // One line is one paragraph.
    let input = field(&document, "input", "one two");
    input.set_selection(3, 3).unwrap();
    press(&document, 40, "ArrowDown", OPTION);
    assert_eq!(input.selection().unwrap(), Some((7, 7)));
}

#[test]
fn a_field_deletes_as_on_macos() {
    let document = Document::new(400, 200).unwrap();
    document.use_mac_keys().unwrap();
    let input = field(&document, "input", "");
    let heard = inputs(&input);
    for ((code, key, modifiers), left, input_type) in [
        (
            (8, "Backspace", OPTION),
            "one o three",
            "deleteWordBackward",
        ),
        ((46, "Delete", OPTION), "one tw three", "deleteWordForward"),
        (
            (8, "Backspace", COMMAND),
            "o three",
            "deleteSoftLineBackward",
        ),
        ((75, "k", CONTROL), "one tw", "deleteHardLineForward"),
        ((72, "h", CONTROL), "one to three", "deleteContentBackward"),
        ((68, "d", CONTROL), "one tw three", "deleteContentForward"),
    ] {
        input.set_control_value("one two three").unwrap();
        input.set_selection(6, 6).unwrap();
        heard.borrow_mut().clear();
        press(&document, code, key, modifiers);
        assert_eq!(value(&input), left, "{key} {modifiers:?}");
        assert_eq!(*heard.borrow(), [input_type], "{key} {modifiers:?}");
        press(&document, 90, "z", COMMAND);
        assert_eq!(value(&input), "one two three");
        press(&document, 90, "z", COMMAND | SHIFT);
        assert_eq!(value(&input), left);
    }
    // At the edge there is nothing to delete, and no `input`.
    input.set_selection(0, 0).unwrap();
    heard.borrow_mut().clear();
    press(&document, 8, "Backspace", COMMAND);
    assert!(heard.borrow().is_empty());
}

#[test]
fn control_with_a_letter_is_no_shortcut_on_macos() {
    let document = Document::new(400, 200).unwrap();
    document.use_mac_keys().unwrap();
    let input = field(&document, "input", "one");
    document.set_clipboard_text("before").unwrap();
    input.set_selection(0, 3).unwrap();
    for (code, key) in [(67, "c"), (88, "x"), (86, "v"), (90, "z"), (89, "y")] {
        press(&document, code, key, CONTROL);
    }
    assert_eq!(document.clipboard_text().unwrap(), "before");
    assert_eq!(value(&input), "one");
    press(&document, 67, "c", COMMAND);
    assert_eq!(document.clipboard_text().unwrap(), "one");
    press(&document, 86, "v", COMMAND);
    press(&document, 86, "v", COMMAND);
    assert_eq!(value(&input), "oneone");
}

/// Command with Delete takes the line that the reader sees, not the
/// paragraph.
#[test]
fn a_wrapped_line_is_deleted_alone() {
    let document = Document::new(400, 300).unwrap();
    document.use_mac_keys().unwrap();
    let text = "one two three four five six seven eight nine ten";
    let area = field(&document, "textarea", text);
    area.set_attribute("style", "width: 90px; height: 200px")
        .unwrap();
    area.set_selection(text.len(), text.len()).unwrap();
    press(&document, 37, "ArrowLeft", COMMAND);
    let (start, _) = area.selection().unwrap().unwrap();
    assert!(start > 0 && start < text.len(), "the text wraps: {start}");
    area.set_selection(text.len(), text.len()).unwrap();
    press(&document, 8, "Backspace", COMMAND);
    assert_eq!(value(&area), &text[..start]);
}

#[test]
fn an_editing_host_has_the_keys_of_macos() {
    let document = Document::new(400, 200).unwrap();
    document.use_mac_keys().unwrap();
    let host = Element::create(&document, "div").unwrap();
    host.set_attribute("contenteditable", "").unwrap();
    host.append_text_node("one two three").unwrap();
    document.body().append_child(&host).unwrap();
    host.focus().unwrap();
    let heard = inputs(&host);
    press(&document, 40, "ArrowDown", COMMAND);
    press(&document, 8, "Backspace", OPTION);
    assert_eq!(host.text_content().unwrap().trim_end(), "one two");
    press(&document, 38, "ArrowUp", COMMAND);
    press(&document, 39, "ArrowRight", OPTION);
    press(&document, 75, "k", CONTROL);
    assert_eq!(host.text_content().unwrap(), "one");
    press(&document, 90, "z", COMMAND);
    assert_eq!(host.text_content().unwrap().trim_end(), "one two");
    assert_eq!(
        *heard.borrow(),
        ["deleteWordBackward", "deleteHardLineForward", "historyUndo"]
    );
    press(&document, 39, "ArrowRight", COMMAND);
    press(&document, 8, "Backspace", COMMAND);
    assert_eq!(host.text_content().unwrap().trim(), "");
}

/// Paragraphs of an editing host are its blocks and what `<br>` ends.
#[test]
fn option_moves_by_the_paragraphs_of_an_editing_host() {
    let document = Document::new(400, 300).unwrap();
    document.use_mac_keys().unwrap();
    let host = Element::create(&document, "div").unwrap();
    host.set_attribute("contenteditable", "").unwrap();
    host.set_attribute("style", "width: 90px").unwrap();
    for text in ["one two three four five", "six"] {
        let block = Element::create(&document, "p").unwrap();
        block.append_text_node(text).unwrap();
        host.append_child(&block).unwrap();
    }
    document.body().append_child(&host).unwrap();
    host.focus().unwrap();
    let type_at_caret = |text: &str| {
        document.dispatch_text_input(text).unwrap();
        host.text_content().unwrap()
    };
    press(&document, 38, "ArrowUp", COMMAND);
    press(&document, 40, "ArrowDown", OPTION);
    assert_eq!(type_at_caret("A"), "one two three four fiveAsix");
    press(&document, 40, "ArrowDown", OPTION);
    assert_eq!(type_at_caret("B"), "one two three four fiveAsixB");
    press(&document, 38, "ArrowUp", OPTION);
    assert_eq!(type_at_caret("C"), "one two three four fiveACsixB");
    press(&document, 37, "ArrowLeft", NONE);
    press(&document, 38, "ArrowUp", OPTION);
    press(&document, 38, "ArrowUp", OPTION);
    assert_eq!(type_at_caret("D"), "Done two three four fiveACsixB");
}

#[test]
fn left_is_the_end_of_a_line_that_runs_to_the_left() {
    let press = |code, key, modifiers| meaning(code, key, modifiers, true);
    assert_eq!(
        press(37, "ArrowLeft", COMMAND | SHIFT),
        MacKey::Like(35, "End", SHIFT)
    );
    assert_eq!(press(70, "f", CONTROL), MacKey::Like(37, "ArrowLeft", NONE));
}

/// Option with a letter is a character of the keyboard layout, also where an
/// element has that access key.
#[test]
fn option_types_and_runs_no_access_key() {
    for (mac, typed, clicks) in [(true, "\u{df}", 0), (false, "", 1)] {
        let document = Document::new(400, 200).unwrap();
        if mac {
            document.use_mac_keys().unwrap();
        }
        let button = Element::create(&document, "button").unwrap();
        button.set_attribute("accesskey", "\u{df}").unwrap();
        document.body().append_child(&button).unwrap();
        let heard = Rc::new(RefCell::new(0));
        let into = heard.clone();
        button
            .on("click", move |_| *into.borrow_mut() += 1)
            .unwrap();
        let input = field(&document, "input", "");
        document
            .dispatch_native_key(
                KeyEventType::Down,
                83,
                Some("\u{df}"),
                Some("\u{df}"),
                OPTION,
                false,
                &Default::default(),
            )
            .unwrap();
        assert_eq!((value(&input).as_str(), *heard.borrow()), (typed, clicks));
    }
}

/// Control with Option runs an access key, whatever Option types; on the
/// other systems Alt alone does.
#[test]
fn control_and_option_run_an_access_key() {
    for (mac, modifiers, clicks) in [
        (true, CONTROL | OPTION, 1),
        (true, CONTROL | OPTION | SHIFT, 1),
        (true, CONTROL | OPTION | COMMAND, 0),
        (true, CONTROL, 0),
        (false, CONTROL | OPTION, 0),
    ] {
        let document = Document::new(400, 200).unwrap();
        if mac {
            document.use_mac_keys().unwrap();
        }
        let button = Element::create(&document, "button").unwrap();
        button.set_attribute("accesskey", "s").unwrap();
        document.body().append_child(&button).unwrap();
        let heard = Rc::new(RefCell::new(0));
        let into = heard.clone();
        button
            .on("click", move |_| *into.borrow_mut() += 1)
            .unwrap();
        press(&document, 83, "\u{df}", modifiers);
        assert_eq!(*heard.borrow(), clicks, "{mac} {modifiers:?}");
    }
}

/// Command with Up or Down scrolls to an end of the page where no text has
/// the caret.
#[test]
fn command_and_an_arrow_scroll_to_an_end() {
    for (mac, bottom) in [(true, 800.0), (false, 0.0)] {
        let document = Document::new(300, 200).unwrap();
        if mac {
            document.use_mac_keys().unwrap();
        }
        let long = Element::create(&document, "div").unwrap();
        long.set_attribute("style", "height: 1000px").unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0").unwrap();
        body.append_child(&long).unwrap();
        document.update_all().unwrap();
        press(&document, 40, "ArrowDown", COMMAND);
        assert_eq!(-long.client_rects().unwrap()[0].y, bottom);
        press(&document, 38, "ArrowUp", COMMAND);
        assert_eq!(long.client_rects().unwrap()[0].y, 0.0);
    }
}

/// Command adds a choice in a list box and takes it back, and with A it
/// chooses them all. Elsewhere Control does.
#[test]
fn command_adds_to_the_choice_in_a_list_box() {
    for (mac, adds) in [(true, COMMAND), (false, CONTROL)] {
        let document = Document::new(400, 300).unwrap();
        if mac {
            document.use_mac_keys().unwrap();
        }
        let list = Element::create(&document, "select").unwrap();
        list.set_attribute("multiple", "").unwrap();
        for text in ["One", "Two", "Three", "Four"] {
            let option = Element::create(&document, "option").unwrap();
            option.set_text(text).unwrap();
            list.append_child(&option).unwrap();
        }
        document.body().append_child(&list).unwrap();
        document.update_all().unwrap();
        let rect = list.client_rects().unwrap()[0];
        let click = |row: f32, modifiers| {
            let (x, y) = (rect.x + 10.0, rect.y + rect.height * (row + 0.5) / 4.0);
            for kind in [MouseEventType::Down, MouseEventType::Up] {
                document
                    .dispatch_mouse_event(kind, x, y, MouseButton::Main, modifiers)
                    .unwrap();
            }
            list.selected_indices().unwrap()
        };
        assert_eq!(click(0.0, NONE), [0]);
        assert_eq!(click(2.0, adds), [0, 2]);
        assert_eq!(click(0.0, adds), [2]);
        press(&document, 65, "a", adds);
        assert_eq!(list.selected_indices().unwrap(), [0, 1, 2, 3]);
    }
}

/// Without a window on macOS, nothing changes.
#[test]
fn other_documents_keep_their_keys() {
    let document = Document::new(400, 200).unwrap();
    let input = field(&document, "input", "one two three");
    input.set_selection(5, 5).unwrap();
    press(&document, 36, "Home", NONE);
    assert_eq!(input.selection().unwrap(), Some((0, 0)));
    press(&document, 65, "a", CONTROL);
    assert_eq!(input.selection().unwrap(), Some((0, 13)));
}
