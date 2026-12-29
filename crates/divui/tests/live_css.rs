//! A changed CSS file in the running app, as `div dev` tells it: every
//! document gets the new rules and keeps its state. What the rules then do is
//! CSS Cascade 5, section 6, for their order, and CSS Animations 1, section 3,
//! for an animation that goes on.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use div::__live_css::{change, Outcome};
use div::prelude::*;
use div::{stylesheet, StylePreset, StyleSheet};

stylesheet!(page, "tests/live_css/page.css");
stylesheet!(order, "tests/live_css/order.css");
stylesheet!(mistake, "tests/live_css/mistake.css");
stylesheet!(base, "tests/live_css/base.css");
stylesheet!(font, "tests/live_css/font.css");
stylesheet!(never_used, "tests/live_css/never_used.css");
stylesheet!(shared, "tests/live_css/shared.css");
stylesheet!(shared_too, "tests/live_css/shared.css");

fn file(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    folder.join("tests/live_css").join(name)
}

fn save(name: &str, text: &str) -> Outcome {
    change(&[(file(name), text.to_owned())])
}

fn document() -> Document {
    Document::new(200, 200).unwrap()
}

fn child(document: &Document, parent: &Element, class: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    element.set_class(class).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn width(element: &Element) -> f32 {
    element.computed_style().unwrap().width.value()
}

#[test]
fn every_document_gets_the_new_rules_and_keeps_its_state() {
    let documents = [document(), document()];
    let mut lists = Vec::new();
    for document in &documents {
        document.adopt_stylesheet(&page::SHEET).unwrap();
        let list = child(document, &document.body(), "list");
        child(document, &list, "item");
        let mover = child(document, &document.body(), "mover");
        document.begin_frame(0.0).unwrap();
        list.scroll_to(0.0, 120.0).unwrap();
        document.begin_frame(250.0).unwrap();
        assert_eq!(width(&mover), 25.0);
        lists.push((list, mover));
    }

    let text = std::fs::read_to_string(file("page.css")).unwrap();
    let changed = text.replace("rgb(1, 1, 1)", "rgb(255, 0, 0)");
    assert_ne!(changed, text);
    assert_eq!(save("page.css", &changed), Outcome::Shown);

    let red = Color::from_rgba8(255, 0, 0, 255);
    for (document, (list, mover)) in documents.iter().zip(&lists) {
        assert_eq!(list.computed_style().unwrap().background_color, red);
        assert_eq!(list.scroll_top().unwrap(), 120.0);
        // The animation goes on; one that started again would be at 25px.
        document.begin_frame(500.0).unwrap();
        assert_eq!(width(mover), 50.0);
        assert_eq!(list.scroll_top().unwrap(), 120.0);
    }

    // A window that opens now has them from its start.
    let later = document();
    later.adopt_stylesheet(&page::SHEET).unwrap();
    let list = child(&later, &later.body(), "list");
    assert_eq!(list.computed_style().unwrap().background_color, red);
}

#[test]
fn a_sheet_keeps_its_place_and_its_id() {
    let document = document();
    let id = document.adopt_stylesheet(&order::SHEET).unwrap();
    let later = StyleSheet::parse(".b { width: 20px }").unwrap();
    document.adopt_stylesheet(&later).unwrap();
    let a = child(&document, &document.body(), "a");
    let b = child(&document, &document.body(), "b");

    assert_eq!(save("order.css", ".a, .b { width: 30px }"), Outcome::Shown);
    assert_eq!((width(&a), width(&b)), (30.0, 20.0));

    document.remove_stylesheet(id).unwrap();
    assert!(width(&a) != 30.0);
    // Nothing uses the sheet now, but a view may adopt it again.
    assert_eq!(save("order.css", ".a { width: 40px }"), Outcome::Shown);
    assert!(width(&a) != 40.0);
    document.adopt_stylesheet(&order::SHEET).unwrap();
    assert_eq!(width(&a), 40.0);
}

#[test]
fn a_mistake_is_named_as_in_a_build_and_the_old_rules_stay() {
    let document = document();
    document.adopt_stylesheet(&mistake::SHEET).unwrap();
    let a = child(&document, &document.body(), "a");

    let Outcome::Kept(mistakes) = save("mistake.css", ".a {\n  width: 30px;\n  colr: red;\n}\n")
    else {
        panic!("a mistake was accepted");
    };
    assert_eq!(mistakes.len(), 1, "{mistakes:?}");
    assert!(
        mistakes[0].starts_with("tests/live_css/mistake.css, line 3, column 3: "),
        "{mistakes:?}"
    );
    assert!(mistakes[0].contains("colr"), "{mistakes:?}");
    assert_eq!(width(&a), 10.0);

    assert_eq!(save("mistake.css", ".a { width: 30px }"), Outcome::Shown);
    assert_eq!(width(&a), 30.0);
}

#[test]
fn a_base_sheet_of_the_preset_changes_too() {
    static BASE: [&LazyLock<StyleSheet>; 1] = [&base::SHEET];
    let document = document();
    let preset = StylePreset::BROWSER.with_base(&BASE);
    document.set_style_preset(preset).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::parse(".b { width: 20px }").unwrap())
        .unwrap();
    let both = child(&document, &document.body(), "a b");
    let a = child(&document, &document.body(), "a");

    assert_eq!(save("base.css", ".a { width: 30px }"), Outcome::Shown);
    assert_eq!((width(&a), width(&both)), (30.0, 20.0));
    assert_eq!(document.style_preset(), preset);
}

#[test]
fn a_font_file_of_the_sheet_stays_and_a_missing_one_is_a_mistake() {
    let document = document();
    document.adopt_stylesheet(&font::SHEET).unwrap();
    let a = child(&document, &document.body(), "a");
    a.set_text("AAAA").unwrap();
    a.set_display(Display::InlineBlock).unwrap();
    let advance = || a.bounding_rect().unwrap().unwrap().width;
    // The font's `hmtx` table gives an A 0.6 of the font size.
    assert_eq!(advance(), 48.0);

    let text = std::fs::read_to_string(file("font.css")).unwrap();
    let larger = text.replace("20px", "40px");
    assert_eq!(save("font.css", &larger), Outcome::Shown);
    assert_eq!(advance(), 96.0);
    let other = larger.replace("font: 40px Boxes", "font: 40px sans-serif");
    assert_eq!(save("font.css", &other), Outcome::Shown);
    assert_ne!(advance(), 96.0);
    assert_eq!(save("font.css", &larger), Outcome::Shown);
    assert_eq!(advance(), 96.0);

    let missing = larger.replace("variabletest_box", "no_such_font");
    let Outcome::Kept(mistakes) = save("font.css", &missing) else {
        panic!("a missing font was accepted");
    };
    assert!(mistakes[0].contains("there is no file"), "{mistakes:?}");
    assert_eq!(advance(), 96.0);
}

#[test]
fn a_file_the_app_does_not_use_as_a_sheet_needs_a_build() {
    assert_eq!(save("never_used.css", ".a {}"), Outcome::Build);
    let document = document();
    // A copy is the app's own: what it did with it is not known here.
    document
        .adopt_stylesheet(&never_used::SHEET.clone())
        .unwrap();
    assert_eq!(save("never_used.css", ".a {}"), Outcome::Build);
    assert_eq!(save("no_such_file.css", ".a {}"), Outcome::Build);
}

#[test]
fn a_second_sheet_of_the_same_file_has_the_new_rules_when_it_is_first_used() {
    let first = document();
    first.adopt_stylesheet(&shared::SHEET).unwrap();
    assert_eq!(save("shared.css", ".a { width: 30px }"), Outcome::Shown);

    let later = document();
    later.adopt_stylesheet(&shared_too::SHEET).unwrap();
    let a = child(&later, &later.body(), "a");
    assert_eq!(width(&a), 30.0);

    let Outcome::Kept(mistakes) = save("shared.css", ".a { colr: red }") else {
        panic!("a mistake was accepted");
    };
    assert_eq!(mistakes.len(), 1, "{mistakes:?}");
}
