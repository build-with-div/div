//! Partial raster (RFC 0006 A2): a compositor that keeps its last frame
//! rasters only the tiles a change damages, and its frame equals a full
//! raster byte for byte.

use div_compositor::{Frame, SceneSnapshot, SoftwareCompositor};
use div_dom::{ElementTag, ScrollBarLook};
use div_engine::{Engine, NodeHandle, PointerEventKind};
use div_geometry::{Length, ViewportMetrics};
use div_style::{Color, Display, Overflow, RendererStyleValue};

fn block(engine: &mut Engine, parent: NodeHandle, w: f32, h: f32, color: Color) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    for value in [
        RendererStyleValue::Display(Display::Block),
        RendererStyleValue::Width(Length::px(w)),
        RendererStyleValue::Height(Length::px(h)),
        RendererStyleValue::BackgroundColor(color),
    ] {
        engine.set_renderer_style(node, value).unwrap();
    }
    engine.append_child(parent, node).unwrap();
    node
}

struct Page {
    engine: Engine,
    boxes: Vec<NodeHandle>,
    scroller: NodeHandle,
}

/// A page larger than one untiled layer, with a nested scroller and
/// translucent boxes. With `root_scrolls`, the root's scrollbar is a
/// viewport control drawn over the tiles.
/// Where the page has a dithered gradient: nowhere, on an opaque box, or
/// on a box with opacity, inside its layer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gradient {
    None,
    Plain,
    InLayer,
}

fn page(width: f64, height: f64, scale: f64, root_scrolls: bool) -> Page {
    page_with(width, height, scale, root_scrolls, Gradient::Plain)
}

fn page_with(width: f64, height: f64, scale: f64, root_scrolls: bool, gradient: Gradient) -> Page {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(width, height, scale).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
        .unwrap();
    if root_scrolls {
        engine
            .set_renderer_style(root, RendererStyleValue::OverflowY(Overflow::Scroll))
            .unwrap();
    }
    // A sticky header stays at the top of the root scroller while the
    // content scrolls under it; it is translucent, so the pixels under it
    // show through.
    let sticky = block(
        &mut engine,
        root,
        400.0,
        24.0,
        Color::from_rgba8(30, 160, 90, 200),
    );
    for value in [
        RendererStyleValue::Position(div_style::Position::Sticky),
        RendererStyleValue::Top(Length::px(0.0)),
    ] {
        engine.set_renderer_style(sticky, value).unwrap();
    }
    let mut boxes = Vec::new();
    for i in 0..12u8 {
        let color = Color::from_rgba8(20 * i, 140, 255 - 20 * i, 255);
        let node = block(&mut engine, root, 90.0 + 37.0 * f32::from(i), 61.0, color);
        if i % 3 == 1 {
            engine
                .set_renderer_style(node, RendererStyleValue::Opacity(0.6))
                .unwrap();
        }
        if i % 4 == 2 {
            engine
                .set_renderer_style(node, RendererStyleValue::MarginLeft(Length::px(13.5)))
                .unwrap();
        }
        if i % 5 == 0 {
            // A blurred shadow reaches past its box and into the next
            // tiles; a tile clipped to part of it must blur the same.
            engine
                .set_renderer_style(
                    node,
                    RendererStyleValue::BoxShadow(vec![div_style::BoxShadow {
                        offset_x: 3.0,
                        offset_y: 4.0,
                        blur_radius: 11.0,
                        spread_radius: 1.5,
                        color: Color::from_rgba8(0, 0, 0, 140),
                        inset: false,
                    }]),
                )
                .unwrap();
        }
        // Box 7 has opacity, box 8 doesn't.
        let gradient_box = match gradient {
            Gradient::None => None,
            Gradient::Plain => Some(8),
            Gradient::InLayer => Some(7),
        };
        if gradient_box == Some(i) {
            // A shallow gradient image is dithered: each pixel's dither
            // depends on where it lies.
            use div_style::{
                BackgroundLayer, CssImage, CssLinearGradient, GradientColorSpace, GradientStop,
                GradientStopPosition, StyleColor,
            };
            let stop = |color, percent| GradientStop {
                color: StyleColor::Resolved(color),
                position: GradientStopPosition::Percent(percent),
            };
            engine
                .set_renderer_style(
                    node,
                    RendererStyleValue::BackgroundLayers(vec![BackgroundLayer::new(
                        CssImage::LinearGradient(CssLinearGradient {
                            angle_degrees: 90.0,
                            corner_direction: None,
                            repeating: false,
                            color_space: GradientColorSpace::Srgb,
                            stops: vec![
                                stop(Color::from_rgba8(120, 130, 140, 255), 0.0),
                                stop(Color::from_rgba8(124, 133, 141, 255), 100.0),
                            ],
                        }),
                    )]),
                )
                .unwrap();
        }
        if i % 3 == 0 {
            let text = engine
                .create_text("Partial raster: tiles show what changed")
                .unwrap();
            engine.append_child(node, text).unwrap();
        }
        boxes.push(node);
    }
    // A fixed box stays where it is while the content scrolls under it.
    let fixed = block(
        &mut engine,
        root,
        70.0,
        30.0,
        Color::from_rgba8(250, 200, 0, 220),
    );
    for value in [
        RendererStyleValue::Position(div_style::Position::Fixed),
        RendererStyleValue::Top(Length::px(9.0)),
        RendererStyleValue::Left(Length::px(301.0)),
    ] {
        engine.set_renderer_style(fixed, value).unwrap();
    }
    let scroller = block(&mut engine, root, 300.0, 120.0, Color::WHITE);
    engine
        .set_renderer_style(scroller, RendererStyleValue::OverflowY(Overflow::Scroll))
        .unwrap();
    block(&mut engine, scroller, 250.0, 40.0, Color::RED);
    block(&mut engine, scroller, 250.0, 400.0, Color::BLUE);
    engine.scene().unwrap();
    Page {
        engine,
        boxes,
        scroller,
    }
}

fn set(page: &mut Page, index: usize, value: RendererStyleValue) {
    let node = page.boxes[index];
    page.engine.set_renderer_style(node, value).unwrap();
}

type Change = (&'static str, fn(&mut Page));

const CHANGES: &[Change] = &[
    ("background", |p| {
        set(p, 3, RendererStyleValue::BackgroundColor(Color::BLACK))
    }),
    ("opacity", |p| set(p, 4, RendererStyleValue::Opacity(0.25))),
    ("margin", |p| {
        set(p, 6, RendererStyleValue::MarginLeft(Length::px(41.25)))
    }),
    ("append", |p| {
        let parent = p.boxes[9];
        block(
            &mut p.engine,
            parent,
            11.0,
            9.0,
            Color::from_rgba8(30, 60, 200, 255),
        );
    }),
    ("nested scroll", |p| {
        let node = p.scroller;
        p.engine.scroll_to(node, 0.0, 37.0).unwrap();
    }),
    ("root scroll", |p| {
        let root = p.engine.root();
        // A root that does not scroll ignores this.
        let _ = p.engine.scroll_to(root, 0.0, 29.0);
    }),
    // Whole pixels at 1x and 2x, so a page without dither shifts; at 1.25
    // 45 is not.
    ("root scroll down 40", |p| {
        let root = p.engine.root();
        let _ = p.engine.scroll_to(root, 0.0, 69.0);
    }),
    ("root scroll up 24", |p| {
        let root = p.engine.root();
        let _ = p.engine.scroll_to(root, 0.0, 45.0);
    }),
    ("display none", |p| {
        set(p, 1, RendererStyleValue::Display(Display::None))
    }),
    ("width", |p| {
        set(p, 11, RendererStyleValue::Width(Length::px(17.0)))
    }),
    ("remove", |p| {
        let node = p.boxes[5];
        p.engine.remove(node).unwrap();
    }),
];

fn full(scene: &SceneSnapshot) -> Frame {
    SoftwareCompositor::default().render(scene).unwrap()
}

fn assert_same(partial: &Frame, full: &Frame, step: &str) {
    assert_eq!(
        (partial.width, partial.height, partial.stride),
        (full.width, full.height, full.stride),
        "{step}"
    );
    if partial.pixels != full.pixels {
        let first = partial
            .pixels
            .iter()
            .zip(&full.pixels)
            .position(|(a, b)| a != b)
            .unwrap();
        let (y, x) = (first / full.stride, first % full.stride / 4);
        panic!("{step}: the partial frame differs from the full raster first at ({x}, {y})");
    }
    assert_eq!(partial.scene_generation, full.scene_generation, "{step}");
}

/// What a presenter shows after it copies the frame `retained` last
/// returned into a buffer holding the frame before it (RFC 0006 A3): only
/// the rects of `last_render_damage`, or the whole frame without them.
/// Returns whether the copy was partial.
fn present(buffer: &mut Frame, retained: &SoftwareCompositor, frame: &Frame) -> bool {
    let Some(damage) = retained.last_render_damage() else {
        *buffer = frame.clone();
        return false;
    };
    assert_eq!(
        (buffer.width, buffer.height, buffer.stride),
        (frame.width, frame.height, frame.stride)
    );
    for rect in damage {
        assert!(rect.x + rect.width <= frame.width && rect.y + rect.height <= frame.height);
        for y in rect.y as usize..(rect.y + rect.height) as usize {
            let start = y * frame.stride + rect.x as usize * 4;
            let end = start + rect.width as usize * 4;
            buffer.pixels[start..end].copy_from_slice(&frame.pixels[start..end]);
        }
    }
    buffer.scene_generation = frame.scene_generation;
    true
}

/// Runs every change on one page, rendering each scene through a retained
/// compositor and a fresh one, and presenting each retained frame with its
/// damage. Returns the retained compositor, the tiles each change rastered
/// again, the pixels each change rastered again and how many frames were
/// presented partially.
fn run(
    width: f64,
    height: f64,
    scale: f64,
    root_scrolls: bool,
) -> (SoftwareCompositor, Vec<u64>, Vec<u64>, usize) {
    run_with(width, height, scale, root_scrolls, Gradient::Plain)
}

fn run_with(
    width: f64,
    height: f64,
    scale: f64,
    root_scrolls: bool,
    gradient: Gradient,
) -> (SoftwareCompositor, Vec<u64>, Vec<u64>, usize) {
    let mut page = page_with(width, height, scale, root_scrolls, gradient);
    let mut retained = SoftwareCompositor::default();
    let first = page.engine.scene().unwrap();
    let mut shown = retained.render(&first).unwrap();
    assert_same(&shown, &full(&first), "first frame");
    assert_eq!(retained.last_render_damage(), None, "first frame");
    let mut tiles = Vec::new();
    let mut pixels = Vec::new();
    let mut partial = 0;
    for (name, change) in CHANGES {
        change(&mut page);
        let scene = page.engine.scene().unwrap();
        let step = format!("{width}x{height}@{scale} {gradient:?} {name}");
        let before = retained.partial_raster_stats();
        let frame = retained.render(&scene).unwrap();
        let expected = full(&scene);
        assert_same(&frame, &expected, &step);
        partial += usize::from(present(&mut shown, &retained, &frame));
        assert_same(&shown, &expected, &format!("{step}, presented"));
        let after = retained.partial_raster_stats();
        tiles.push(after.tiles - before.tiles);
        pixels.push(after.pixels - before.pixels);
    }
    // The same scene again reuses the frame, and nothing is copied.
    let scene = page.engine.scene().unwrap();
    retained.render(&scene).unwrap();
    assert_eq!(retained.last_render_damage(), Some(&[][..]));
    (retained, tiles, pixels, partial)
}

#[test]
fn partial_frames_equal_full_rasters_at_1x() {
    let (retained, tiles, pixels, partial) = run(1280.0, 800.0, 1.0, false);
    assert_eq!(retained.partial_raster_stats().frames, CHANGES.len() as u64);
    assert_eq!(partial, CHANGES.len());
    // 1280x800 is 6 by 4 tiles. A background change inside the first tile
    // column rasters one tile, or two where its damage meets a tile edge.
    assert!(tiles[0] <= 2, "{tiles:?}");
    // Within those tiles only the damaged box is rastered again: box 3 is
    // 201 by 61 pixels, its text and the shadow above it at most a few
    // rows more, far from the 2 x 254 x 254 of two whole tiles.
    assert!(pixels[0] <= 220 * 80, "{pixels:?}");
}

#[test]
fn partial_frames_equal_full_rasters_at_2x() {
    let (retained, _, _, partial) = run(640.0, 400.0, 2.0, false);
    assert_eq!(retained.partial_raster_stats().frames, CHANGES.len() as u64);
    assert_eq!(partial, CHANGES.len());
}

#[test]
fn partial_frames_equal_full_rasters_under_viewport_controls() {
    // The controls are composed over a copy of the tiles each frame; only
    // the rastered tiles and the damage are read back and presented.
    let (_, _, _, partial) = run(1024.0, 700.0, 1.0, true);
    assert_eq!(partial, CHANGES.len());
}

#[test]
fn partial_frames_equal_full_rasters_at_a_fractional_scale() {
    // At 1.25 the physical height rounds up, so the last scanline is closed
    // from the first in every frame.
    run(1023.0, 601.0, 1.25, true);
    run(1023.0, 601.0, 1.25, false);
}

/// Content no larger than 512 pixels each way rasters untiled, and so in
/// full.
#[test]
fn an_untiled_page_rasters_in_full() {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
        .unwrap();
    let a = block(&mut engine, root, 40.0, 20.0, Color::RED);
    block(&mut engine, root, 40.0, 20.0, Color::BLUE);
    let mut retained = SoftwareCompositor::default();
    let first = engine.scene().unwrap();
    assert_same(
        &retained.render(&first).unwrap(),
        &full(&first),
        "first frame",
    );
    engine
        .set_renderer_style(a, RendererStyleValue::BackgroundColor(Color::BLACK))
        .unwrap();
    let scene = engine.scene().unwrap();
    assert_same(&retained.render(&scene).unwrap(), &full(&scene), "untiled");
    assert_eq!(retained.partial_raster_stats().frames, 0);
    assert_eq!(retained.last_render_damage(), None, "untiled");
}

/// A presenter can skip scenes the engine built; the next frame must still
/// equal a full raster.
#[test]
fn skipped_scenes_still_give_full_raster_pixels() {
    let mut page = page(1280.0, 800.0, 1.0, true);
    let mut retained = SoftwareCompositor::default();
    let first = page.engine.scene().unwrap();
    let mut shown = retained.render(&first).unwrap();
    for (index, (name, change)) in CHANGES.iter().enumerate() {
        change(&mut page);
        let scene = page.engine.scene().unwrap();
        if index % 2 == 0 {
            continue;
        }
        let frame = retained.render(&scene).unwrap();
        let expected = full(&scene);
        assert_same(&frame, &expected, name);
        present(&mut shown, &retained, &frame);
        assert_same(&shown, &expected, &format!("{name}, presented"));
    }
}

/// A scene without damage rasters no tile.
#[test]
fn an_undamaged_scene_rasters_no_tile() {
    let mut page = page(1280.0, 800.0, 1.0, false);
    let mut retained = SoftwareCompositor::default();
    let first = page.engine.scene().unwrap();
    retained.render(&first).unwrap();
    // Boxes without text do not paint their text color.
    set(&mut page, 2, RendererStyleValue::Color(Color::BLUE));
    let scene = page.engine.scene().unwrap();
    let damage = scene.physical_damage_since(&first);
    assert!(damage.is_empty(), "{damage:?}");
    assert_same(
        &retained.render(&scene).unwrap(),
        &full(&scene),
        "no damage",
    );
    assert_eq!(retained.partial_raster_stats().tiles, 0);
    // Nothing needs presenting.
    assert_eq!(retained.last_render_damage(), Some(&[][..]));
}

/// A root scroll by whole pixels moves the finished pixels and rasters
/// only the strip it brings in, plus what doesn't move with the content:
/// the fixed box, the sticky header and the scrollbar. Every frame equals
/// a full raster.
#[test]
fn a_root_scroll_rasters_only_the_new_strip() {
    for (width, height, scale, step) in [
        (1024.0, 700.0, 1.0, 40.0),
        (1024.0, 700.0, 1.0, 29.0),
        (640.0, 400.0, 2.0, 20.0),
        (640.0, 400.0, 2.0, 7.5),
    ] {
        let mut page = page_with(width, height, scale, true, Gradient::None);
        // A blur that a tile's edge cuts before or after the move is
        // rastered again, with the tiles it meets (`partial_raster_curves`
        // covers that); without the shadows only the strip is.
        for index in [0, 5, 10] {
            set(&mut page, index, RendererStyleValue::BoxShadow(Vec::new()));
        }
        let mut retained = SoftwareCompositor::default();
        let first = page.engine.scene().unwrap();
        let mut shown = retained.render(&first).unwrap();
        let root = page.engine.root();
        for (index, y) in [step, 2.0 * step, step].into_iter().enumerate() {
            page.engine.scroll_to(root, 0.0, y).unwrap();
            let scene = page.engine.scene().unwrap();
            let step_name = format!("{width}x{height}@{scale} scroll {index} to {y}");
            let before = retained.partial_raster_stats();
            let frame = retained.render(&scene).unwrap();
            let expected = full(&scene);
            assert_same(&frame, &expected, &step_name);
            assert!(present(&mut shown, &retained, &frame), "{step_name}");
            assert_same(&shown, &expected, &format!("{step_name}, presented"));
            // The header stuck: at the viewport's top left its translucent
            // green covers box 0 (0, 140, 255) instead of scrolling away.
            let corner = 3 * scale as usize * (frame.stride + 4);
            let rgb = &frame.pixels[corner..corner + 3];
            assert!(
                rgb.iter().all(|channel| (1..255).contains(channel)),
                "{step_name}: the sticky header isn't at the top: {rgb:?}"
            );
            let pixels = retained.partial_raster_stats().pixels - before.pixels;
            // The strip is step x scale rows of the full width; the fixed
            // box and the sticky header (old and new place) and the
            // scrollbar add a little.
            let physical_width = width * scale;
            let strip = physical_width * (step * scale + 2.0);
            let rest = (72.0 * 32.0 * 3.0 + 402.0 * 26.0 * 3.0 + 20.0 * height) * scale * scale;
            // A scrollbar spans several tiles, and Skia's raster of its
            // rounded parts depends on where a clip cuts them, so the tiles
            // its change meets are rastered whole: the column of tiles under
            // the root's scrollbar, and two tiles under the nested one's.
            let tile = 254.0 * 254.0;
            let scrollbars = ((height * scale / 254.0).ceil() + 2.0) * tile;
            let rest = rest + scrollbars;
            assert!(
                (pixels as f64) < strip + rest,
                "{step_name}: {pixels} pixels rastered, more than {}",
                strip + rest
            );
        }
    }
}

/// Dither depends on where a pixel lies, relative to its tile or layer, so
/// a dithered page is never shifted, and a dithered layer's tiles are
/// rastered whole; every frame still equals a full raster.
#[test]
fn dithered_pages_equal_full_rasters() {
    for gradient in [Gradient::Plain, Gradient::InLayer] {
        for (width, height, scale, root_scrolls) in [
            (1280.0, 800.0, 1.0, false),
            (1024.0, 700.0, 1.0, true),
            (640.0, 400.0, 2.0, true),
            (1023.0, 601.0, 1.25, true),
        ] {
            let (retained, _, _, partial) = run_with(width, height, scale, root_scrolls, gradient);
            assert_eq!(partial, CHANGES.len());
            assert_eq!(retained.partial_raster_stats().frames, CHANGES.len() as u64);
        }
    }
}

/// Wide solid rows share the scroll transform of their own element.
/// Content behind them, new ink, and the band crossing a tile boundary
/// must also be correct after copying, in either direction.
#[test]
fn a_scrolled_list_moves_wide_fills_under_a_hard_clip() {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(1024., 704., 1.).unwrap()).unwrap();
    let root = engine.root();
    let bg = Color::from_rgba8(230, 231, 237, 255);
    let port = block(&mut engine, root, 960., 608., bg);
    engine
        .set_renderer_style(port, RendererStyleValue::OverflowY(Overflow::Auto))
        .unwrap();
    let rows: Vec<_> = (0..34)
        .map(|i| {
            let row = block(
                &mut engine,
                port,
                920.,
                48.,
                Color::from_rgba8(80, 80 + i * 3, 180, 154),
            );
            block(
                &mut engine,
                row,
                55.,
                12.,
                Color::from_rgba8(50, 80, 10, 190),
            );
            row
        })
        .collect();

    let mut retained = SoftwareCompositor::default();
    let mut last = engine.scene().unwrap();
    let mut shown = retained.render(&last).unwrap();
    let mut position = 0;
    for y in [18, 36, 129, 224, 264, 35, 0] {
        engine.scroll_to(port, 0., f64::from(y)).unwrap();
        if y == 36 {
            engine
                .set_renderer_style(
                    rows[2],
                    RendererStyleValue::BackgroundColor(Color::from_rgba8(3, 200, 19, 255)),
                )
                .unwrap();
        }
        let scene = engine.scene().unwrap();
        let (_, shift) = scene.physical_damage_and_shift_since(&last);
        let frame = retained.render(&scene).unwrap();
        let expected = full(&scene);
        assert_same(&frame, &expected, "scrolled fills");
        assert!(present(&mut shown, &retained, &frame));
        assert_same(&shown, &expected, "scrolled fills, presented");
        assert_eq!(
            shift.map(|s| (s.dx, s.dy)),
            Some((0, position - y)),
            "offset {y}"
        );
        last = scene;
        position = y;
    }
}

/// A common offset inside each scroller is not a common offset of the page.
#[test]
fn independently_scrolled_lists_still_repaint_their_damage() {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(1024., 704., 1.).unwrap()).unwrap();
    let root = engine.root();
    let mut port = || {
        let p = block(
            &mut engine,
            root,
            960.,
            300.,
            Color::from_rgba8(240, 249, 225, 255),
        );
        engine
            .set_renderer_style(p, RendererStyleValue::OverflowY(Overflow::Auto))
            .unwrap();
        for i in 0..30 {
            block(
                &mut engine,
                p,
                874.,
                30.,
                Color::from_rgba8(110, 20 + i * 6, 220, 255),
            );
        }
        p
    };
    let a = port();
    let b = port();
    let mut retained = SoftwareCompositor::default();
    let mut last = engine.scene().unwrap();
    let mut shown = retained.render(&last).unwrap();
    for (x, y) in [(15., 27.), (31., 43.), (0., 48.), (92., 0.)] {
        engine.scroll_to(a, 0., x).unwrap();
        engine.scroll_to(b, 0., y).unwrap();
        let scene = engine.scene().unwrap();
        assert!(scene.physical_damage_and_shift_since(&last).1.is_none());
        let frame = retained.render(&scene).unwrap();
        let expected = full(&scene);
        assert_same(&frame, &expected, "two scrollers");
        assert!(present(&mut shown, &retained, &frame));
        assert_same(&shown, &expected, "two scrollers, presented");
        last = scene;
    }
}

/// A tall column of marks beside thin, wide separators changes two
/// narrow strips per row. The presenter need not send the full clip.
#[test]
fn narrow_scroll_damage_updates_the_displayed_image() {
    for scale in [1., 1.5] {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(1200., 1460., scale).unwrap()).unwrap();
        let root = engine.root();
        let port = block(
            &mut engine,
            root,
            1160.,
            1428.,
            Color::from_rgba8(233, 235, 244, 255),
        );
        engine
            .set_renderer_style(port, RendererStyleValue::OverflowY(Overflow::Hidden))
            .unwrap();
        for i in 0..40 {
            let row = block(&mut engine, port, 1140., 56., Color::from_rgba8(0, 0, 0, 0));
            block(
                &mut engine,
                row,
                1140.,
                2.,
                Color::from_rgba8(88, 94, 110, 217),
            );
            block(
                &mut engine,
                row,
                86.,
                26.,
                Color::from_rgba8(7, 80 + i * 3, 100, 201),
            );
        }
        let mut compositor = SoftwareCompositor::default();
        let mut previous = engine.scene().unwrap();
        let mut shown = compositor.render(&previous).unwrap();
        for y in [14., 28., 42., 28., 14., 0.] {
            engine.scroll_to(port, 0., y).unwrap();
            let scene = engine.scene().unwrap();
            let (_, shift) = scene.physical_damage_and_shift_since(&previous);
            assert!(shift.is_some(), "scale {scale}, y {y}");
            let frame = compositor.render(&scene).unwrap();
            let rects = compositor.last_render_damage().unwrap();
            assert!(rects.len() <= 64);
            let copies = rects
                .iter()
                .map(|r| u64::from(r.width) * u64::from(r.height))
                .sum::<u64>();
            let limit = u64::from(frame.width) * u64::from(frame.height) / 2;
            assert!(copies < limit, "scale {scale}, y {y}, {copies} pixels");
            assert!(present(&mut shown, &compositor, &frame));
            assert_same(&shown, &full(&scene), "scrolled column, presented");
            previous = scene;
        }
    }
}

/// The overlay scroll bars of macOS lie over the content: they show, get wide
/// under the mouse, fade and go without a change of the layout.
#[test]
fn overlay_scroll_bars_that_come_and_go_raster_as_in_a_full_frame() {
    for scale in [1.0, 1.25, 2.0] {
        for look in [ScrollBarLook::MacOverlay, ScrollBarLook::MacClassic] {
            let mut page = page(760.0, 540.0, scale, true);
            page.engine.set_scroll_bar_look(look);
            let mut retained = SoftwareCompositor::default();
            let first = page.engine.scene().unwrap();
            let mut shown = retained.render(&first).unwrap();
            assert_same(&shown, &full(&first), "first frame");
            let mut partial = 0;
            for frame in 0..48 {
                let (root, scroller) = (page.engine.root(), page.scroller);
                match frame {
                    2 => page.engine.scroll_to(root, 0.0, 29.0).unwrap(),
                    4 => page.engine.scroll_to(scroller, 0.0, 37.0).unwrap(),
                    // Onto the bar of the page, and away.
                    6 | 7 => {
                        let at = (755.0 - frame as f32, 30.0);
                        let event = PointerEventKind::Move;
                        page.engine.pointer_event(1, event, at.0, at.1).unwrap();
                    }
                    22 => {
                        page.engine.pointer_leave(1);
                    }
                    _ => {}
                }
                page.engine
                    .set_animation_time(f64::from(frame) * 40.0)
                    .unwrap();
                let scene = page.engine.scene().unwrap();
                let step = format!("{look:?} at {scale}, frame {frame}");
                let drawn = retained.render(&scene).unwrap();
                let expected = full(&scene);
                assert_same(&drawn, &expected, &step);
                partial += usize::from(present(&mut shown, &retained, &drawn));
                assert_same(&shown, &expected, &format!("{step}, presented"));
            }
            assert!(
                partial > 40,
                "{look:?} at {scale}: {partial} partial frames"
            );
            let changes = page.engine.has_changing_scroll_bars();
            assert!(!changes, "{look:?} at {scale}: bars are left");
        }
    }
}

/// Only the text moves here. The window copies just the listed damage
/// while the compositor keeps an independent copy for the next scroll.
#[test]
fn text_scrolling_moves_in_both_directions_across_tile_boundaries() {
    let vp = ViewportMetrics::from_logical_size(945., 710., 1.).unwrap();
    let mut engine =
        Engine::new_with_font_collection(vp, div_engine::FontCollection::deterministic_test())
            .unwrap();
    let root = engine.root();
    let port = block(&mut engine, root, 920., 640., Color::WHITE);
    engine
        .set_renderer_style(port, RendererStyleValue::OverflowY(Overflow::Auto))
        .unwrap();
    let mut rows = Vec::new();
    for i in 0..46 {
        let row = engine.create_native_element(ElementTag::Div).unwrap();
        engine
            .set_attribute(row, "style", "height:32px;line-height:24px;font-size:16px")
            .unwrap();
        let text = engine.create_text(format!("Item {i}")).unwrap();
        engine.append_child(row, text).unwrap();
        engine.append_child(port, row).unwrap();
        rows.push(row);
    }
    let mut retained = SoftwareCompositor::default();
    let mut prev = engine.scene().unwrap();
    let mut shown = retained.render(&prev).unwrap();
    let mut position = 0;
    for y in [1, 18, 35, 84, 211, 258, 226, 113, 37, 0] {
        engine.scroll_to(port, 0., f64::from(y)).unwrap();
        if y == 35 {
            engine
                .set_renderer_style(rows[8], RendererStyleValue::Color(Color::RED))
                .unwrap();
        }
        let scene = engine.scene().unwrap();
        let (_, shift) = scene.physical_damage_and_shift_since(&prev);
        let frame = retained.render(&scene).unwrap();
        let expected = full(&scene);
        assert_same(&frame, &expected, "text scroll");
        assert!(present(&mut shown, &retained, &frame));
        assert_same(&shown, &expected, "presented text scroll");
        assert_eq!(
            shift.map(|s| (s.dx, s.dy)),
            Some((0, position - y)),
            "offset {y}"
        );
        if y == 18 {
            let area: u64 = retained
                .last_render_damage()
                .unwrap()
                .iter()
                .map(|r| u64::from(r.width) * u64::from(r.height))
                .sum();
            assert!(area > 0 && area < u64::from(frame.width) * u64::from(frame.height) / 2);
        }
        prev = scene;
        position = y;
    }
}
