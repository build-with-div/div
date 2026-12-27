//! `::marker { content }`, `counter(list-item)`, `@counter-style`, pictures in
//! `content` and fonts that a sheet names while the program runs, through the
//! public API.
//!
//! In Ahem every letter fills one em and a space is empty, so the ink beside a
//! list item gives the length of its marker, and an element's width the length
//! of its text. The numbers are those of CSS Lists 3 and CSS Counter Styles 3.

use div::prelude::*;
use div::typed_style::stylesheet::StyleSheet;
use div::{stylesheet, Document, Element};

const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");
const SIZE: usize = 10;
const INDENT: usize = 100;
const PICTURE: &str =
    "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='12'><rect width='30' height='12'/></svg>";

stylesheet!(styles {
    @counter-style tall { system: fixed; symbols: "xx" "xxx"; suffix: "x"; }
    @layer below { @counter-style tall { symbols: y; suffix: ""; } }
    @media (min-width: 9000px) { @counter-style tall { symbols: z; suffix: ""; } }
});

stylesheet!(markers {
    li::marker { content: counter(list-item) "xx" }
    li.off::marker { content: none }
    li.named::marker { content: attr(data-n) }
});

fn document() -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(300.0, 200.0, 1.0).unwrap(),
    )
    .unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(AHEM),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document
        .body()
        .set_attribute(
            "style",
            "margin:0;font:10px/10px Ahem;background:#fff;color:#000",
        )
        .unwrap();
    document
}

fn child_of(document: &Document, parent: &Element, tag: &str, text: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    if !text.is_empty() {
        element.set_text(text).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn list(document: &Document, count: usize) -> (Element, Vec<Element>) {
    let list = child_of(document, &document.body(), "ol", "");
    list.set_attribute("style", "margin:0;padding:0 0 0 100px")
        .unwrap();
    let items = (0..count)
        .map(|_| child_of(document, &list, "li", "x"))
        .collect();
    (list, items)
}

/// How many ems of ink are left of each row's box.
fn marker_lengths(document: &Document, rows: usize) -> Vec<usize> {
    let bitmap = document.render_to_bitmap().unwrap();
    let length = |row: usize| {
        let start = (row * SIZE + SIZE / 2) * bitmap.stride();
        let inked = (0..INDENT).filter(|x| bitmap.pixels()[start + x * 4] < 128);
        inked.count() / SIZE
    };
    (0..rows).map(length).collect()
}

fn width(element: &Element) -> f32 {
    element.bounding_rect().unwrap().unwrap().width
}

#[test]
fn a_marker_shows_its_content() {
    let document = document();
    let (list, items) = list(&document, 3);
    list.set_attribute("start", "9").unwrap();
    document.adopt_stylesheet(&markers::SHEET).unwrap();
    // "9xx", "10xx" and "11xx", without the counter style's suffix.
    assert_eq!(marker_lengths(&document, 3), [3, 4, 4]);
    items[1].set_attribute("class", "off").unwrap();
    items[2].set_attribute("class", "named").unwrap();
    items[2].set_attribute("data-n", "xxxxx").unwrap();
    assert_eq!(marker_lengths(&document, 3), [3, 0, 5]);
    items[2].set_attribute("data-n", "x").unwrap();
    items[0].set_attribute("value", "100").unwrap();
    // The `value` is for plain markers (`generated_lists_oracle.rs`).
    assert_eq!(marker_lengths(&document, 3), [3, 0, 1]);
}

#[test]
fn a_counter_style_writes_the_markers_while_its_sheet_is_there() {
    let document = document();
    let (list, _items) = list(&document, 3);
    list.set_attribute("style", "margin:0;padding:0 0 0 100px;list-style-type:tall")
        .unwrap();
    let sheet = document.adopt_stylesheet(&styles::SHEET).unwrap();
    // The rule without a layer and with matching media counts. Three is not
    // in the list, so `decimal` writes it, with this style's suffix.
    assert_eq!(marker_lengths(&document, 3), [3, 4, 2]);
    document.remove_stylesheet(sheet).unwrap();
    // "1. "
    assert_eq!(marker_lengths(&document, 3), [2, 2, 2]);
}

#[test]
fn lists_and_items_keep_the_list_item_counter() {
    let document = document();
    let (sheet, report) = StyleSheet::from_css(
        "@counter-style bars { symbols: x; }
         li { list-style: none }
         b { display: inline-block; font-weight: 400 }
         b::before { content: counters(list-item, '', bars) }",
    );
    assert!(report.is_empty(), "{report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    let (outer, items) = list(&document, 2);
    outer.set_attribute("reversed", "").unwrap();
    let first = child_of(&document, &items[0], "b", "");
    let inner = child_of(&document, &items[0], "ol", "");
    inner.set_attribute("start", "3").unwrap();
    let nested = child_of(&document, &inner, "li", "");
    let last = child_of(&document, &nested, "b", "");
    let second = child_of(&document, &items[1], "b", "");
    document.update_all().unwrap();
    // Without `start`, a reversed list counts "0" and "-1"
    // (`generated_lists_oracle.rs`). The nested list starts at 3.
    assert_eq!(width(&first), 10.0);
    assert_eq!(width(&second), 20.0);
    assert_eq!(width(&last), 40.0);
}

#[test]
fn content_shows_pictures_in_their_natural_size() {
    let document = document();
    document
        .set_resource_provider(|name| (name == "box.svg").then(|| PICTURE.as_bytes().to_vec()))
        .unwrap();
    let (sheet, report) = StyleSheet::from_css(
        "b { display: inline-block; font-weight: 400 }
         .alone::before { content: url(box.svg) }
         .between::after { content: 'x' url('box.svg') 'xx' }
         .missing::before { content: url(nothing.svg) }
         img { padding: 40px }",
    );
    assert!(report.is_empty(), "{report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    let boxed = |class: &str| {
        let element = child_of(&document, &document.body(), "b", "");
        element.set_attribute("class", class).unwrap();
        element
    };
    let alone = boxed("alone");
    let between = boxed("between");
    let missing = boxed("missing");
    document.update_all().unwrap();
    assert_eq!(width(&alone), 30.0);
    assert_eq!(width(&between), 60.0);
    assert_eq!(width(&missing), 0.0);
    // The picture goes with the rule, and comes back.
    alone.set_attribute("class", "").unwrap();
    missing.set_attribute("class", "between").unwrap();
    document.update_all().unwrap();
    assert_eq!(width(&alone), 0.0);
    assert_eq!(width(&missing), 60.0);
}

#[test]
fn a_sheet_read_at_run_time_loads_its_fonts() {
    let (sheet, report) = StyleSheet::from_css(
        "@font-face { font-family: Late; src: url(missing.ttf), url(late.ttf) }
         b { display: inline-block; font: 400 10px Late }",
    );
    assert!(report.is_empty(), "{report:?}");
    let give = |name: &str| (name == "late.ttf").then(|| AHEM.to_vec());

    let before = document();
    before.set_resource_provider(give).unwrap();
    before.adopt_stylesheet(&sheet).unwrap();
    let text = child_of(&before, &before.body(), "b", "iiii");
    before.update_all().unwrap();
    assert_eq!(width(&text), 40.0);

    // Without the font the text has another one, until there is a provider.
    let after = document();
    after.adopt_stylesheet(&sheet).unwrap();
    let text = child_of(&after, &after.body(), "b", "iiii");
    after.update_all().unwrap();
    assert_ne!(width(&text), 40.0);
    after.set_resource_provider(give).unwrap();
    after.update_all().unwrap();
    assert_eq!(width(&text), 40.0);
}
