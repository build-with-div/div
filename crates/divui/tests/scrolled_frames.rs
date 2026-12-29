//! A scrolled frame moves what is laid out already. It goes over no styles
//! or scroll ranges again, so these tests lay the same page out anew and
//! expect the same picture and the same boxes.

use div::prelude::*;
use div_style::stylesheet::StyleSheet;

const SHEET: &str = "
    body { margin: 0; font-size: 14px }
    .tall { height: 1400px }
    .list { width: 220px; height: 120px; overflow: auto; border: 2px solid navy }
    .list div { padding: 3px; border-bottom: 1px solid silver }
    .turned { transform: rotate(4deg) scale(1.2); background: gold }
    .wide { width: 500px; background: linear-gradient(90deg, red, blue) }
    .head { position: sticky; top: 0; background: pink }
    .fixed { position: fixed; left: 250px; top: 30px; width: 60px; height: 20px; background: teal }
    p::first-line { color: green }
";

struct Page {
    document: Document,
    elements: Vec<Element>,
    list: Element,
    inner: Element,
}

fn page(sticky: bool) -> Page {
    let document = Document::new(400, 300).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::parse(SHEET).unwrap())
        .unwrap();
    let mut elements = Vec::new();
    let mut add = |parent: &Element, class: &str, text: &str| {
        let element = Element::create(&document, "div").unwrap();
        element.set_attribute("class", class).unwrap();
        element.set_text(text).unwrap();
        parent.append_child(&element).unwrap();
        elements.push(element.clone());
        element
    };
    let body = document.body();
    let list = add(&body, "list", "");
    if sticky {
        add(&list, "head", "Head");
    }
    for row in 0..30 {
        let class = if row % 5 == 3 { "turned" } else { "row" };
        add(&list, class, &format!("Row {row}"));
    }
    add(&list, "wide", "Wide");
    let inner = add(&list, "list", "");
    for row in 0..20 {
        add(&inner, "row", &format!("Inner {row}"));
    }
    add(&body, "fixed", "Fixed");
    let text = Element::create(&document, "p").unwrap();
    text.set_text("The first line of this text is green, and the others are not.")
        .unwrap();
    body.append_child(&text).unwrap();
    elements.push(text);
    elements.push(add_tall(&document));
    document.update_all().unwrap();
    Page {
        document,
        elements,
        list,
        inner,
    }
}

fn add_tall(document: &Document) -> Element {
    let tall = Element::create(document, "div").unwrap();
    tall.set_attribute("class", "tall").unwrap();
    document.body().append_child(&tall).unwrap();
    tall
}

impl Page {
    /// The picture, and the box of each element.
    fn look(&self) -> (Bitmap, Vec<Option<Rect>>) {
        self.document.update_all().unwrap();
        let rects = self.elements.iter().map(|one| one.bounding_rect().unwrap());
        (self.document.render_to_bitmap().unwrap(), rects.collect())
    }

    /// Lays everything out again, with the same scroll offsets.
    fn lay_out_again(&self) {
        for style in ["padding-right: 9px", ""] {
            let body = self.document.body();
            body.set_attribute("style", style).unwrap();
            self.document.update_all().unwrap();
        }
    }

    fn scrollers(&self) -> [Element; 3] {
        let root = self.document.document_element();
        [self.list.clone(), self.inner.clone(), root]
    }

    fn layouts(&self) -> u64 {
        self.document.update_counts().unwrap().0
    }
}

/// Which scroller goes where, one after the other.
const STEPS: [(usize, f64, f64); 7] = [
    (0, 0.0, 37.0),
    (0, 60.0, 4000.0),
    (1, 0.0, 75.5),
    (2, 0.0, 26.0),
    (1, 0.0, 0.0),
    (2, 0.0, 700.0),
    (2, 0.0, 0.0),
];

#[test]
fn a_scrolled_frame_is_the_one_of_a_new_layout() {
    for sticky in [false, true] {
        let page = page(sticky);
        let mut before = page.look();
        for (step, (scroller, x, y)) in STEPS.into_iter().enumerate() {
            page.scrollers()[scroller].scroll_to(x, y).unwrap();
            let scrolled = page.look();
            assert!(scrolled.0 != before.0, "step {step} moves something");
            page.lay_out_again();
            let anew = page.look();
            assert_eq!(scrolled.1, anew.1, "the boxes after step {step}");
            assert!(scrolled.0 == anew.0, "the picture after step {step}");
            before = anew;
        }
    }
}

#[test]
fn scrolling_lays_nothing_out() {
    let page = page(false);
    page.look();
    let layouts = page.layouts();
    for (scroller, x, y) in STEPS {
        page.scrollers()[scroller].scroll_to(x, y).unwrap();
        page.look();
    }
    assert_eq!(page.layouts(), layouts);
}

/// A style change in the same frame as a scroll still moves what it moves.
#[test]
fn a_transform_that_changes_with_a_scroll_moves_the_range() {
    let page = page(false);
    page.look();
    let range = || page.list.scroll_width().unwrap();
    let before = range();
    page.list.scroll_to(0.0, 50.0).unwrap();
    let wide = page.elements.iter().find(|one| {
        let class = one.get_attribute("class").unwrap();
        class.as_deref() == Some("wide")
    });
    wide.unwrap()
        .set_attribute("style", "transform: translateX(80px)")
        .unwrap();
    let scrolled = page.look();
    assert_eq!(range(), before + 80);
    page.lay_out_again();
    let anew = page.look();
    assert_eq!(scrolled.1, anew.1);
    assert!(scrolled.0 == anew.0);
}
