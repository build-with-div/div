//! `<canvas>` paint against pinned Chromium 147: the 29 pages of
//! `tests/fidelity/fixtures/canvas-element-v1/pages.txt` at device scales 1,
//! 1.25, 1.5 and 2 must match byte for byte, except the named gaps below.

use std::path::PathBuf;

use div_compositor::SoftwareCompositor;
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::{
    BackgroundPosition, Color, Length, ObjectFit, ObjectPosition, RendererStyleValue, StyleValue,
};

const SCALES: [(&str, f64); 4] = [("1", 1.0), ("1.25", 1.25), ("1.5", 1.5), ("2", 2.0)];

/// Pages whose box background is visible, which a plain `<div>` also gets
/// wrong at a fractional device scale until RFC 0011.
const FRACTIONAL_BACKGROUND: [&str; 10] = [
    "bg-div",
    "bg-img",
    "bg-canvas-none",
    "bg-canvas-2d",
    "fit-contain",
    "fit-none",
    "fit-scale-down",
    "fit-scale-down-large",
    "position-length",
    "position-percent",
];

/// Transformed pages, which a plain `<div>` also gets wrong at a fractional
/// device scale until RFC 0011.
const FRACTIONAL_TRANSFORM: [&str; 7] = [
    "bg-div-t",
    "bg-img-t",
    "bg-canvas-none-t",
    "bg-canvas-2d-t",
    "bg-canvas-drawn-t",
    "content-edge-t",
    "opaque-drawn-t",
];

/// Chrome fills an undrawn `alpha: false` canvas black only over whole device
/// pixels inside the box's anti-aliased background edge; Div draws the black
/// as a bitmap, so the edge pixels differ off the pixel grid.
const UNDRAWN_OPAQUE_EDGE: &str =
    "an undrawn opaque canvas's black at a box edge off the pixel grid";

/// Why Div does not match this page at this scale yet. Every other page must
/// match exactly, and a gap that starts matching fails the test, so its entry
/// has to be removed.
fn known_gap(page: &str, scale: &str) -> Option<&'static str> {
    let fractional = matches!(scale, "1.25" | "1.5");
    match page {
        "render-pixelated" => Some("Div has no `image-rendering` property"),
        "opaque-undrawn-t" => Some(UNDRAWN_OPAQUE_EDGE),
        "opaque-undrawn" if fractional => Some(UNDRAWN_OPAQUE_EDGE),
        "bg-img-t" if !fractional => Some("a transformed `<img>`'s background edge (engine)"),
        _ if fractional && FRACTIONAL_BACKGROUND.contains(&page) => {
            Some("box background at a fractional scale (RFC 0011)")
        }
        _ if fractional && FRACTIONAL_TRANSFORM.contains(&page) => {
            Some("transform at a fractional scale (RFC 0011)")
        }
        _ => None,
    }
}

struct Draw {
    color: String,
    rect: [f64; 4],
}

struct Page {
    name: String,
    element: String,
    attributes: Vec<(String, String)>,
    context: String,
    draws: Vec<Draw>,
    style: String,
}

fn evidence() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fidelity/fixtures/canvas-element-v1")
}

fn pages() -> Vec<Page> {
    let text = std::fs::read_to_string(evidence().join("pages.txt")).unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let parts: Vec<&str> = line.splitn(6, '|').map(str::trim).collect();
            let attributes = parts[2]
                .split_whitespace()
                .map(|attribute| {
                    let (name, value) = attribute.split_once('=').unwrap();
                    (name.to_owned(), value.to_owned())
                })
                .collect();
            let draws = parts[4]
                .split(';')
                .map(str::trim)
                .filter(|call| !call.is_empty())
                .map(|call| {
                    let fields: Vec<&str> = call.split_whitespace().collect();
                    let number = |index: usize| fields[index].parse::<f64>().unwrap();
                    Draw {
                        color: fields[0].to_owned(),
                        rect: [number(1), number(2), number(3), number(4)],
                    }
                })
                .collect();
            Page {
                name: parts[0].to_owned(),
                element: parts[1].to_owned(),
                attributes,
                context: parts[3].to_owned(),
                draws,
                style: parts[5].to_owned(),
            }
        })
        .collect()
}

fn transparent_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 40, 30);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0; 40 * 30 * 4]).unwrap();
    writer.finish().unwrap();
    bytes
}

fn build(engine: &mut Engine, page: &Page) -> NodeHandle {
    match page.element.as_str() {
        "div" => engine.create_element(ElementTag::Div).unwrap(),
        "img" => {
            let node = engine.create_element(ElementTag::Image).unwrap();
            let image =
                engine.register_image_resource("t.png", "image/png", "t", transparent_png());
            engine
                .set_image_resource(node, image, Some((40.0, 30.0)))
                .unwrap();
            node
        }
        "canvas" => {
            let node = engine.create_element(ElementTag::Canvas).unwrap();
            for (name, value) in &page.attributes {
                engine
                    .set_attribute(node, name.as_str(), value.as_str())
                    .unwrap();
            }
            node
        }
        other => panic!("unknown element {other}"),
    }
}

/// Applies an `object-fit` or `object-position` declaration. Returns whether
/// `declaration` was one.
fn apply_object_style(engine: &mut Engine, node: NodeHandle, declaration: &str) -> bool {
    let value = match declaration.split_once(':') {
        Some(("object-fit", fit)) => RendererStyleValue::ObjectFit(match fit {
            "fill" => ObjectFit::Fill,
            "contain" => ObjectFit::Contain,
            "cover" => ObjectFit::Cover,
            "none" => ObjectFit::None,
            "scale-down" => ObjectFit::ScaleDown,
            other => panic!("object-fit {other}"),
        }),
        Some(("object-position", position)) => {
            let axis = |text: &str| match text.strip_suffix('%') {
                Some(percent) => BackgroundPosition::Percent(percent.parse().unwrap()),
                None => BackgroundPosition::Length(Length::px(
                    text.trim_end_matches("px").parse().unwrap(),
                )),
            };
            let (x, y) = position.split_once(' ').unwrap();
            RendererStyleValue::ObjectPosition(ObjectPosition {
                x: axis(x),
                y: axis(y),
            })
        }
        _ => return false,
    };
    engine
        .set_property(node, value.property(), StyleValue::Renderer(value))
        .unwrap();
    true
}

fn render(page: &Page, scale: f64) -> (u32, u32, Vec<u8>) {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(120.0, 80.0, scale).unwrap()).unwrap();
    let root = engine.root();
    let white = RendererStyleValue::BackgroundColor(Color::WHITE);
    engine
        .set_property(root, white.property(), StyleValue::Renderer(white))
        .unwrap();
    let node = build(&mut engine, page);
    engine.append_child(root, node).unwrap();
    // Div has no `background` shorthand, and its style attribute does not
    // parse `object-fit` or `object-position`, so those are set directly.
    let style = page
        .style
        .split(';')
        .filter(|declaration| !apply_object_style(&mut engine, node, declaration))
        .collect::<Vec<_>>()
        .join(";")
        .replace("background:", "background-color:");
    // Chromium's UA sheet clips replaced elements.
    let style = if page.element == "div" {
        style
    } else {
        format!("overflow:clip;{style}")
    };
    engine.set_attribute(node, "style", style).unwrap();
    // `image-rendering` is the named `render-pixelated` gap.
    let dropped = engine.dropped_style_declarations(node).unwrap();
    assert!(
        dropped
            .iter()
            .all(|d| d.text.starts_with("image-rendering")),
        "{}: {dropped:?}",
        page.name
    );
    if page.context != "none" {
        let alpha = page.context == "2d";
        let context = engine.canvas_context_2d(node, alpha).unwrap().unwrap();
        for draw in &page.draws {
            context.set_fill_style(&draw.color);
            let [x, y, width, height] = draw.rect;
            context.fill_rect(x, y, width, height);
        }
        engine.commit_canvas_frame(node).unwrap();
    }
    let frame = SoftwareCompositor::default()
        .render(&engine.scene().unwrap())
        .unwrap();
    assert_eq!(frame.stride, frame.width as usize * 4);
    (frame.width, frame.height, frame.pixels)
}

fn oracle(page: &str, scale: &str) -> (u32, u32, Vec<u8>) {
    let platform = if cfg!(windows) { "windows" } else { "linux" };
    let path = evidence()
        .join(format!("chromium-{platform}"))
        .join(format!("{page}-{scale}.png"));
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    pixels.truncate(info.buffer_size());
    (info.width, info.height, pixels)
}

#[test]
fn pages_match_chromium_byte_for_byte() {
    let pages = pages();
    assert_eq!(pages.len(), 29);
    let mut failures = Vec::new();
    for page in &pages {
        for (label, scale) in SCALES {
            let (width, height, actual) = render(page, scale);
            let (oracle_width, oracle_height, expected) = oracle(&page.name, label);
            assert_eq!(
                (width, height),
                (oracle_width, oracle_height),
                "{} at {label}",
                page.name
            );
            let mut differing = 0_usize;
            let mut first = None;
            for (index, (a, e)) in actual
                .chunks_exact(4)
                .zip(expected.chunks_exact(4))
                .enumerate()
            {
                if a != e {
                    differing += 1;
                    first.get_or_insert((
                        index % width as usize,
                        index / width as usize,
                        a.to_vec(),
                        e.to_vec(),
                    ));
                }
            }
            match (known_gap(&page.name, label), differing) {
                (None, 0) => {}
                (Some(_), 1..) => {}
                (None, _) => failures.push(format!(
                    "{} at {label}: {differing} pixels, first {first:?} (x, y, div, chromium)",
                    page.name
                )),
                (Some(reason), 0) => failures.push(format!(
                    "{} at {label} now matches: remove its gap ({reason})",
                    page.name
                )),
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
