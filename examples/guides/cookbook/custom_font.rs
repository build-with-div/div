//! Ship a font file with the program and use it by family name.

use std::sync::Arc;

use div::prelude::*;
use div::testing::TestApp;

/// Ahem, a test font whose glyphs are squares of one em. Use your own file.
const FONT: &[u8] = include_bytes!("../../../crates/div-text/fonts/Ahem.ttf");

fn heading() -> ViewNode {
    current_document()
        .register_font_face(Arc::from(FONT), FontFaceDescriptor::new("Brand"))
        .expect("the file is a font");
    view! {
        <span id="title" style:font-family="Brand" style:font-size="20px">"abcde"</span>
    }
}

#[test]
fn the_text_is_laid_out_in_the_font() {
    let app = TestApp::new(LogicalSize::new(300.0, 120.0)).mount(heading);
    // Five glyphs, each one em wide.
    let rect = app.by_id("title").bounding_rect().unwrap().unwrap();
    assert_eq!(rect.width, 100.0);
}
