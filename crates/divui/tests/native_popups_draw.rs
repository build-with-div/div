//! What native controls draw and do beyond the captured events: lists and
//! pickers over the page, chosen files, and the arrows of number fields.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{Element, Key, LogicalSize, Modifiers, MouseButton, Point, StylePreset};
use serde_json::Value;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

fn app(width: f64, height: f64) -> TestApp {
    let app = TestApp::new(LogicalSize::new(width, height)).style_preset(StylePreset::BROWSER);
    app.document()
        .body()
        .set_attribute("style", "margin: 0")
        .unwrap();
    app
}

fn element(app: &TestApp, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(app.document(), tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    app.document().body().append_child(&element).unwrap();
    element
}

fn frame(app: &mut TestApp) {
    app.advance_frame(16.0);
    app.advance_frame(16.0);
}

/// The colour at a point of a rendered page.
fn color_at(app: &TestApp, x: usize, y: usize) -> [u8; 3] {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let at = y * bitmap.stride() + x * 4;
    [
        bitmap.pixels()[at],
        bitmap.pixels()[at + 1],
        bitmap.pixels()[at + 2],
    ]
}

#[test]
fn a_select_draws_its_list_over_the_page_and_takes_the_pointer() {
    let mut app = app(300.0, 200.0);
    let select = element(
        &app,
        "select",
        &[(
            "style",
            "position: absolute; left: 10px; top: 10px; width: 100px; height: 20px; margin: 0",
        )],
    );
    for name in ["Apple", "Banana", "Cherry"] {
        let option = Element::create(app.document(), "option").unwrap();
        option.set_text(name).unwrap();
        select.append_child(&option).unwrap();
    }
    let below = element(
        &app,
        "div",
        &[(
            "style",
            "position: absolute; left: 0; top: 30px; width: 300px; height: 170px; background: #00ff00",
        )],
    );
    let heard = Rc::new(RefCell::new(Vec::new()));
    for name in ["mousedown", "click", "change"] {
        for (who, target) in [("page", &below), ("select", &select)] {
            let heard = heard.clone();
            target
                .on(name, move |_| heard.borrow_mut().push((who, name)))
                .unwrap();
        }
    }
    frame(&mut app);
    assert_eq!(color_at(&app, 60, 40), [0, 255, 0]);
    app.click(&select);
    frame(&mut app);
    assert!(app.document().has_open_popup() && select.is_picker_open().unwrap());
    // The chosen option is marked right under the select.
    assert_eq!(color_at(&app, 100, 40), [0, 0x75, 0xff]);
    assert_eq!(
        color_at(&app, 200, 40),
        [0, 255, 0],
        "the page beside the list"
    );
    heard.borrow_mut().clear();
    // The second option: a press and release over the page's green box.
    let banana = Point::new(60.0, 60.0);
    app.pointer_down(banana, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(banana, MouseButton::Main, Modifiers::NONE);
    frame(&mut app);
    assert_eq!(select.control_value().unwrap().as_deref(), Some("Banana"));
    assert_eq!(*heard.borrow(), [("select", "change"), ("select", "click")]);
    assert_eq!(color_at(&app, 60, 40), [0, 255, 0], "the list is gone");
}

/// The list has the theme's ground and `Highlight`, which lets a fifth of the
/// ground show, and follows a theme that goes off while it is open.
#[test]
fn a_list_follows_a_contrast_theme() {
    let mut app = app(300.0, 200.0);
    let select = element(
        &app,
        "select",
        &[(
            "style",
            "position: absolute; left: 10px; top: 10px; width: 100px; height: 20px; margin: 0",
        )],
    );
    for name in ["Apple", "Banana", "Cherry"] {
        let option = Element::create(app.document(), "option").unwrap();
        option.set_text(name).unwrap();
        select.append_child(&option).unwrap();
    }
    let theme = Some(div::ForcedColors {
        canvas: [0, 0, 40],
        highlight: [255, 255, 0],
        ..div::ForcedColors::DARK
    });
    app.document().set_forced_colors(theme).unwrap();
    frame(&mut app);
    app.click(&select);
    frame(&mut app);
    // The chosen option, and the ground beside the next one's name.
    let colors = |app: &TestApp| [color_at(app, 100, 40), color_at(app, 100, 60)];
    assert_eq!(colors(&app), [[204, 204, 8], [0, 0, 40]]);
    app.document().set_forced_colors(None).unwrap();
    frame(&mut app);
    assert_eq!(colors(&app), [[0, 0x75, 0xff], [255, 255, 255]]);
}

#[test]
fn a_closed_select_navigates_from_no_selection() {
    let app = app(300.0, 200.0);
    let select = element(&app, "select", &[]);
    for (index, name) in ["apple", "apricot", "banana", "cherry", "blueberry", "date"]
        .into_iter()
        .enumerate()
    {
        let option = Element::create(app.document(), "option").unwrap();
        option.set_text(name).unwrap();
        if index == 2 {
            option.set_attribute("disabled", "").unwrap();
        }
        select.append_child(&option).unwrap();
    }
    select.focus().unwrap();

    // Pinned Chrome 147: clear the selection before pressing each key.
    for (key, code, expected) in [
        ("ArrowUp", 38, None),
        ("ArrowLeft", 37, None),
        ("PageUp", 33, None),
        ("Home", 36, Some(0)),
        ("ArrowDown", 40, Some(0)),
        ("ArrowRight", 39, Some(0)),
        ("PageDown", 34, Some(3)),
        ("End", 35, Some(5)),
    ] {
        select.set_control_value("not an option").unwrap();
        assert_eq!(select.selected_index().unwrap(), None);
        for kind in [div::KeyEventType::Down, div::KeyEventType::Up] {
            app.document()
                .dispatch_key_input(kind, code, Some(key), None, Modifiers::NONE)
                .unwrap();
        }
        assert_eq!(select.selected_index().unwrap(), expected, "{key}");
        assert!(!app.document().has_open_popup(), "{key}");
    }
}

#[test]
fn a_file_field_asks_the_chooser_and_tells_the_page() {
    let mut app = app(400.0, 100.0);
    let field = element(
        &app,
        "input",
        &[
            ("type", "file"),
            ("accept", ".PNG, image/jpeg"),
            ("multiple", ""),
        ],
    );
    let heard = Rc::new(RefCell::new(Vec::new()));
    for name in ["input", "change", "cancel"] {
        let heard = heard.clone();
        field
            .on(name, move |_| heard.borrow_mut().push(name))
            .unwrap();
    }
    let files = vec![PathBuf::from("/a/one.png"), PathBuf::from("/a/two.png")];
    let answer = Rc::new(RefCell::new(Some(files.clone())));
    let given = answer.clone();
    app.document().set_file_chooser(move |request| {
        assert_eq!(request.accept(), [".png", "image/jpeg"]);
        assert!(request.multiple());
        match given.borrow_mut().take() {
            Some(files) => request.choose(files).unwrap(),
            None => request.cancel().unwrap(),
        }
    });
    frame(&mut app);
    app.click(&field);
    assert_eq!(*heard.borrow(), ["input", "change"]);
    assert_eq!(field.files().unwrap(), files);
    // HTML's form entries: a file each, by its name where only text goes.
    let form = element(&app, "form", &[]);
    field.set_attribute("name", "f").unwrap();
    form.append_child(&field).unwrap();
    let data = form.form_data(None).unwrap();
    assert_eq!(
        data.get_all("f").collect::<Vec<_>>(),
        ["one.png", "two.png"]
    );
    assert_eq!(data.files("f").collect::<Vec<_>>(), files);
    // HTML: a file input's value names its first file under `C:\fakepath\`.
    assert_eq!(
        field.control_value().unwrap().as_deref(),
        Some("C:\\fakepath\\one.png")
    );
    field.focus().unwrap();
    heard.borrow_mut().clear();
    app.press(Key::Space);
    assert_eq!(*heard.borrow(), ["cancel"]);
    assert_eq!(field.files().unwrap().len(), 2);
    field.set_control_value("").unwrap();
    assert!(field.files().unwrap().is_empty());
}

/// Cases of `spins-linux.json` where Div differs, and why. Of
/// `spins-macos.json` only the date fields do.
const GAPS: &[(&str, &str)] = &[
    (
        "_date",
        "Chromium cuts the text of a narrow date field before its button",
    ),
    ("font_4", "arrows that don't fit into their button"),
    ("font_5", "arrows that don't fit into their button"),
    ("font_6", "arrows that don't fit into their button"),
    (
        "large_press",
        "Chromium leaves out one row of a large pressed arrow",
    ),
];

/// `spins-linux.json`, on a Mac `spins-macos.json`: the arrows of a number
/// field, pixel for pixel. The `font_*` cases are about the height of a line
/// in the system's fonts, which Windows has no recording of.
#[test]
fn number_fields_draw_the_arrows_chromium_draws() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/native-popups-v1/spins-linux.json"
    ))
    .unwrap();
    let on_a_mac: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/native-popups-v1/spins-macos.json"
    ))
    .unwrap();
    let mouse = cfg!(target_os = "macos");
    let fixture = if mouse { on_a_mac } else { fixture };
    let mut problems = Vec::new();
    for (name, case) in fixture["cases"].as_object().unwrap() {
        if cfg!(windows) && name.starts_with("font_") {
            continue;
        }
        let mut app = app(400.0, 300.0);
        // Unlike the UA defaults capture, the Linux capture does not
        // advertise a mouse. It injects pointer moves to exercise the arrows.
        // The Mac of the other capture has one.
        app.document().set_mouse_available(mouse).unwrap();
        let style = format!(
            "position: absolute; margin: 0; outline: 0; {}",
            case["style"].as_str().unwrap()
        );
        let extra = case["attributes"].as_str().unwrap();
        let kind = extra.split('\'').nth(1).unwrap_or("number");
        let mut attributes = vec![("type", kind), ("value", "3"), ("style", &style)];
        if !extra.is_empty() && extra != "autofocus" && kind == "number" {
            attributes.push((extra, ""));
        }
        let field = element(&app, "input", &attributes);
        // `autofocus` had not taken effect yet in Linux's picture.
        if extra == "autofocus" && mouse {
            field.focus().unwrap();
        }
        frame(&mut app);
        if let Some(at) = case["pointer"].as_array() {
            let at = Point::new(at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
            app.pointer_move(at, Modifiers::NONE);
            if case["pressed"] != false {
                app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
            }
            if case["pressed"] == "leave" {
                app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
                app.pointer_move(Point::new(300.0, 200.0), Modifiers::NONE);
            }
        }
        frame(&mut app);
        let clip: Vec<usize> = case["clip"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap() as usize)
            .collect();
        let bitmap = app.document().render_to_bitmap().unwrap();
        let mut different = Vec::new();
        for (row, expected) in case["rows"].as_array().unwrap().iter().enumerate() {
            let start = (clip[1] + row) * bitmap.stride() + clip[0] * 4;
            // Two digits a pixel in a gray picture, six in a coloured one.
            let channels = expected.as_str().unwrap().len() / 2 / clip[2];
            let actual: String = (0..clip[2] * channels)
                .map(|at| start + at / channels * 4 + at % channels)
                .map(|at| format!("{:02x}", bitmap.pixels()[at]))
                .collect();
            let expected = expected.as_str().unwrap();
            if kind == "search" {
                // The crop includes seven columns of the cross. Compare its
                // silhouette pixel by pixel. Chrome uses a blue gradient and
                // Div uses grey, so measure contrast against white in red,
                // the darkest channel of both. Keep every other byte exact.
                let end = 7 * channels * 2;
                let (mark, edge) = actual.split_at(end);
                let (reference, border) = expected.split_at(end);
                let silhouette = |s: &str| {
                    (0..end)
                        .step_by(2 * channels)
                        .map(|at| u8::from_str_radix(&s[at..at + 2], 16).unwrap() < 0xb0)
                        .collect::<Vec<_>>()
                };
                assert_eq!(silhouette(mark), silhouette(reference), "{name} row {row}");
                assert_eq!(edge, border, "{name} row {row}");
            }
            if actual != expected {
                different.push(format!("{} {}\n    {}", clip[1] + row, expected, actual));
            }
        }
        if kind == "search" {
            // All four recordings have the same remaining artwork gap:
            // the blue gradient differs from the monochrome cross on
            // the nine rows of the icon. A change needs review.
            assert_eq!(different.len(), 9, "{name}: {different:?}");
            continue;
        }
        let known = GAPS
            .iter()
            .any(|(gap, _)| !mouse && name == gap || gap.starts_with('_') && name.contains(gap));
        if different.is_empty() == known {
            let count = different.len();
            different.truncate(3);
            problems.push(format!(
                "{name}: {count} rows\n  {}",
                different.join("\n  ")
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} cases differ:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[cfg(feature = "menu")]
#[test]
fn a_context_menu_opens_at_the_pointer_and_runs_what_is_chosen() {
    use div::menu::{Menu, MenuItem};
    let mut app = app(400.0, 300.0);
    let row = element(&app, "div", &[("style", "width: 400px; height: 300px")]);
    let ran = Rc::new(RefCell::new(Vec::new()));
    let runs = ran.clone();
    row.set_context_menu(move || {
        let item = |label: &str, name: &'static str| {
            let runs = runs.clone();
            MenuItem::new(label).on_select(move || runs.borrow_mut().push(name))
        };
        Menu::new()
            .item(item("&Open", "open"))
            .separator()
            .item(item("&Gone", "gone").enabled(false))
            .submenu("&More", |menu| {
                menu.item(item("&First", "first"))
                    .item(item("&Second", "second"))
            })
    })
    .unwrap();
    frame(&mut app);
    let press = |app: &mut TestApp| {
        let at = Point::new(100.0, 100.0);
        app.pointer_down(at, MouseButton::Secondary, Modifiers::NONE);
        app.pointer_up(at, MouseButton::Secondary, Modifiers::NONE);
        frame(app);
    };
    press(&mut app);
    assert!(app.document().has_open_popup());
    // The first entry is under the menu's edge and padding.
    let open = Point::new(130.0, 115.0);
    app.pointer_move(open, Modifiers::NONE);
    frame(&mut app);
    assert_eq!(color_at(&app, 105, 108), [0, 0x75, 0xff]);
    app.pointer_down(open, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(open, MouseButton::Main, Modifiers::NONE);
    assert_eq!(*ran.borrow(), ["open"]);
    assert!(!app.document().has_open_popup());
    // Down, down skips what is disabled; right opens the submenu.
    press(&mut app);
    for key in [
        Key::ArrowDown,
        Key::ArrowDown,
        Key::ArrowRight,
        Key::ArrowDown,
        Key::Enter,
    ] {
        app.press(key);
    }
    assert_eq!(*ran.borrow(), ["open", "second"]);
    // Letters are mnemonics, and Escape goes back one level at a time.
    press(&mut app);
    app.press(Key::Char('m'));
    app.press(Key::Escape);
    assert!(app.document().has_open_popup());
    app.press(Key::Escape);
    assert!(!app.document().has_open_popup());
    assert_eq!(ran.borrow().len(), 2);
}

/// A page with a dark scheme has popups with colours of their own. In a theme
/// their lines and what can't be chosen have the theme's all the same.
#[cfg(feature = "menu")]
#[test]
fn a_menu_of_a_dark_page_follows_a_contrast_theme() {
    use div::menu::{Menu, MenuItem};
    let mut app = app(400.0, 300.0);
    let root = app.document().document_element();
    root.set_attribute("style", "color-scheme: dark").unwrap();
    frame(&mut app);
    let menu = Menu::new()
        .item(MenuItem::new("Open"))
        .separator()
        .item(MenuItem::new("\u{2588}\u{2588}").enabled(false));
    // Edge 1, padding 4, an entry of 24, and the separator 4 below it.
    let line = |app: &TestApp| color_at(app, 150, 50 + 1 + 4 + 24 + 4);
    app.document().show_menu(&menu, 50.0, 50.0).unwrap();
    frame(&mut app);
    assert_eq!(line(&app), [0x5c; 3]);
    let theme = div::ForcedColors {
        canvas_text: [255, 0, 255],
        ..div::ForcedColors::DARK
    };
    app.document().set_forced_colors(Some(theme)).unwrap();
    frame(&mut app);
    assert_eq!(line(&app), [255, 0, 255]);
    // The disabled entry is green, the theme's `GrayText`, and nothing else is.
    let bitmap = app.document().render_to_bitmap().unwrap();
    let green = |pixel: &&[u8]| pixel[..3] == [0, 255, 0];
    assert!(bitmap.pixels().chunks(4).filter(green).count() > 50);
}

div::stylesheet!(glass {
    #pop::backdrop { background: none; backdrop-filter: invert(1) }
});

/// Filter Effects 2, `backdrop-filter`: what is behind the box is filtered,
/// also behind the box under a popover.
#[test]
fn backdrop_filters_draw_on_boxes_and_backdrops() {
    let mut app = app(200.0, 100.0);
    app.document().adopt_stylesheet(&glass::SHEET).unwrap();
    let green =
        "position: absolute; left: 0; top: 0; width: 200px; height: 100px; background: #00ff00";
    element(&app, "div", &[("style", green)]);
    let pane = "position: absolute; left: 10px; top: 10px; width: 40px; height: 40px; backdrop-filter: invert(1)";
    element(&app, "div", &[("style", pane)]);
    let popover = element(&app, "div", &[("popover", ""), ("id", "pop")]);
    frame(&mut app);
    assert_eq!(color_at(&app, 30, 30), [255, 0, 255]);
    assert_eq!(color_at(&app, 80, 30), [0, 255, 0]);
    popover.show_popover(None).unwrap();
    frame(&mut app);
    assert_eq!(color_at(&app, 5, 95), [255, 0, 255]);
    assert_eq!(color_at(&app, 30, 30), [0, 255, 0]);
}

div::stylesheet!(frosted {
    #pop::backdrop { background: none; backdrop-filter: blur(8px) }
});

/// Asserts that a row of the window repeats every 40 pixels, away from the
/// sides.
fn assert_repeats(app: &TestApp, y: usize) {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let at = |x: usize| {
        let at = y * bitmap.stride() + x * 4;
        &bitmap.pixels()[at..at + 4]
    };
    for x in 40..1000 {
        let same = at(x)
            .iter()
            .zip(at(x + 40))
            .all(|(a, b)| a.abs_diff(*b) <= 1);
        assert!(same, "row {y}: {:?} at {x}, then {:?}", at(x), at(x + 40));
    }
}

/// Filter Effects 2, `backdrop-filter`: a blur takes in all that is behind
/// the box. What is behind these repeats every 40 pixels across, so the blur
/// does too, over the whole width of a window.
#[test]
fn a_blurred_backdrop_has_no_seams_across_a_wide_window() {
    let mut app = app(1100.0, 700.0);
    app.document().adopt_stylesheet(&frosted::SHEET).unwrap();
    let stripes = "position: absolute; left: 0; top: 0; width: 1100px; height: 700px; background: linear-gradient(90deg, #143cc8 50%, #ffffff 50%) 0 0 / 40px 40px";
    element(&app, "div", &[("style", stripes)]);
    let header = "position: fixed; left: 0; top: 0; width: 1100px; height: 60px; background: #ffffff80; backdrop-filter: blur(12px)";
    element(&app, "div", &[("style", header)]);
    let popover = element(&app, "div", &[("popover", ""), ("id", "pop")]);
    frame(&mut app);
    assert_repeats(&app, 30);
    popover.show_popover(None).unwrap();
    frame(&mut app);
    assert_repeats(&app, 100);
    assert_repeats(&app, 600);
}

/// The same over content that has scrolled: the page's own, under a fixed
/// header, and a panel's, under a sticky one.
#[test]
fn a_blurred_header_has_no_seams_over_scrolled_content() {
    let mut app = app(1100.0, 700.0);
    let stripes = "height: 3000px; background: linear-gradient(90deg, #143cc8 50%, #ffffff 50%) 0 0 / 40px 40px";
    let glass = "height: 60px; background: #ffffff80; backdrop-filter: blur(12px)";
    element(&app, "div", &[("style", stripes)]);
    let fixed = format!("position: fixed; left: 0; top: 0; width: 100%; {glass}");
    element(&app, "div", &[("style", &fixed)]);
    let panel =
        "position: fixed; left: 0; top: 200px; width: 1080px; height: 400px; overflow: auto";
    let panel = element(&app, "div", &[("style", panel)]);
    let content = element(&app, "div", &[("style", stripes)]);
    let sticky = format!("position: sticky; top: 0; {glass}");
    let sticky = element(&app, "div", &[("style", &sticky)]);
    content.append_child(&sticky).unwrap();
    panel.append_child(&content).unwrap();
    frame(&mut app);
    app.document()
        .document_element()
        .scroll_to(0.0, 137.0)
        .unwrap();
    panel.scroll_to(0.0, 331.0).unwrap();
    frame(&mut app);
    // The headers are there: the stripes are blurred under them only.
    let (blue, blurred) = (
        [20, 60, 200],
        [color_at(&app, 50, 30), color_at(&app, 50, 230)],
    );
    assert_eq!(color_at(&app, 50, 150), blue);
    assert_eq!(color_at(&app, 50, 330), blue);
    assert_ne!(blurred[0], [138, 158, 228]);
    assert_eq!(blurred[0], blurred[1]);
    for y in [5, 30, 55, 205, 230, 255] {
        assert_repeats(&app, y);
    }
}
