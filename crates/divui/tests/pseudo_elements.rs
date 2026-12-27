//! `::before`, `::after` and the other pseudo-elements of style rules, and
//! images `url()` names, through the public API.

use div::typed_style::Color;
use div::{stylesheet, Document, Element};

stylesheet!(boxes {
    #row { display: flex; width: 200px; height: 20px }
    #row::before { content: ""; width: 30px }
    #row:after { content: ""; width: 50px }
    #row.off::before { content: none }
    #item { flex: 1 }
    #item:hover::before { content: ""; display: block; height: 7px }
    input::placeholder { font-style: italic }
    input.warm::placeholder { color: rgb(200, 0, 0) }
});

stylesheet!(texts {
    span, b { display: inline-block; font-weight: 400 }
    .label::before { content: attr(data-label) ": " }
    .quote::before { content: open-quote }
    .quote::after { content: close-quote }
    body { counter-reset: chapter }
    h1, h2 { font-size: 20px }
    h1 { counter-increment: chapter; counter-reset: section }
    h1 span::before { content: counter(chapter) " " }
    h2 { counter-increment: section }
    h2 span::before { content: counter(chapter) "." counter(section) " " }
    ol { counter-reset: item }
    li { counter-increment: item }
    li span::before { content: counters(item, ".") " " }
});

fn document() -> Document {
    Document::new(400, 300).unwrap()
}

/// `parent`'s new last child, with attributes written as `name=value`.
fn child_of(
    document: &Document,
    parent: &Element,
    tag: &str,
    attributes: &[(&str, &str)],
) -> Element {
    let element = Element::create(document, tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, *value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn width(element: &Element) -> f32 {
    element.bounding_rect().unwrap().unwrap().width
}

fn left(element: &Element) -> f32 {
    element.bounding_rect().unwrap().unwrap().x
}

#[test]
fn boxes_before_and_after_take_part_in_layout() {
    let document = document();
    document.adopt_stylesheet(&boxes::SHEET).unwrap();
    let child = |parent: &Element, tag: &str, attributes: &[(&str, &str)]| {
        child_of(&document, parent, tag, attributes)
    };
    let row = child(&document.body(), "div", &[("id", "row")]);
    let item = child(&row, "div", &[("id", "item")]);
    assert_eq!(width(&item), 120.0);
    assert_eq!(left(&item) - left(&row), 30.0);

    // The boxes are no children, and stay at the ends of the element.
    let more = child(&row, "div", &[("style", "width: 20px")]);
    assert_eq!(width(&item), 100.0);
    assert_eq!(left(&more) - left(&row), 130.0);

    // A box goes and comes with the rules that match.
    row.set_attribute("class", "off").unwrap();
    assert_eq!(width(&item), 130.0);
    row.set_attribute("class", "").unwrap();
    assert_eq!(width(&item), 100.0);

    // A press on one is a press on the element.
    let y = row.bounding_rect().unwrap().unwrap().y + 5.0;
    let hit = document.hit_test(left(&row) + 5.0, y).unwrap().unwrap();
    let id = ("id".to_owned(), "row".to_owned());
    assert!(hit.attributes().unwrap().contains(&id));

    item.remove().unwrap();
    more.remove().unwrap();
    let last = child(&row, "div", &[("style", "width: 5px")]);
    assert_eq!(left(&last) - left(&row), 30.0);
}

/// The text a rule generates is as wide as the same text written out. The
/// numbers are those of the examples in CSS Lists 3, section 4.
#[test]
fn content_has_strings_attributes_quotes_and_counters() {
    let document = document();
    document.adopt_stylesheet(&texts::SHEET).unwrap();
    let child = |parent: &Element, tag: &str, attributes: &[(&str, &str)]| {
        child_of(&document, parent, tag, attributes)
    };
    let body = document.body();
    let mut cases: Vec<(Element, &str)> = Vec::new();
    let label = child(&body, "span", &[("class", "label"), ("data-label", "Name")]);
    cases.push((label.clone(), "Name: "));
    // `::before` and `::after` are two boxes, so the written quotes are too.
    let quote = child(&body, "span", &[("class", "quote")]);
    let quotes = child(&body, "b", &[]);
    for mark in ["\u{201c}", "\u{201d}"] {
        child(&quotes, "u", &[]).set_text(mark).unwrap();
    }
    assert!(width(&quote) > 0.0);
    assert_eq!(width(&quote), width(&quotes));
    let mut title = |tag: &str, text: &'static str| {
        let title = child(&body, tag, &[]);
        cases.push((child(&title, "span", &[]), text));
    };
    title("h1", "1 ");
    title("h2", "1.1 ");
    title("h2", "1.2 ");
    title("h1", "2 ");
    title("h2", "2.1 ");
    let outer = child(&body, "ol", &[]);
    let first = child(&outer, "li", &[]);
    cases.push((child(&first, "span", &[]), "1 "));
    let second = child(&outer, "li", &[]);
    cases.push((child(&second, "span", &[]), "2 "));
    let inner = child(&second, "ol", &[]);
    let nested = child(&inner, "li", &[]);
    cases.push((child(&nested, "span", &[]), "2.1 "));

    for (element, text) in &cases {
        let written = child(&element.parent().unwrap().unwrap(), "b", &[]);
        written.set_text(text).unwrap();
        assert!(width(element) > 0.0, "{text:?}");
        assert_eq!(width(element), width(&written), "{text:?}");
    }
    let written = child(&body, "b", &[]);
    written.set_text("Name: ").unwrap();
    assert_eq!(width(&label), width(&written));
    label.set_attribute("data-label", "A longer name").unwrap();
    written.set_text("A longer name: ").unwrap();
    assert_eq!(width(&label), width(&written));
}

#[test]
fn a_placeholder_takes_the_rules_for_it() {
    let document = document();
    document.adopt_stylesheet(&boxes::SHEET).unwrap();
    let child = |parent: &Element, tag: &str, attributes: &[(&str, &str)]| {
        child_of(&document, parent, tag, attributes)
    };
    let field = child(&document.body(), "input", &[("placeholder", "Name")]);
    let style = |field: &Element| {
        let style = field.computed_style().unwrap();
        let style = style.placeholder_style.as_deref().unwrap().clone();
        (style.color, style.font_style)
    };
    // The user agent's grey stays until a rule sets another colour.
    assert_eq!(style(&field).0, Color::from_rgba8(117, 117, 117, 255));
    assert_ne!(style(&field).1, field.computed_style().unwrap().font_style);
    field.set_attribute("class", "warm").unwrap();
    assert_eq!(style(&field).0, Color::from_rgba8(200, 0, 0, 255));
}
