//! A display scale is a zoom of the document (RFC 0011): a page at scale `k`
//! has the pixels and, divided by `k`, the geometry of the same page authored
//! with every length `k` times as long at scale 1.

use div_compositor::{Frame, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{Engine, FontCollection, NodeHandle, ViewportMetrics};
use div_style::{
    parse_literal, parse_style_attribute, BackgroundLayer, BackgroundPosition, BackgroundRepeat,
    BackgroundSize, Color, CssImage, CssLinearGradient, Declaration, GradientColorSpace,
    GradientStop, GradientStopPosition, Length, LengthValue, RendererStyleValue, Style, StyleColor,
    StyleProperty, StyleValue, Transform2D,
};

const SCALES: [f64; 4] = [1.25, 1.5, 2.0, 3.0];

struct Page {
    engine: Engine,
    nodes: Vec<NodeHandle>,
    /// Multiplies every authored length.
    unit: f64,
}

impl Page {
    fn new(unit: f64, scale: f64) -> Self {
        let viewport =
            ViewportMetrics::from_logical_size(400.0 * unit, 304.0 * unit, scale).unwrap();
        let engine =
            Engine::new_with_font_collection(viewport, FontCollection::deterministic_test())
                .unwrap();
        Self {
            engine,
            nodes: Vec::new(),
            unit,
        }
    }

    /// Adds a block. `<number>u` is that many CSS pixels of the original page.
    fn block(&mut self, parent: Option<usize>, style: &str) -> usize {
        self.element(parent, ElementTag::Div, style)
    }

    /// Adds an element of any kind, like [`Page::block`].
    fn element(&mut self, parent: Option<usize>, tag: ElementTag, style: &str) -> usize {
        let node = self.engine.create_native_element(tag).unwrap();
        let parent = parent.map_or(self.engine.root(), |index| self.nodes[index]);
        self.engine.append_child(parent, node).unwrap();
        self.declare(node, style);
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn declare(&mut self, node: NodeHandle, style: &str) {
        for declaration in style.split(';').filter(|text| !text.trim().is_empty()) {
            let (name, value) = declaration.split_once(':').unwrap();
            // Border widths are stored as whole numbers of pixels.
            let suffix = if name.contains("border-") { "" } else { "px" };
            let value: Vec<String> = value
                .split_whitespace()
                .map(|word| self.word(word, suffix))
                .collect();
            let property = StyleProperty::from_css_name(name.trim()).unwrap();
            let value = parse_literal(property, &value.join(" "))
                .unwrap_or_else(|error| panic!("{declaration}: {error:?}"));
            self.engine.set_property(node, property, value).unwrap();
        }
    }

    fn word(&self, word: &str, suffix: &str) -> String {
        match word.strip_suffix('u').map(str::parse::<f64>) {
            Some(Ok(number)) => format!("{}{suffix}", number * self.unit),
            _ => word.to_owned(),
        }
    }

    fn text(&mut self, parent: usize, text: &str) {
        let node = self.engine.create_text(text).unwrap();
        self.engine.append_child(self.nodes[parent], node).unwrap();
    }

    fn frame(&mut self) -> Frame {
        let scene = self.engine.scene().unwrap();
        SoftwareCompositor::default().render(&scene).unwrap()
    }
}

/// Boxes at fractional positions, borders, a radius, a gradient of clips and
/// a scrolled scroller, with nothing that depends on a font.
fn boxes(unit: f64, scale: f64) -> Page {
    let mut page = Page::new(unit, scale);
    let outer = page.block(
        None,
        "display: block; width: 251.3u; height: 120.7u; margin-left: 7.3u; padding-top: 3.1u; \
         background-color: #d0e0f0",
    );
    page.block(
        Some(outer),
        "display: block; width: 33%; height: 20.4u; margin-left: 5.7u; background-color: #aa3322",
    );
    page.block(
        Some(outer),
        "display: block; width: 90u; height: 32u; margin-top: 4.3u; border-top-width: 4u; \
         border-top-style: solid; border-top-color: #112233; border-left-width: 8u; \
         border-left-style: solid; border-left-color: #446688; opacity: 0.5; \
         background-color: #22aa33",
    );
    let scroller = page.block(
        None,
        "display: block; width: 140u; height: 100u; margin-top: 10.6u; margin-left: 12u; \
         overflow: hidden; background-color: #eeeeee",
    );
    page.block(
        Some(scroller),
        "display: block; width: 300.5u; height: 60.2u; background-color: #3366cc",
    );
    page.block(
        Some(scroller),
        "display: block; width: 80u; height: 220.9u; background-color: #cc9900",
    );
    page
}

#[test]
fn a_scaled_page_has_the_pixels_of_the_page_authored_at_that_size() {
    for scale in SCALES {
        let mut scaled = boxes(1.0, scale);
        let mut authored = boxes(scale, 1.0);
        for page in [&mut scaled, &mut authored] {
            let (scroller, unit) = (page.nodes[3], page.unit);
            page.engine
                .scroll_to(scroller, 24.0 * unit, 40.0 * unit)
                .unwrap();
        }
        let (scaled, authored) = (scaled.frame(), authored.frame());
        assert_eq!(
            (scaled.width, scaled.height),
            (authored.width, authored.height)
        );
        let differing = scaled
            .pixels
            .chunks(4)
            .zip(authored.pixels.chunks(4))
            .filter(|(left, right)| left != right)
            .count();
        assert_eq!(differing, 0, "pixels differ at {scale}");
        assert_eq!(scaled.viewport.device_scale_factor(), scale);
    }
}

#[test]
fn geometry_is_reported_in_css_pixels() {
    for scale in SCALES {
        let mut scaled = boxes(1.0, scale);
        let mut authored = boxes(scale, 1.0);
        for page in [&mut scaled, &mut authored] {
            let text = page.block(None, "display: block; width: 200u; font-size: 16u");
            page.text(text, "device pixels");
        }
        for index in 0..scaled.nodes.len() {
            let css = scaled.engine.bounds(scaled.nodes[index]).unwrap().unwrap();
            let device = authored
                .engine
                .bounds(authored.nodes[index])
                .unwrap()
                .unwrap();
            for (css, device) in [
                (css.x, device.x),
                (css.y, device.y),
                (css.width, device.width),
                (css.height, device.height),
            ] {
                assert_eq!(css, device * (1.0 / scale as f32), "{index} at {scale}");
            }
        }
        let (left, right) = (scaled.nodes[3], authored.nodes[3]);
        let css = scaled.engine.scroll_metrics(left).unwrap().unwrap();
        let device = authored.engine.scroll_metrics(right).unwrap().unwrap();
        assert_eq!(css.scroll_height, device.scroll_height / scale);
        assert_eq!(css.client_width, device.client_width / scale);
        // The same point hits the same node, on and beside the boxes.
        for (x, y) in [(8.0, 4.0), (100.0, 60.0), (300.0, 40.0), (150.0, 200.0)] {
            let scaled_hit = scaled.engine.hit_test(x, y).unwrap();
            let authored_hit = authored
                .engine
                .hit_test((f64::from(x) * scale) as f32, (f64::from(y) * scale) as f32)
                .unwrap();
            let index =
                |nodes: &[NodeHandle], hit| nodes.iter().position(|node| Some(*node) == hit);
            assert_eq!(
                index(&scaled.nodes, scaled_hit),
                index(&authored.nodes, authored_hit),
                "({x}, {y}) at {scale}"
            );
        }
    }
}

#[test]
fn scroll_offsets_rest_on_device_pixels() {
    let mut page = boxes(1.0, 1.25);
    let scroller = page.nodes[3];
    // 50 CSS pixels are 62.5 device pixels, which rest on 63.
    page.engine.scroll_to(scroller, 50.0, 0.0).unwrap();
    let expected = (f64::from(50.4_f32), 0.0);
    assert_eq!(page.engine.scroll_offset(scroller).unwrap(), expected);
}

#[test]
fn styles_are_read_in_css_pixels() {
    let mut page = boxes(1.0, 1.5);
    let node = page.nodes[0];
    page.engine.scene().unwrap();
    let style = page.engine.computed_style(node).unwrap();
    assert_eq!(style.width, div_style::Length::px(251.3));
    assert_eq!(style.font_size, 16.0);
}

/// Moving a window to another display lays the page out again, as if it had
/// been created there.
#[test]
fn a_new_scale_equals_a_page_created_at_that_scale() {
    let mut page = boxes(1.0, 1.0);
    page.frame();
    for scale in [1.5, 2.0, 1.25, 1.0] {
        page.engine
            .set_viewport(ViewportMetrics::from_logical_size(400.0, 304.0, scale).unwrap())
            .unwrap();
        assert_eq!(
            page.frame().pixels,
            boxes(1.0, scale).frame().pixels,
            "{scale}"
        );
    }
}

/// The content of a closed `details` is not rendered (HTML, "The details and
/// summary elements"), text controls with a measured size included.
#[test]
fn a_text_control_in_a_closed_details_is_hidden_at_any_scale() {
    for scale in [1.0, 1.25, 2.0] {
        for tag in [ElementTag::Input, ElementTag::TextArea] {
            let mut page = Page::new(1.0, scale);
            let details = page.element(None, ElementTag::Details, "display: block; width: 300u");
            let details_handle = page.nodes[details];
            let summary = "display: block; height: 20u; background-color: #d0e0f0";
            page.element(Some(details), ElementTag::Summary, summary);
            let without = page.frame().pixels;

            let control = "display: block; width: 100u; height: 40u; background-color: #aa3322";
            let control = page.element(Some(details), tag, control);
            assert_eq!(page.frame().pixels, without, "{tag:?} at {scale}");
            let control = Some(page.nodes[control]);
            assert_ne!(page.engine.hit_test(50.0, 40.0).unwrap(), control);

            page.engine
                .set_attribute(details_handle, "open", "")
                .unwrap();
            assert_ne!(page.frame().pixels, without, "{tag:?} at {scale}");
            assert_eq!(page.engine.hit_test(50.0, 40.0).unwrap(), control);

            page.engine
                .remove_attribute(details_handle, "open")
                .unwrap();
            assert_eq!(page.frame().pixels, without, "{tag:?} at {scale}");
        }
    }
}

/// A gradient from the top to the bottom.
fn gradient(repeating: bool, stops: &[(Color, GradientStopPosition)]) -> BackgroundLayer {
    BackgroundLayer::new(CssImage::LinearGradient(CssLinearGradient {
        angle_degrees: 180.0,
        corner_direction: None,
        repeating,
        color_space: GradientColorSpace::Srgb,
        stops: stops
            .iter()
            .map(|(color, position)| GradientStop {
                color: StyleColor::Resolved(*color),
                position: position.clone(),
            })
            .collect(),
    }))
}

/// Background layers whose sizes, positions and stops are pixel lengths,
/// each `unit` times as long.
fn pixel_layers(unit: f64) -> [BackgroundLayer; 3] {
    let length = |value: f64| Length::px((value * unit) as f32);
    let px = |value: f64| GradientStopPosition::Px((value * unit) as f32);
    let half = || GradientStopPosition::Percent(50.0);
    let mut tiled = gradient(false, &[(Color::RED, half()), (Color::BLUE, half())]);
    tiled.size = BackgroundSize::Explicit(length(20.0), length(24.0));
    let mut placed = gradient(
        false,
        &[
            (Color::RED, px(0.0)),
            (Color::RED, px(8.0)),
            (Color::BLUE, px(8.0)),
        ],
    );
    placed.size = BackgroundSize::Explicit(length(40.0), length(40.0));
    placed.position_x = BackgroundPosition::Length(length(12.0));
    placed.position_y = BackgroundPosition::Length(length(8.0));
    placed.repeat_x = BackgroundRepeat::NoRepeat;
    placed.repeat_y = BackgroundRepeat::NoRepeat;
    let striped = gradient(
        true,
        &[
            (Color::BLACK, px(0.0)),
            (Color::BLACK, px(8.0)),
            (Color::WHITE, px(8.0)),
            (Color::WHITE, px(16.0)),
        ],
    );
    [tiled, placed, striped]
}

/// A modal dialog whose `::backdrop` has `declarations` and `layer`.
fn backdrop(
    unit: f64,
    scale: f64,
    declarations: &str,
    layer: Option<BackgroundLayer>,
) -> (Page, NodeHandle) {
    let mut page = Page::new(unit, scale);
    let root = page.engine.root();
    let rem = StyleValue::from(LengthValue::px((10.0 * unit) as f32));
    page.engine
        .set_property(root, StyleProperty::FontSize, rem)
        .unwrap();
    let dialog = page
        .engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    page.engine.append_child(root, dialog).unwrap();
    // The default border is 3px in both pages, whatever `unit` is.
    page.declare(
        dialog,
        "width: 40u; height: 30u; font-size: 16u; background-color: #22aa33;          border-top-width: 0; border-right-width: 0; border-bottom-width: 0; border-left-width: 0",
    );
    let parsed = parse_style_attribute(declarations);
    assert!(parsed.dropped.is_empty(), "{:?}", parsed.dropped);
    let mut style: Style = parsed
        .declarations
        .into_iter()
        .map(|declaration| Declaration {
            property: declaration.property,
            value: declaration.value,
        })
        .collect();
    if let Some(layer) = layer {
        style = style.background_layers(vec![layer]);
    }
    page.engine.set_backdrop_style(dialog, &style).unwrap();
    page.engine.show_modal(dialog).unwrap();
    (page, dialog)
}

#[test]
fn a_backdrop_scales_its_font_relative_box() {
    let declarations = "left: 1em; top: 2rem; right: auto; bottom: auto; width: 10em; \
                        height: 12rem; background-color: #aa3322";
    for scale in SCALES {
        let (mut page, dialog) = backdrop(1.0, scale, declarations, None);
        let (mut authored, _) = backdrop(scale, 1.0, declarations, None);
        assert!(page.frame().pixels == authored.frame().pixels, "at {scale}");
        // The style is read, and a press lands, in CSS pixels: the box is
        // 160 by 120 at (16, 20).
        let style = page.engine.backdrop_style(dialog).unwrap().unwrap();
        assert_eq!(style.font_size, 16.0);
        assert_eq!(style.width, Length::px(160.0));
        assert_eq!(style.height, Length::px(120.0));
        for (x, y, hit) in [
            (17.0, 21.0, true),
            (175.0, 139.0, true),
            (15.0, 21.0, false),
            (177.0, 30.0, false),
            (30.0, 141.0, false),
        ] {
            let target = page.engine.hit_test(x, y).unwrap();
            assert_eq!(target == Some(dialog), hit, "({x}, {y}) at {scale}");
        }
    }
}

/// Sizes, positions and gradient stops of the layers.
#[test]
fn a_backdrop_scales_the_lengths_of_its_background_layers() {
    let clear = "background-color: transparent";
    for scale in SCALES {
        let without = backdrop(1.0, scale, clear, None).0.frame().pixels;
        let layers = pixel_layers(1.0).into_iter().zip(pixel_layers(scale));
        for (index, (layer, long)) in layers.enumerate() {
            let pixels = backdrop(1.0, scale, clear, Some(layer)).0.frame().pixels;
            let authored = backdrop(scale, 1.0, clear, Some(long)).0.frame().pixels;
            assert!(pixels != without, "layer {index} is painted at {scale}");
            assert!(pixels == authored, "layer {index} at {scale}");
        }
    }
}

/// A new transform is compared with the old one in the same pixels: at scale
/// 2 the old 20 CSS pixels are not the new 20 device pixels.
#[test]
fn a_renderer_transform_replaces_one_of_equal_device_pixels() {
    let translate = |x: f32| {
        RendererStyleValue::Transform(Transform2D {
            e: x,
            ..Transform2D::IDENTITY
        })
    };
    for scale in SCALES {
        let mut page = Page::new(1.0, scale);
        page.block(
            None,
            "display: block; width: 10u; height: 10u; background-color: #aa3322",
        );
        let node = page.nodes[0];
        let old = 10.0 * scale as f32;
        page.engine
            .set_renderer_style(node, translate(old))
            .unwrap();
        let before = page.frame().pixels;
        assert_eq!(page.engine.hit_test(old + 9.0, 5.0).unwrap(), Some(node));

        page.engine
            .set_renderer_style(node, translate(10.0))
            .unwrap();
        assert_ne!(page.frame().pixels, before, "{scale}");
        assert_eq!(page.engine.hit_test(11.0, 5.0).unwrap(), Some(node));
        assert_ne!(
            page.engine.hit_test(old + 9.0, 5.0).unwrap(),
            Some(node),
            "{scale}"
        );
    }
}
