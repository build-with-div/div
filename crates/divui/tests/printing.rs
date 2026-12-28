//! `Document::print` leaves the window's document as it is, and writes PDF
//! files. What the pages look like is in `print_oracle.rs`.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;
use div::{PrintOptions, StyleSheet};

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
            part.set_text_content(text).unwrap();
            document.body().append_child(&part).unwrap();
            part
        })
        .collect();
    (document, parts)
}

#[test]
fn the_window_keeps_its_layout_and_its_answers() {
    let css = "body { margin: 0 } .list { height: 100px; overflow: auto; font: 20px/20px sans-serif }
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
