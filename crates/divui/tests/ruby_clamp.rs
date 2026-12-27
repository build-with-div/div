//! A clamped block whose last line has a ruby annotation under it ends with
//! the annotation. Pinned Linux Chromium 147.0.7727.50 gives the block 56px at
//! device scales 1, 1.25, 1.5 and 2 (real zoom, 1280x720, Ahem): three lines
//! of 16px and an annotation of 8px. WPT `css/css-overflow/line-clamp/
//! line-clamp-027.html` has the same lines.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::{EngineOptions, HeadlessApp, StylePreset, ViewportMetrics};

#[test]
fn a_clamped_block_ends_with_the_annotation_under_its_last_line() {
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut app = HeadlessApp::with_options(
            ViewportMetrics::from_logical_size(1280.0, 720.0, scale).unwrap(),
            EngineOptions::default(),
        )
        .unwrap();
        let document = app.document().clone();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document
            .register_font_face(
                std::sync::Arc::<[u8]>::from(ahem),
                FontFaceDescriptor::new("Ahem"),
            )
            .unwrap();
        let add = |parent: &Element, tag: &str, style: &str, text: &str| {
            let element = Element::create(&document, tag).unwrap();
            element.set_attribute("style", style).unwrap();
            element
                .append_node(&document.create_text_node(text).unwrap())
                .unwrap();
            parent.append_child(&element).unwrap();
            element
        };
        let block = add(
            &document.body(),
            "div",
            "font-family: Ahem; white-space: pre-wrap; display: -webkit-box; \
             -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden",
            "Line 1\nLine 2\n",
        );
        let ruby = add(&block, "ruby", "ruby-position: under", "Line 3");
        add(&ruby, "rt", "", "ruby");
        block
            .append_node(&document.create_text_node("\nLine 4\nLine 5").unwrap())
            .unwrap();
        app.run_until_idle().unwrap();
        let height = block.bounding_rect().unwrap().unwrap().height;
        assert_eq!(height, 56.0, "at {scale}");
    }
}
