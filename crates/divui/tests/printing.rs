//! `Document::print` leaves the window's document as it is, and writes PDF
//! files. What the pages look like is in `print_oracle.rs`.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::{LinkTarget, PrintOptions, StyleSheet};

fn document(css: &str, parts: &[(&str, &str)]) -> (Document, Vec<Element>) {
    let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
    let document = Document::with_viewport_metrics(viewport).unwrap();
    let (sheet, _) = StyleSheet::from_css(css);
    document.adopt_stylesheet(&sheet).unwrap();
    let parts = parts
        .iter()
        .map(|(class, text)| {
            let part = Element::create(&document, "div").unwrap();
            part.set_attribute("class", class).unwrap();
            part.set_text(text).unwrap();
            document.body().append_child(&part).unwrap();
            part
        })
        .collect();
    (document, parts)
}

#[test]
fn the_window_keeps_its_layout_and_its_answers() {
    let css =
        "body { margin: 0 } .list { height: 100px; overflow: auto; font: 20px/20px sans-serif }
        .long { height: 3000px; transition: background-color 1s; background-color: white }
        @media print { .list { height: auto; width: 50px } .long { background-color: black } }";
    let (document, parts) = document(css, &[("list", ""), ("long", "Text")]);
    let content = Element::create(&document, "div").unwrap();
    content.set_attribute("style", "height: 500px").unwrap();
    parts[0].append_child(&content).unwrap();
    parts[0].scroll_to(0.0, 70.0).unwrap();

    let query = document.match_media("print").unwrap();
    let changes = Rc::new(Cell::new(0));
    let counted = changes.clone();
    let _listener = query
        .on_change(move |_| counted.set(counted.get() + 1))
        .unwrap();
    let before = parts[1].bounding_rect().unwrap();

    for _ in 0..2 {
        let printed = document.print(&PrintOptions::default()).unwrap();
        assert!(printed.pages.len() > 2);
    }

    assert_eq!(parts[1].bounding_rect().unwrap(), before);
    assert_eq!(parts[0].scroll_top().unwrap(), 70.0);
    assert!(!query.matches().unwrap());
    assert_eq!(changes.get(), 0);
    let style = parts[1].computed_style().unwrap();
    assert_eq!(style.background_color, Color::WHITE);
}

/// How often `part` is in `file`.
fn count(file: &[u8], part: &str) -> usize {
    let part = part.as_bytes();
    file.windows(part.len()).filter(|one| *one == part).count()
}

#[test]
fn a_pdf_file_has_pages_of_the_right_size_and_text() {
    let css = "@page { size: 6in 4in; margin: 1in } @page wide { size: 8in 4in }
        .wide { page: wide }";
    let (document, _) = document(css, &[("", "One"), ("wide", "Two")]);
    let printed = document.print(&PrintOptions::default()).unwrap();
    let sizes: Vec<_> = printed.pages.iter().map(|page| page.size).collect();
    assert_eq!(sizes, [(576.0, 384.0), (768.0, 384.0)]);

    let file = printed.to_pdf("Two sizes").unwrap();
    assert!(file.starts_with(b"%PDF-"));
    assert_eq!(count(&file, "/MediaBox [0 0 432 288]"), 1);
    assert_eq!(count(&file, "/MediaBox [0 0 576 288]"), 1);
    assert_eq!(count(&file, "(Two sizes)"), 1);
    // Letters with a way back to their characters, not pictures of them.
    assert!(count(&file, "/ToUnicode") > 0);
    assert_eq!(count(&file, "/Subtype /Image"), 0);
}

#[test]
fn paper_without_a_size_is_an_error() {
    let (document, _) = document("", &[]);
    let mut options = PrintOptions::default();
    options.paper.0 = 0.0;
    assert!(document.print(&options).is_err());
    options = PrintOptions::default();
    options.resolution = f64::NAN;
    assert!(document.print(&options).is_err());
}

/// The images of `@page` rules are loaded like those of other rules.
#[test]
fn page_boxes_show_their_images() {
    let red = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='10' \
        height='10'%3E%3Crect width='10' height='10' fill='red'/%3E%3C/svg%3E";
    let css = format!(
        "@page {{ size: 400px 300px; margin: 50px;
            @top-left {{ content: ''; background: url(\"{red}\"); width: 100px }} }}
        @page named {{ background: url(\"{red}\") }} .named {{ page: named }}"
    );
    let (document, _) = document(&css, &[("", "One"), ("named", "Two")]);
    let printed = document.print(&PrintOptions::default()).unwrap();
    let pages: Vec<_> = printed
        .pages
        .iter()
        .map(|page| page.rasterize().unwrap())
        .collect();
    let (red, white) = ([255, 0, 0, 255], [255; 4]);
    // In the margin box of the first page, beside it, and on the second page.
    assert_eq!(pages[0].pixel(60, 25), red);
    assert_eq!(pages[0].pixel(10, 290), white);
    assert_eq!(pages[1].pixel(10, 290), red);
}

/// A menu opens above its button in the window, where there is no room below
/// it (CSS Anchor Positioning 1, section 5). On the longer paper it is below
/// the button, whose place there is another. The window's menu stays above, also
/// when there is room below again: the fallback in use still fits.
#[test]
fn a_box_with_an_anchor_has_its_own_place_on_paper() {
    let css = "@page { size: 400px 700px; margin: 0 } body { margin: 0 }
        .space { height: 500px }
        .button { anchor-name: --button; margin-left: 50%; width: 40px; height: 20px }
        .menu { position: absolute; position-anchor: --button; width: 30px; height: 100px;
            left: anchor(left); top: anchor(bottom); margin: 0; background-color: red;
            position-try-fallbacks: flip-block }";
    let (document, parts) = document(css, &[("space", ""), ("button", ""), ("menu", "")]);
    let place = |part: &Element| {
        let rect = part.bounding_rect().unwrap().unwrap();
        (rect.x, rect.y)
    };
    assert_eq!(place(&parts[2]), (400.0, 400.0));
    let (red, white) = ([255, 0, 0, 255], [255; 4]);
    for _ in 0..2 {
        let printed = document.print(&PrintOptions::default()).unwrap();
        assert_eq!(printed.pages.len(), 1);
        let page = printed.pages[0].rasterize().unwrap();
        let above_and_below = [410, 525, 615, 625].map(|y| page.pixel(205, y));
        assert_eq!(above_and_below, [white, red, red, white]);
        assert_eq!(page.pixel(195, 525), white);
        assert_eq!(place(&parts[2]), (400.0, 400.0));
    }
    parts[0].set_attribute("style", "height: 460px").unwrap();
    assert_eq!(place(&parts[2]), (400.0, 360.0));
    document.print(&PrintOptions::default()).unwrap();
    assert_eq!(place(&parts[2]), (400.0, 360.0));
}

/// What is not on paper was in the window all the time, so it does not start
/// again from its `@starting-style` (CSS Transitions 2, section 2.3).
#[test]
fn printing_starts_no_transitions_in_the_window() {
    let css = ".bar { opacity: 1; transition: opacity 100ms linear; height: 10px }
        @starting-style { .bar { opacity: 0 } }
        @media print { .bar { display: none } }";
    let (document, parts) = document(css, &[("bar", "")]);
    let opacity = || parts[0].computed_style().unwrap().opacity;
    document.begin_frame(0.0).unwrap();
    assert_eq!(opacity(), 0.0);
    document.begin_frame(200.0).unwrap();
    assert_eq!(opacity(), 1.0);
    document.print(&PrintOptions::default()).unwrap();
    assert_eq!(opacity(), 1.0);
    document.begin_frame(300.0).unwrap();
    assert_eq!(opacity(), 1.0);
    assert!(!document.is_animating().unwrap());
}

/// Boxes in boxes, each with padding that ends up at the end of a page: the
/// work must not double with every box around another.
#[test]
fn many_boxes_around_each_other_are_printed_in_time() {
    let css = "@page { size: 400px 61px; margin: 0 } body { margin: 0 }
        .around { padding-bottom: 17px } .in { height: 10px; font: 8px/10px sans-serif }";
    let (document, _) = document(css, &[]);
    let mut outer = document.body();
    let mut boxes = Vec::new();
    for _ in 0..40 {
        let inner = Element::create(&document, "div").unwrap();
        inner.set_attribute("class", "around").unwrap();
        outer.append_child(&inner).unwrap();
        boxes.push(inner.clone());
        outer = inner;
    }
    let texts: Vec<String> = (0..120).map(|index| index.to_string()).collect();
    for (index, text) in texts.iter().enumerate() {
        let part = Element::create(&document, "div").unwrap();
        part.set_attribute("class", "in").unwrap();
        part.set_text(text).unwrap();
        boxes[39 - index / 3].append_child(&part).unwrap();
    }
    let printed = document.print(&PrintOptions::default()).unwrap();
    let pages: Vec<String> = printed.pages.iter().map(|page| page.text()).collect();
    let shown: Vec<&str> = pages.iter().flat_map(|page| page.lines()).collect();
    assert_eq!(shown, texts);
}

/// An app can write some of the pages: a link goes to the page with its
/// number, wherever that is in the file, or nowhere.
#[test]
fn pages_can_be_taken_out_of_the_file() {
    let css = ".part { break-before: page }";
    let (document, parts) = document(css, &[("", ""), ("part", "Two"), ("part", "Three")]);
    let link = Element::create(&document, "a").unwrap();
    link.set_attribute("href", "#three").unwrap();
    link.set_text("Go").unwrap();
    parts[0].append_child(&link).unwrap();
    parts[2].set_attribute("id", "three").unwrap();
    let mut printed = document.print(&PrintOptions::default()).unwrap();
    let target = LinkTarget::Page {
        number: 3,
        top: 0.0,
    };
    assert_eq!(printed.pages[0].links[0].target, target);

    printed.pages.remove(1);
    let file = printed.to_pdf("Two of three").unwrap();
    assert_eq!(count(&file, "/Subtype /Link"), 1);
    assert_eq!(count(&file, "/Dest /page-2-0"), 1);
    assert_eq!(count(&file, "<</page-2-0 ["), 1);
    printed.pages.remove(1);
    let file = printed.to_pdf("One of three").unwrap();
    assert_eq!(count(&file, "/Subtype /Link"), 0);
}

stylesheet!(named { .named { page: letter } });

static COVER: ScopedStyle = css! {
    page: cover;
};

/// Wherever a style can be written, `page` names the pages of an element, and
/// a page has the name of its first content (CSS Paged Media 3, section 9.1).
#[test]
fn every_way_to_write_a_style_can_name_a_page() {
    let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
    let mut app = HeadlessApp::new(viewport).unwrap();
    let content = || {
        view! {
            <main>
                <div class="named">"A sheet"</div>
                <div style:page="cover">"A value of its own"</div>
                <div style="page: Cover">"An attribute"</div>
                <div class={&COVER}>"A block"</div>
                <div>"At run time"</div>
                <div><p>"In another"</p></div>
            </main>
        }
    };
    app.mount(content).unwrap();
    let document = app.document();
    document.adopt_stylesheet(&named::SHEET).unwrap();
    let main = document.body().first_child().unwrap().unwrap();
    let next = |one: &Element| one.next_sibling().unwrap();
    let divs: Vec<Element> = std::iter::successors(main.first_child().unwrap(), next).collect();
    divs[4].set_style("page", "late").unwrap();
    divs[5].set_style("page", "outer").unwrap();
    let names = || -> Vec<Option<String>> {
        let printed = document.print(&PrintOptions::default()).unwrap();
        printed.pages.into_iter().map(|page| page.name).collect()
    };
    let all_named = |names: &[&str]| -> Vec<Option<String>> {
        names.iter().map(|name| Some(name.to_string())).collect()
    };
    assert_eq!(
        names(),
        all_named(&["letter", "cover", "Cover", "cover", "late", "outer"])
    );
    assert!(divs[4].remove_style("page").unwrap());
    assert!(!divs[4].remove_style("page").unwrap());
    assert!(divs[4].set_style("page", "two names").is_err());
    let mut after = all_named(&["letter", "cover", "Cover", "cover", "", "outer"]);
    after[4] = None;
    assert_eq!(names(), after);
}
