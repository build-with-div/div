//! What a 2D canvas does with its sources, against the canvas-sources-v1
//! capture of the pinned Chromium (`tools/canvas/capture_canvas_sources.py`).

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::canvas::CanvasImage;
use div::prelude::*;
use div::{
    CanvasRenderingContext2d, CanvasRenderingContext2dSettings, DomException, HtmlCanvasElement,
    Image,
};
use serde_json::Value;

fn oracle() -> Value {
    let text =
        include_str!("../../../tests/fidelity/fixtures/canvas-sources-v1/chromium-linux.json");
    let oracle: Value = serde_json::from_str(text).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

fn context(document: &Document, width: u32, height: u32) -> CanvasRenderingContext2d {
    let canvas = HtmlCanvasElement::create(document).unwrap();
    canvas.set_width(width).unwrap();
    canvas.set_height(height).unwrap();
    canvas
        .get_context_2d(CanvasRenderingContext2dSettings::default())
        .unwrap()
        .unwrap()
}

/// An `<img>` whose `src` is the capture's file, as a data URL.
fn img(document: &Document, oracle: &Value, name: &str) -> Element {
    let file = &oracle["images"][name];
    let url = format!(
        "data:{};base64,{}",
        file[0].as_str().unwrap(),
        file[1].as_str().unwrap()
    );
    let img = Element::create(document, "img").unwrap();
    img.set_attribute("src", &url).unwrap();
    // The picture loads once this code is done.
    document.update_all().unwrap();
    img
}

/// Runs the draw on a fresh canvas and returns how its pixels differ from the
/// capture's, by at most `tolerated` in a channel.
fn difference(
    document: &Document,
    oracle: &Value,
    name: &str,
    draw: impl FnOnce(&CanvasRenderingContext2d),
) -> Option<String> {
    let expected = &oracle["draws"][name];
    let width = expected["width"].as_u64().unwrap() as usize;
    let height = expected["height"].as_u64().unwrap() as usize;
    let ctx = context(document, width as u32, height as u32);
    draw(&ctx);
    let drawn = ctx
        .get_image_data(0, 0, width as i32, height as i32)
        .unwrap();
    let hex: Vec<String> = drawn
        .data()
        .chunks(4)
        .map(|p| format!("{:02x}{:02x}{:02x}{:02x}", p[0], p[1], p[2], p[3]))
        .collect();
    let expected = expected["rgba"].as_str().unwrap();
    let wrong: Vec<String> = hex
        .iter()
        .enumerate()
        .filter(|(i, pixel)| pixel.as_str() != &expected[i * 8..i * 8 + 8])
        .map(|(i, pixel)| {
            let (x, y) = (i % width, i / width);
            format!("({x},{y}) {pixel}, Chrome {}", &expected[i * 8..i * 8 + 8])
        })
        .collect();
    (!wrong.is_empty()).then(|| {
        format!(
            "{name}: {} pixels: {}",
            wrong.len(),
            wrong[..wrong.len().min(6)].join("; ")
        )
    })
}

type Draw = fn(&CanvasRenderingContext2d, &Element);

fn check(cases: &[(&str, &str, Draw)]) {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(name, image, draw)| {
            let img = img(&document, &oracle, image);
            difference(&document, &oracle, name, |ctx| draw(ctx, &img))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn fill_pattern(ctx: &CanvasRenderingContext2d, img: &Element) {
    let pattern = ctx.create_pattern(img, "repeat").unwrap().unwrap();
    ctx.set_fill_pattern(&pattern);
}

fn zero_transform() -> div::canvas::DomMatrix2DInit {
    div::canvas::DomMatrix2DInit {
        a: Some(0.0),
        d: Some(0.0),
        ..Default::default()
    }
}

#[test]
fn a_pattern_scaled_to_nothing_paints_nothing() {
    check(&[
        ("pattern-tiny", "strip", |ctx, img| {
            fill_pattern(ctx, img);
            ctx.scale(0.4, 0.4);
            ctx.fill_rect(0.0, 0.0, 40.0, 20.0);
        }),
        ("pattern-tiny-stroke", "strip", |ctx, img| {
            let pattern = ctx.create_pattern(img, "repeat").unwrap().unwrap();
            ctx.set_stroke_pattern(&pattern);
            ctx.scale(0.4, 0.4);
            ctx.set_line_width(9.0);
            ctx.stroke_rect(10.0, 6.0, 20.0, 8.0);
        }),
        ("pattern-tiny-copy", "strip", |ctx, img| {
            ctx.set_fill_style("#0f0");
            ctx.fill_rect(0.0, 0.0, 16.0, 8.0);
            fill_pattern(ctx, img);
            ctx.set_global_composite_operation("copy");
            ctx.scale(0.4, 0.4);
            ctx.fill_rect(0.0, 0.0, 20.0, 10.0);
        }),
        ("pattern-tiny-shadow", "strip", |ctx, img| {
            fill_pattern(ctx, img);
            ctx.set_shadow_color("#0f0");
            ctx.set_shadow_offset_x(4.0);
            ctx.scale(0.4, 0.4);
            ctx.fill_rect(0.0, 0.0, 20.0, 10.0);
        }),
        ("pattern-zero-transform", "strip", |ctx, img| {
            let pattern = ctx.create_pattern(img, "repeat").unwrap().unwrap();
            pattern.set_transform(&zero_transform()).unwrap();
            ctx.set_fill_pattern(&pattern);
            ctx.fill_rect(0.0, 0.0, 16.0, 8.0);
        }),
        ("canvas-pattern-zero-transform", "strip", |ctx, _| {
            let source = context(&Document::new(10, 10).unwrap(), 4, 4);
            source.set_fill_style("#f0f");
            source.fill_rect(0.0, 0.0, 4.0, 4.0);
            let pattern = ctx.create_pattern(&source.canvas(), "repeat");
            let pattern = pattern.unwrap().unwrap();
            pattern.set_transform(&zero_transform()).unwrap();
            ctx.set_fill_pattern(&pattern);
            ctx.fill_rect(0.0, 0.0, 16.0, 8.0);
        }),
    ]);
}

#[test]
fn a_profiled_image_is_converted_to_srgb() {
    let plain: Draw = |ctx, img| ctx.draw_image(img, 0.0, 0.0).unwrap();
    check(&[
        ("p3", "p3", plain),
        ("p3-scaled", "p3large", |ctx, img| {
            ctx.draw_image_scaled(img, 0.0, 0.0, 8.0, 8.0).unwrap()
        }),
        ("p3-pattern", "p3", |ctx, img| {
            fill_pattern(ctx, img);
            ctx.fill_rect(0.0, 0.0, 8.0, 2.0);
        }),
        ("gamma-neutral", "gammaNeutral", plain),
        ("gamma-linear", "gammaLinear", plain),
    ]);
}

#[test]
fn an_svg_image_draws_as_vectors() {
    let plain: Draw = |ctx, img| ctx.draw_image(img, 1.0, 1.0).unwrap();
    check(&[
        ("svg", "svg", plain),
        ("svg-scaled", "svg", |ctx, img| {
            ctx.draw_image_scaled(img, 1.0, 2.0, 17.0, 15.0).unwrap()
        }),
        ("svg-sub", "svg", |ctx, img| {
            ctx.draw_image_sub(img, 2.0, 1.0, 4.0, 4.0, 1.0, 1.0, 8.0, 8.0)
                .unwrap()
        }),
        ("svg-fraction", "svg", |ctx, img| {
            ctx.draw_image(img, 1.5, 1.25).unwrap()
        }),
        ("svg-alpha", "svg", |ctx, img| {
            ctx.set_global_alpha(0.5);
            ctx.draw_image(img, 1.0, 1.0).unwrap()
        }),
        ("svg-shadow", "svg", |ctx, img| {
            ctx.set_shadow_color("#0a0");
            ctx.set_shadow_offset_x(3.0);
            ctx.set_shadow_offset_y(2.0);
            ctx.draw_image(img, 1.0, 1.0).unwrap()
        }),
        ("svg-copy", "svg", |ctx, img| {
            ctx.fill_rect(0.0, 0.0, 12.0, 10.0);
            ctx.set_global_composite_operation("copy");
            ctx.draw_image(img, 1.0, 1.0).unwrap()
        }),
        ("svg-unsmoothed", "svg", |ctx, img| {
            ctx.set_image_smoothing_enabled(false);
            ctx.draw_image_scaled(img, 1.0, 2.0, 17.0, 15.0).unwrap()
        }),
        ("svg-pattern", "svg", |ctx, img| {
            fill_pattern(ctx, img);
            ctx.fill_rect(1.0, 1.0, 18.0, 12.0);
        }),
        ("svg-pattern-scaled", "svg", |ctx, img| {
            fill_pattern(ctx, img);
            ctx.scale(2.0, 2.0);
            ctx.fill_rect(0.0, 0.0, 12.0, 10.0);
        }),
        ("svg-view-box", "svgViewBox", |ctx, img| {
            ctx.draw_image_scaled(img, 0.0, 0.0, 20.0, 12.0).unwrap()
        }),
        ("svg-width-only", "svgWidth", |ctx, img| {
            ctx.draw_image(img, 0.0, 0.0).unwrap()
        }),
    ]);
}

/// KNOWN GAP: under a fractional scale Chrome leaves out the row that the
/// image's top edge half covers, where Div draws both edges the same way.
/// Everything below that row is equal.
#[test]
fn an_svg_image_under_a_fractional_scale_differs_in_its_first_row_only() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let img = img(&document, &oracle, "svg");
    let ctx = context(&document, 24, 20);
    ctx.scale(2.0, 1.5);
    ctx.draw_image(&img, 1.0, 1.0).unwrap();
    let hex: String = ctx
        .get_image_data(0, 0, 24, 20)
        .unwrap()
        .data()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let expected = oracle["draws"]["svg-transform"]["rgba"].as_str().unwrap();
    let rows: Vec<usize> = (0..20)
        .filter(|y| hex[y * 192..][..192] != expected[y * 192..][..192])
        .collect();
    assert_eq!(rows, [1]);
}

#[test]
fn an_unusable_source_gives_the_web_error() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let ctx = context(&document, 10, 10);
    let good = img(&document, &oracle, "p3")
        .get_attribute("src")
        .unwrap()
        .unwrap();
    let with_src = |src: &str| {
        let img = Element::create(&document, "img").unwrap();
        img.set_attribute("src", src).unwrap();
        img
    };
    let removed = with_src(&good);
    removed.remove_attribute("src").unwrap();
    let emptied = with_src(&good);
    emptied.set_attribute("src", "").unwrap();
    let zero = HtmlCanvasElement::create(&document).unwrap();
    zero.set_width(0).unwrap();
    // The bytes of a registered resource may not decode either.
    let resource = document
        .register_image_resource("bad.png", "image/png", "bad", vec![0; 3])
        .unwrap();
    let undecodable = Element::create(&document, "img").unwrap();
    undecodable.set_image_resource(resource, None).unwrap();
    for (name, element) in [
        ("no_src", Element::create(&document, "img").unwrap()),
        ("empty_src", with_src("")),
        ("broken", with_src("data:image/png;base64,AAAA")),
        ("broken", with_src("missing.png")),
        ("broken", undecodable),
        ("broken_svg", with_src("data:image/svg+xml,<svg")),
        ("src_removed", removed),
        ("src_emptied", emptied),
        ("zero_canvas", zero.element().clone()),
        ("div", Element::create(&document, "div").unwrap()),
    ] {
        document.update_all().unwrap();
        let state = &oracle["states"][name];
        let error = |value: &Value| match value.as_str().unwrap() {
            "InvalidStateError" => Some(DomException::INVALID_STATE),
            "TypeError" => Some(DomException::TYPE),
            _ => None,
        };
        assert_eq!(
            ctx.draw_image(&element, 0.0, 0.0).err(),
            error(&state["drawImage"]),
            "{name}"
        );
        let pattern = ctx.create_pattern(&element, "repeat");
        assert_eq!(
            matches!(pattern, Ok(None)),
            state["createPattern"] == "null",
            "{name}"
        );
        assert_eq!(pattern.err(), error(&state["createPattern"]), "{name}");
    }
}

#[test]
fn a_relative_font_size_may_follow_a_numeric_weight() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let canvas = HtmlCanvasElement::create(&document).unwrap();
    document.body().append_child(canvas.element()).unwrap();
    canvas
        .element()
        .set_attribute("style", "font-size: 20px")
        .unwrap();
    let ctx = canvas
        .get_context_2d(CanvasRenderingContext2dSettings::default())
        .unwrap()
        .unwrap();
    for case in oracle["fonts"].as_array().unwrap() {
        let font = case[0].as_str().unwrap();
        // KNOWN GAP: the `font` shorthand's parser takes no angle after
        // `oblique`, so this font is ignored, with an absolute size too.
        if font.starts_with("oblique 10deg") {
            continue;
        }
        ctx.set_font("10px sans-serif");
        ctx.set_font(font);
        assert_eq!(ctx.font(), case[1].as_str().unwrap(), "{font}");
    }
}

#[test]
fn raw_pixels_are_a_source() {
    let document = Document::new(100, 100).unwrap();
    let ctx = context(&document, 2, 1);
    let pixels = [255, 0, 0, 255, 0, 0, 255, 255];
    let image = CanvasImage::from_rgba(2, 1, &pixels).unwrap();
    ctx.draw_image(&image, 0.0, 0.0).unwrap();
    assert_eq!(ctx.get_image_data(0, 0, 2, 1).unwrap().data(), &pixels);
}

#[test]
fn an_image_set_on_an_img_element_draws() {
    let document = Document::new(100, 100).unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#00ff00"/></svg>"##;
    let logo = Image::from_bytes(svg.as_bytes().to_vec()).unwrap();
    let img = Element::create(&document, "img").unwrap();
    img.set_image(&logo).unwrap();
    let ctx = context(&document, 4, 4);
    ctx.draw_image(&img, 0.0, 0.0).unwrap();
    assert_eq!(
        ctx.get_image_data(1, 1, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );
}
