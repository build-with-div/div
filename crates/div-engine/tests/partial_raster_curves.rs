//! Partial raster and scroll shifts on a page of rounded boxes, borders,
//! shadows and list markers. Skia rasters a rounded rect, a blur or a
//! marker's circle that a clip cuts with other edge pixels than the uncut
//! one, so a retained frame equals a full raster only if every raster cuts
//! these draws as the full raster's tiles do. Each frame here is compared
//! with a full raster byte for byte.

use div_compositor::{Frame, SceneSnapshot, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle};
use div_geometry::ViewportMetrics;

fn element(engine: &mut Engine, parent: NodeHandle, style: &str) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine.set_attribute(node, "style", style).unwrap();
    engine.append_child(parent, node).unwrap();
    node
}

struct Page {
    engine: Engine,
    /// Rounded buttons side by side, inside one tile.
    buttons: Vec<NodeHandle>,
    /// A small box inside a rounded card that crosses a tile edge.
    inner: NodeHandle,
    /// A list item whose colour changes.
    item: NodeHandle,
    /// Small squares, each over the edge of a rounded shape that doesn't
    /// change: the damage is several rects whose bounds hold the shapes.
    squares: Vec<NodeHandle>,
}

/// Rounded cards with borders and shadows down a page that scrolls, of
/// sizes and radii that put their corners on many rows, and a list.
fn page() -> Page {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(1024.0, 700.0, 1.0).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_attribute(
            root,
            "style",
            "display: block; overflow-y: scroll; margin: 0",
        )
        .unwrap();
    let row = element(
        &mut engine,
        root,
        "display: flex; gap: 9.3px; padding: 2.4px 22.37px",
    );
    let buttons = (0..6)
        .map(|index| element(&mut engine, row, &button(index, "#ffffff")))
        .collect();
    let list = element(&mut engine, root, "padding-left: 40px");
    let mut item = root;
    for index in 0..4 {
        item = element(
            &mut engine,
            list,
            &format!(
                "display: list-item; list-style-type: {}; height: 18px; width: 200px; \
                 background: #f4f4f5",
                ["disc", "circle", "square", "disc"][index]
            ),
        );
    }
    let strip = element(&mut engine, root, "position: relative; height: 56px");
    let mut squares = Vec::new();
    for index in 0..6 {
        element(
            &mut engine,
            strip,
            &format!(
                "position: absolute; left: {}px; top: 8.5px; width: 31px; height: {}px; \
                 border-radius: {}px; background: #71717a",
                20.25 + 38.0 * index as f32,
                30.5 + index as f32,
                3 + 2 * index,
            ),
        );
        squares.push(element(&mut engine, strip, &square(index, "#2563eb")));
    }
    let mut inner = root;
    for index in 0..18 {
        let radius = 3 + index * 5 % 17;
        let height = 37 + index * 23 % 61;
        let card = element(
            &mut engine,
            root,
            &format!(
                "margin: {}px 20px 0 {}px; width: {}px; height: {height}px; \
                 border-radius: {radius}px; border: 1px solid #a1a1aa; \
                 background: #fafafa; box-shadow: 0 {}px {}px rgba(0, 0, 0, 0.25)",
                5 + index % 7,
                20 + index * 37 % 90,
                300 + index * 131 % 600,
                1 + index % 3,
                2 + index % 5,
            ),
        );
        if index == 6 {
            inner = element(
                &mut engine,
                card,
                "margin: 4px; width: 60px; height: 10px; background: #2563eb",
            );
        }
    }
    element(&mut engine, root, "height: 900px");
    engine.scene().unwrap();
    Page {
        engine,
        buttons,
        inner,
        item,
        squares,
    }
}

/// Button `index` of the row: each of another width and radius.
fn button(index: usize, background: &str) -> String {
    format!(
        "width: {}px; height: {}px; border-radius: {}px; \
         border: 1px solid #d4d4d8; background: {background}; \
         box-shadow: 0 1px {}px rgba(0, 0, 0, 0.3)",
        19.6 + 5.3 * index as f32,
        27.5 + index as f32,
        2 + 2 * index,
        1 + index % 3,
    )
}

/// Square `index` of the strip, over the left edge of its shape.
fn square(index: usize, background: &str) -> String {
    format!(
        "position: absolute; left: {}px; top: 20px; width: 6px; height: 6px; \
         background: {background}",
        17 + 38 * index,
    )
}

fn full(scene: &SceneSnapshot) -> Frame {
    SoftwareCompositor::default().render(scene).unwrap()
}

fn assert_same(retained: &Frame, full: &Frame, step: &str) {
    if retained.pixels != full.pixels {
        let first = retained
            .pixels
            .iter()
            .zip(&full.pixels)
            .position(|(a, b)| a != b)
            .unwrap();
        let (y, x) = (first / full.stride, first % full.stride / 4);
        panic!("{step}: the retained frame differs from a full raster first at ({x}, {y})");
    }
}

fn set(page: &mut Page, node: NodeHandle, style: &str) {
    page.engine.set_attribute(node, "style", style).unwrap();
}

#[test]
fn rounded_boxes_shadows_and_markers_equal_full_rasters() {
    let mut page = page();
    let mut retained = SoftwareCompositor::default();
    let first = page.engine.scene().unwrap();
    let shown = retained.render(&first).unwrap();
    // The markers are drawn: left of the items, ink on white.
    let ink = (40..120usize)
        .flat_map(|y| (16..40usize).map(move |x| (x, y)))
        .filter(|(x, y)| {
            let at = y * shown.stride + x * 4;
            shown.pixels[at..at + 3] != [255, 255, 255]
        })
        .count();
    assert!(ink > 50, "no list markers: {ink}");
    let root = page.engine.root();
    let mut list_tiles = Vec::new();
    for step in 0..64 {
        let name = match step % 4 {
            // The buttons change at once: several damaged rects in one tile.
            0 => {
                let color = ["#f4f4f5", "#ffffff"][step / 4 % 2];
                for (index, node) in page.buttons.clone().into_iter().enumerate() {
                    set(&mut page, node, &button(index, color));
                }
                "the buttons"
            }
            // Several small rects of damage, each cutting a rounded shape
            // that their bounds hold.
            1 if step % 8 == 1 => {
                let color = ["#16a34a", "#2563eb"][step / 8 % 2];
                for (index, node) in page.squares.clone().into_iter().enumerate() {
                    set(&mut page, node, &square(index, color));
                }
                "the squares"
            }
            // A small change inside a rounded card: its damage cuts the card.
            1 => {
                let width = [60, 64][step / 4 % 2];
                let inner = page.inner;
                set(
                    &mut page,
                    inner,
                    &format!("margin: 4px; width: {width}px; height: 10px; background: #2563eb"),
                );
                "inside a card"
            }
            2 => {
                let color = ["#e4e4e7", "#f4f4f5"][step / 4 % 2];
                let item = page.item;
                set(
                    &mut page,
                    item,
                    &format!(
                        "display: list-item; list-style-type: disc; height: 18px; \
                         width: 200px; background: {color}"
                    ),
                );
                "a list item"
            }
            // Scroll by whole pixels, to positions that put corners on
            // tile edges.
            _ => {
                let y = (step / 4) as f64 * 23.0;
                page.engine.scroll_to(root, 0.0, y).unwrap();
                "scroll"
            }
        };
        let scene = page.engine.scene().unwrap();
        let before = retained.partial_raster_stats().tiles;
        let frame = retained.render(&scene).unwrap();
        assert_same(&frame, &full(&scene), &format!("step {step}, {name}"));
        if name == "a list item" {
            list_tiles.push(retained.partial_raster_stats().tiles - before);
        }
    }
    // A page with list markers keeps its damage known: an item's change
    // rasters the tile or two it lies in, not every tile.
    assert!(list_tiles.iter().all(|tiles| *tiles <= 2), "{list_tiles:?}");
}

/// A shift moves the pixels inside the scroll clip. Its leading and trailing
/// edges can cut through a draw in the middle of a tile, including the
/// partially visible last tile of a viewport.
fn scroll_across_edges(add: impl Fn(&mut Engine, NodeHandle)) {
    for horizontal in [false, true] {
        let (width, height, overflow, spacer) = if horizontal {
            (232.0, 320.0, "overflow-x: scroll", "width: 800px")
        } else {
            (320.0, 232.0, "overflow-y: scroll", "height: 800px")
        };
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
            let mut engine = Engine::new(viewport).unwrap();
            let root = engine.root();
            engine
                .set_attribute(
                    root,
                    "style",
                    format!("display: block; position: relative; {overflow}; margin: 0"),
                )
                .unwrap();
            element(&mut engine, root, &format!("display: block; {spacer}"));
            add(&mut engine, root);
            let mut retained = SoftwareCompositor::default();
            let mut previous = engine.scene().unwrap();
            retained.render(&previous).unwrap();
            for position in (4..=96).step_by(4).chain((0..96).step_by(4).rev()) {
                let d = f64::from(position);
                let (x, y) = if horizontal { (d, 0.0) } else { (0.0, d) };
                engine.scroll_to(root, x, y).unwrap();
                let next = engine.scene().unwrap();
                let step = format!("scale {scale}, scroll ({x}, {y})");
                assert!(
                    next.physical_damage_and_shift_since(&previous).1.is_some(),
                    "{step}"
                );
                let actual = retained.render(&next).unwrap();
                assert_same(&actual, &full(&next), &step);
                previous = next;
            }
        }
    }
}

#[test]
fn paths_crossing_the_scroll_clip_or_moving_inside_tiles_match_full_rasters() {
    scroll_across_edges(|engine, root| {
        let mut svg = |parent, tag: &str, attributes: &[(&str, &str)]| {
            let node = engine
                .create_foreign_element(div_dom::Namespace::Svg, None, tag)
                .unwrap();
            for (name, value) in attributes {
                engine.set_attribute(node, *name, *value).unwrap();
            }
            engine.append_child(parent, node).unwrap();
            node
        };
        // A chevron crosses the upper clip. At 175% scale the arc also
        // changes coverage when shifted seven device pixels within a tile.
        for (position, path) in [
            (
                "left: 12px; top: 64px",
                "M2 4 L8 10 L14 4 L14 7 L8 13 L2 7 Z",
            ),
            (
                "left: 211.609375px; top: 12px",
                "M8 2 A6 6 0 0 1 14 8 L7 14 Z",
            ),
        ] {
            let icon = svg(
                root,
                "svg",
                &[
                    ("style", &format!("position: absolute; {position}")),
                    ("width", "16"),
                    ("height", "16"),
                ],
            );
            svg(
                icon,
                "path",
                &[
                    ("d", path),
                    ("fill", "#444"),
                    ("stroke", "#999"),
                    ("stroke-width", "1.125"),
                    ("stroke-linejoin", "round"),
                ],
            );
        }
    });
}

#[test]
fn rounded_and_polygon_clips_match_full_rasters() {
    scroll_across_edges(|engine, root| {
        let button = element(
            engine,
            root,
            "position: absolute; left: 12px; top: 211.515625px; width: 38px; height: 32px; \
             overflow: hidden; border-radius: 4px",
        );
        element(
            engine,
            button,
            "display: block; width: 40px; height: 36px; background: #2590dc",
        );
        element(
            engine,
            root,
            "position: absolute; left: 58.203125px; top: 162.34375px; width: 38px; height: 32px; \
             clip-path: polygon(3% 9%, 91% 13%, 50% 90%); background: #2590dc",
        );
    });
}

#[test]
fn moving_one_rounded_edge_inside_a_tile_matches_full_rasters() {
    // A second item can force a whole tile repaint and mask a bad copy.
    // At 125% a horizontal move of five device pixels changes coverage
    // at the lower left corner even though both positions fit the tile.
    for clipped in [false, true] {
        scroll_across_edges(|engine, root| {
            let fill = if clipped {
                "overflow: hidden"
            } else {
                "background: #2590dc"
            };
            let node = element(
                engine,
                root,
                &format!(
                    "position: absolute; left: 162.40625px; top: 12px; width: 38px; \
                     height: 32px; border-radius: 4px; {fill}"
                ),
            );
            if clipped {
                element(
                    engine,
                    node,
                    "display: block; width: 40px; height: 36px; background: #2590dc",
                );
            }
        });
    }
}

/// Without the second draw, opacity can be folded into the fill. With
/// both draws, clipping the tile can move the layer's raster origin.
#[test]
fn moving_a_rounded_layer_uses_the_full_tile_origin() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let viewport = ViewportMetrics::from_logical_size(640., 480., scale).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let outer = element(&mut engine, root, "");
        element(
            &mut engine,
            outer,
            "width:8px;height:8px;margin:11px;background:white",
        );
        let mut compositor = SoftwareCompositor::default();
        for (x, y) in [
            (20, 6.5),
            (21, 6.5),
            (22, 6.5),
            (25, 7.5),
            (22, -0.5),
            (228, 244.5),
            (229, 243.5),
            (281, 260.5),
            (282, 260.5),
        ] {
            let style = format!(
                "position:absolute;left:{x}px;top:{y}px;width:36px;height:36px;\
                 background:#2563eb;border-radius:5px;opacity:0.7"
            );
            engine.set_attribute(outer, "style", &style).unwrap();
            let scene = engine.scene().unwrap();
            let frame = compositor.render(&scene).unwrap();
            assert_same(&frame, &full(&scene), &format!("{x},{y} at {scale}"));
            if x == 21 {
                let damage = compositor.last_render_damage().expect("a partial update");
                let area: u32 = damage.iter().map(|r| r.width * r.height).sum();
                assert!(area > 0 && area < 100 * 100, "unexpected damage {damage:?}");
            }
        }
    }
}
