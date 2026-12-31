//! A frame leaves out what its scrollers and the viewport cut off, and shows
//! the same pixels as a recording of the whole page.

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

const PAGE: &str = "\
    #scroller { width: 200px; height: 120px; overflow: auto; margin: 10px }\n\
    span { display: block; font-size: 13px; padding: 2px; border-bottom: 1px solid rgb(200, 0, 0) }\n\
    .em { font-size: 12px }\n";

/// What the rows look like: each reaches out of its box in its own way.
const ROWS: &[&str] = &[
    "",
    "span { box-shadow: 0 30px 4px 10px rgb(0, 0, 255) }",
    "span { box-shadow: 0 -60px 20px rgb(0, 128, 0) }",
    "span { outline: 6px solid rgb(0, 0, 255); outline-offset: 24px }",
    ".em { font-size: 60px; line-height: 4px }",
    ".em { text-shadow: 0 50px 3px rgb(0, 0, 255) }",
    ".em { text-decoration: underline; text-underline-offset: 40px }",
    ".em { text-decoration: line-through 30px rgb(0, 200, 0) }",
    ".em { position: relative; top: 45px }",
    "span { position: relative } .em { position: absolute; top: -50px; left: 90px }",
    ".em { display: block; transform: translateY(70px) rotate(20deg) }",
    "span { transform: translateY(-80px) }",
    "span { overflow: hidden; transform: translateY(-80px) }",
    "span { overflow: hidden; transform: translate(1.5px, 48.75px); outline: 5px solid blue; outline-offset: 17px }",
    "span { overflow: auto; transform: translateY(-45.25px); box-shadow: 0 -40px 5px red }",
    "span { overflow: hidden; transform: scale(1.25) translateY(80px) }",
    "span { overflow: hidden; transform: translateX(1px) } .em { display: block; transform: scale(3) }",
    "#scroller { perspective: 250px } span { overflow: hidden; transform: translateY(-64px) }",
    "span { margin-bottom: -14px; height: 40px }",
    ".em { display: block; margin-top: -40px }",
    "span { filter: blur(6px) }",
    "span { opacity: 0.5 } .em { filter: drop-shadow(0 40px 0 rgb(0, 0, 255)) }",
    "span { overflow: hidden; height: 20px } .em { display: block; transform: scale(3) }",
    "#scroller { display: flex; flex-direction: column } span { flex: none; order: 1 }",
    "#scroller { display: flex; width: 300px } span { flex: none; width: 60px }",
    "#scroller { display: grid; grid-template-columns: 1fr 1fr }",
    "#scroller { overflow: hidden; border-radius: 30px; padding: 12px; border: 3px solid }",
    "#scroller { transform: rotate(8deg) }",
    "#scroller { filter: blur(3px) }",
    "#scroller { overflow: visible; filter: drop-shadow(0 -300px 0 rgb(0, 0, 255)) }",
    "#scroller { overflow: clip; overflow-clip-margin: 40px }",
    "#scroller { overflow: visible }",
    "#scroller { overflow: visible; transform: translateY(-300px) }",
    "#scroller { columns: 2; height: 300px }",
    "span { position: sticky; top: 0 }",
    "span { z-index: -1; position: relative }",
    "span { float: left; width: 50% }",
    "span { display: list-item; margin-left: 30px }",
    "#scroller { writing-mode: vertical-rl }",
    "#scroller { direction: rtl; display: flex }",
];

fn node(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, text: &str) -> NodeHandle {
    let node = engine.create_element(tag).unwrap();
    if !text.is_empty() {
        let text = engine.create_text(text).unwrap();
        engine.append_child(node, text).unwrap();
    }
    engine.append_child(parent, node).unwrap();
    node
}

fn pixels(engine: &mut Engine) -> Vec<u8> {
    let mut compositor = div_compositor::SoftwareCompositor::default();
    compositor
        .render(&engine.scene().unwrap())
        .unwrap()
        .pixels
        .into_vec()
}

#[test]
fn a_frame_shows_what_the_whole_page_does() {
    let mut different = Vec::new();
    for scale in [1.0, 1.5] {
        // The default inline parent leaves its blocks on the viewport.
        // A block parent also exercises actual scrolling and its clip.
        for page in [
            PAGE.to_owned(),
            format!("{PAGE} #scroller {{ display: block }}"),
        ] {
            for rows in ROWS {
                let viewport = ViewportMetrics::from_logical_size(320.0, 200.0, scale).unwrap();
                let mut engine = Engine::new(viewport).unwrap();
                let (sheet, report) = StyleSheet::from_css(&format!("{page}{rows}"));
                assert!(report.is_empty(), "{report}");
                engine.adopt_style_sheet(&sheet).unwrap();
                let root = engine.root();
                let scroller = node(&mut engine, root, ElementTag::Div, "");
                engine.set_attribute(scroller, "id", "scroller").unwrap();
                for index in 0..60 {
                    let row = node(
                        &mut engine,
                        scroller,
                        ElementTag::Span,
                        &format!("Row {index} "),
                    );
                    let inner = node(&mut engine, row, ElementTag::Legend, "fg\u{e9}\u{301}");
                    engine.set_attribute(inner, "class", "em").unwrap();
                }
                engine.update().unwrap();
                for top in [0.0, 37.0, 400.0, 100_000.0] {
                    engine.scroll_to(scroller, top, top).unwrap();
                    let shown = pixels(&mut engine);
                    // The diagnostic capture records every box of the page.
                    engine.set_layered_paint_capture_enabled(true);
                    let whole = pixels(&mut engine);
                    engine.set_layered_paint_capture_enabled(false);
                    if shown != whole {
                        different.push(format!("{page}{rows} at {scale}x, scrolled to {top}"));
                    }
                }
            }
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

/// A picture that is larger than its box shows in the margin that
/// `overflow-clip-margin` leaves it, also from outside of the window.
#[test]
fn a_picture_shows_as_far_as_its_clip_lets_it() {
    let red: Vec<u8> = [200, 0, 0, 255].repeat(400 * 400);
    let mut png = Vec::new();
    let mut writer = png::Encoder::new(&mut png, 400, 400);
    writer.set_color(png::ColorType::Rgba);
    let mut writer = writer.write_header().unwrap();
    writer.write_image_data(&red).unwrap();
    writer.finish().unwrap();
    for (overflow, reaches) in [
        ("overflow: hidden", false),
        ("overflow: clip; overflow-clip-margin: 5px", false),
        ("overflow: clip; overflow-clip-margin: 60px", true),
        (
            "overflow: hidden; overflow-clip-margin: border-box 60px",
            true,
        ),
        ("overflow: visible", true),
        ("overflow-x: clip; overflow-y: visible", true),
    ] {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(60.0, 40.0, 1.0).unwrap()).unwrap();
        // The pictures of a long list, the first one below the window.
        let css = format!(
            "#list {{ display: block; margin: 60px 0 0 10px; width: 40px }}\n\
             img {{ display: block; height: 40px; object-fit: none }}\n\
             #first {{ {overflow} }}"
        );
        let (sheet, report) = StyleSheet::from_css(&css);
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let root = engine.root();
        let list = node(&mut engine, root, ElementTag::Div, "");
        engine.set_attribute(list, "id", "list").unwrap();
        let picture = engine.register_image_resource("red.png", "image/png", "red", png.clone());
        for index in 0..60 {
            let image = node(&mut engine, list, ElementTag::Image, "");
            if index == 0 {
                engine.set_attribute(image, "id", "first").unwrap();
                engine
                    .set_image_resource(image, picture, Some((400.0, 400.0)))
                    .unwrap();
            }
        }
        engine.update().unwrap();
        let shown = pixels(&mut engine);
        engine.set_layered_paint_capture_enabled(true);
        let whole = pixels(&mut engine);
        assert!(shown == whole, "{overflow}");
        let row = &shown[10 * 60 * 4..];
        assert_eq!(
            row[30 * 4..][..4] == [200, 0, 0, 255],
            reaches,
            "{overflow}"
        );
    }
}

/// Rows outside of the scroller come into sight without a scroll, once what
/// they paint has been worked out for the frames before.
#[test]
fn a_changed_row_shows_in_the_next_frame() {
    const LOOKS: &str = "\
        #scroller > span { height: 20px }\n\
        .shadow { box-shadow: 0 -700px 4px 10px rgb(0, 0, 255) }\n\
        .text .em { text-shadow: 0 -700px 3px rgb(0, 0, 255) }\n\
        .moved .em { position: relative; top: -700px }\n\
        .turned { transform: translateY(-700px) }\n\
        .thick { outline: 700px solid rgb(0, 200, 0) }\n\
        .tall .em { font-size: 900px; line-height: 4px }\n";
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(320.0, 200.0, 1.25).unwrap()).unwrap();
    let (sheet, report) = StyleSheet::from_css(&format!("{PAGE}{LOOKS}"));
    assert!(report.is_empty(), "{report}");
    engine.adopt_style_sheet(&sheet).unwrap();
    let root = engine.root();
    let scroller = node(&mut engine, root, ElementTag::Div, "");
    engine.set_attribute(scroller, "id", "scroller").unwrap();
    let mut rows = Vec::new();
    for index in 0..60 {
        let row = node(&mut engine, scroller, ElementTag::Span, "");
        // The words are two boxes below the row.
        let middle = node(&mut engine, row, ElementTag::Div, "");
        let inner = node(
            &mut engine,
            middle,
            ElementTag::Legend,
            &format!("Row {index}"),
        );
        engine.set_attribute(inner, "class", "em").unwrap();
        rows.push(row);
    }
    let still = pixels(&mut engine);
    engine.scroll_to(scroller, 0.0, 5.0).unwrap();
    pixels(&mut engine);
    engine.scroll_to(scroller, 0.0, 0.0).unwrap();
    assert!(pixels(&mut engine) == still);
    for look in ["shadow", "text", "moved", "turned", "thick", "tall"] {
        // They are 25 pixels high, so these lie 700 to 800 pixels down.
        for row in [28, 30, 32] {
            engine.set_attribute(rows[row], "class", look).unwrap();
        }
        let shown = pixels(&mut engine);
        assert!(shown != still, "{look} shows nothing");
        engine.set_layered_paint_capture_enabled(true);
        assert!(shown == pixels(&mut engine), "{look}");
        engine.set_layered_paint_capture_enabled(false);
        for row in [28, 30, 32] {
            engine.set_attribute(rows[row], "class", "").unwrap();
        }
        assert!(pixels(&mut engine) == still, "{look} stays");
        // Work out what the rows paint once more, for the next look.
        engine.scroll_to(scroller, 0.0, 5.0).unwrap();
        pixels(&mut engine);
        engine.scroll_to(scroller, 0.0, 0.0).unwrap();
        assert!(pixels(&mut engine) == still, "{look} stays after a scroll");
    }
}

#[test]
fn a_row_translated_back_into_view_is_drawn_again() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let make = |capture| {
            let viewport = ViewportMetrics::from_logical_size(240., 160., scale).unwrap();
            let mut engine = Engine::new(viewport).unwrap();
            engine.set_layered_paint_capture_enabled(capture);
            let (sheet, report) = StyleSheet::from_css(&format!(
                "{PAGE} #scroller {{ display: block }} span {{ height: 23px; overflow: hidden; transform: translateX(1px) }}"
            ));
            assert!(report.is_empty(), "{report}");
            engine.adopt_style_sheet(&sheet).unwrap();
            let root = engine.root();
            let port = node(&mut engine, root, ElementTag::Div, "");
            engine.set_attribute(port, "id", "scroller").unwrap();
            let rows: Vec<_> = (0..36)
                .map(|i| node(&mut engine, port, ElementTag::Span, &format!("Item {i}")))
                .collect();
            (engine, port, rows[23])
        };
        let mut shown = make(false);
        let mut whole = make(true);
        let mut compositor = div_compositor::SoftwareCompositor::default();
        let mut first = None;
        for (top, dy) in [
            (0, 0.),
            (0, -630.25),
            (41, -605.),
            (575, 0.),
            (585, 210.),
            (900, 35.),
            (0, 0.),
        ] {
            for (engine, port, row) in [&mut shown, &mut whole] {
                let style=format!("background-color:red;transform:translate(2px,{dy}px);box-shadow:0 -14px 3px blue");
                engine.set_attribute(*row, "style", &style).unwrap();
                engine.scroll_to(*port, 0., top as f64).unwrap();
            }
            let frame = compositor.render(&shown.0.scene().unwrap()).unwrap();
            let expected = pixels(&mut whole.0);
            if top > 0 {
                assert!(shown.0.scroll_offset(shown.1).unwrap().1 > 0.);
            }
            assert!(
                frame.pixels[..] == expected[..],
                "{scale}x top={top} translation={dy}"
            );
            if top == 0 {
                let original = first.get_or_insert_with(|| expected.clone());
                assert_eq!(expected == *original, dy == 0.);
            }
        }
    }
}

#[test]
fn an_offscreen_sibling_can_decide_when_a_visible_outline_is_painted() {
    for scale in [1., 1.5, 1.75, 2.] {
        let viewport = ViewportMetrics::from_logical_size(240., 160., scale).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let (sheet, report) = StyleSheet::from_css(&format!(
            "{PAGE} #scroller {{ display: block }}
             span {{ height: 25px; overflow: hidden }}
             #moving {{ transform: translateY(-630px); background-color: red;
                        outline: 4px solid green; outline-offset: 11px }}"
        ));
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let root = engine.root();
        let port = node(&mut engine, root, ElementTag::Div, "");
        engine.set_attribute(port, "id", "scroller").unwrap();
        let rows: Vec<_> = (0..36)
            .map(|_| node(&mut engine, port, ElementTag::Span, ""))
            .collect();
        engine.set_attribute(rows[23], "id", "moving").unwrap();
        // Only the placed box moves. The outline phase depends on the
        // next box's untransformed top, well below the scrollport.
        for next in ["none", "translateX(1px)"] {
            engine
                .set_attribute(rows[24], "style", format!("transform:{next}"))
                .unwrap();
            let shown = pixels(&mut engine);
            engine.set_layered_paint_capture_enabled(true);
            let whole = pixels(&mut engine);
            engine.set_layered_paint_capture_enabled(false);
            assert!(whole.chunks_exact(4).any(|pixel| pixel == [255, 0, 0, 255]));
            assert!(shown == whole, "scale={scale} next={next}");
        }
    }
}
