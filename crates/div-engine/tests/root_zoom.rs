//! A display scale is a zoom of the document (RFC 0011): a page at scale `k`
//! has the pixels and, divided by `k`, the geometry of the same page authored
//! with every length `k` times as long at scale 1.

use div_compositor::{Frame, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{Engine, FontCollection, NodeHandle, ViewportMetrics};
use div_style::{parse_literal, StyleProperty};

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
        let node = self.engine.create_native_element(ElementTag::Div).unwrap();
        let parent = parent.map_or(self.engine.root(), |index| self.nodes[index]);
        self.engine.append_child(parent, node).unwrap();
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
        self.nodes.push(node);
        self.nodes.len() - 1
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
