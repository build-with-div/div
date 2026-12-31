//! SVG 2 §§11.3 and 11.5: current text position, text chunks, baselines,
//! and glyph placement with `startOffset`. WPT's Ahem makes each `X` fill
//! its one-em square cell. Sample inside and outside those cells.

use div::{Document, Element, FontFaceDescriptor, Namespace};

fn svg(document: &Document, parent: &Element, name: &str, attrs: &[(&str, &str)]) -> Element {
    let element = Element::create_ns(document, Namespace::Svg, name).unwrap();
    for (name, value) in attrs {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn ahem_document() -> Document {
    let document = Document::new(100, 70).unwrap();
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(ahem, FontFaceDescriptor::new("Ahem"))
        .unwrap();
    document
}

#[test]
fn svg_text_positions_and_paints_styled_spans_and_text_on_a_path() {
    let document = ahem_document();
    let body = document.body();
    body.set_attribute("style", "margin:0;background:white")
        .unwrap();
    let root = svg(
        &document,
        &body,
        "svg",
        &[
            ("width", "100"),
            ("height", "70"),
            ("style", "display:block;font:10px Ahem"),
        ],
    );
    let text = svg(
        &document,
        &root,
        "text",
        &[("x", "40"), ("y", "18"), ("text-anchor", "middle")],
    );
    text.append_text_node("  X").unwrap();
    let span = svg(
        &document,
        &text,
        "tspan",
        &[("style", "fill:blue"), ("dy", "2")],
    );
    span.append_text_node("X  ").unwrap();
    let center = svg(
        &document,
        &root,
        "text",
        &[
            ("x", "10"),
            ("y", "30"),
            ("style", "dominant-baseline:central;fill:red"),
        ],
    );
    center.append_text_node("X").unwrap();
    let defs = svg(&document, &root, "defs", &[]);
    svg(
        &document,
        &defs,
        "path",
        &[("id", "track"), ("d", "M0 55H80")],
    );
    let label = svg(&document, &root, "text", &[("fill", "lime")]);
    let along = svg(
        &document,
        &label,
        "textPath",
        &[("href", "#track"), ("startOffset", "50%")],
    );
    along.append_text_node("XX").unwrap();

    let bitmap = document.render_to_bitmap().unwrap();
    let rgb = |x: usize, y: usize| -> [u8; 3] {
        let at = y * bitmap.stride() + x * 4;
        bitmap.pixels()[at..at + 3].try_into().unwrap()
    };
    assert_eq!(rgb(35, 14), [0, 0, 0]);
    assert_eq!(rgb(45, 20), [0, 0, 255]);
    // CoreText covers part of the first pixel above the blue em.
    assert_eq!(
        rgb(45, 11),
        if cfg!(target_os = "macos") {
            [208, 208, 255]
        } else {
            [255, 255, 255]
        }
    );
    assert_eq!(rgb(25, 14), [255, 255, 255]);
    assert_eq!(rgb(15, 33), [255, 0, 0]);
    // The red em has the same partial top row as the blue em on CoreText.
    // Keep the row above that edge completely white on every host.
    assert_eq!(rgb(15, 23), [255, 255, 255]);
    assert_eq!(
        rgb(15, 24),
        if cfg!(target_os = "macos") {
            [255, 208, 208]
        } else {
            [255, 255, 255]
        }
    );
    assert_eq!(rgb(45, 51), [0, 255, 0]);
    assert_eq!(rgb(55, 51), [0, 255, 0]);
    assert_eq!(rgb(35, 51), [255, 255, 255]);
}

#[test]
fn text_length_positions_or_stretches_glyphs_and_preserves_span_opacity() {
    let document = ahem_document();
    let body = document.body();
    body.set_attribute("style", "margin:0;background:white")
        .unwrap();
    let root = svg(
        &document,
        &body,
        "svg",
        &[
            ("width", "100"),
            ("height", "70"),
            ("style", "font:10px Ahem"),
        ],
    );
    let spaced = svg(
        &document,
        &root,
        "text",
        &[("x", "10"), ("y", "15"), ("textLength", "40")],
    );
    spaced.append_text_node("XX").unwrap();
    let stretched = svg(
        &document,
        &root,
        "text",
        &[
            ("x", "10"),
            ("y", "30"),
            ("textLength", "40"),
            ("lengthAdjust", "spacingAndGlyphs"),
        ],
    );
    stretched.append_text_node("XX").unwrap();
    let rotated = svg(
        &document,
        &root,
        "text",
        &[("x", "60 70"), ("y", "15 35"), ("rotate", "90 0")],
    );
    rotated.append_text_node("XX").unwrap();
    let parent = svg(&document, &root, "text", &[("x", "10"), ("y", "45")]);
    let hidden = svg(&document, &parent, "tspan", &[("style", "opacity:0")]);
    svg(&document, &hidden, "tspan", &[])
        .append_text_node("X")
        .unwrap();
    parent.append_text_node("X").unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    let black = |x: usize, y: usize| bitmap.pixels()[y * bitmap.stride() + x * 4];
    // SVG 2 §11.5: first spacing keeps 10px glyphs and adds 20px between
    // them; spacingAndGlyphs doubles both 10px glyphs instead.
    assert_eq!(black(15, 10), 0);
    assert_eq!(black(25, 10), 255);
    assert_eq!(black(45, 10), 0);
    assert_eq!(black(25, 25), 0);
    assert_eq!(black(45, 25), 0);
    assert_eq!(black(55, 25), 255);
    // Around (60,15) the first square now runs down and to the right;
    // the second square remains upright at a fresh absolute position.
    assert_eq!(black(65, 20), 0);
    assert_eq!(black(65, 10), 255);
    assert_eq!(black(75, 30), 0);
    assert_eq!(black(15, 40), 255);
    assert_eq!(black(25, 40), 0);
}
