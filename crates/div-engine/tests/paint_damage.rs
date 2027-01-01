//! Paint damage (RFC 0006 A1): the damage between two scenes covers every
//! pixel that differs, and little else.

use div_compositor::{Frame, PhysicalSceneRect, SceneSnapshot, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle};
use div_geometry::{Length, ViewportMetrics};
use div_style::{BorderCollapse, Color, Display, Overflow, RendererStyleValue};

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

fn engine() -> Engine {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
        .unwrap();
    engine
}

fn setup() -> (Engine, NodeHandle, NodeHandle) {
    let mut engine = engine();
    let root = engine.root();
    let a = block(&mut engine, root, 40.0, 20.0, Color::RED);
    let b = block(&mut engine, root, 40.0, 20.0, Color::BLUE);
    engine.scene().unwrap();
    (engine, a, b)
}

fn render(scene: &SceneSnapshot) -> Frame {
    SoftwareCompositor::default().render(scene).unwrap()
}

/// How many pixels differ between two frames, and how many of them lie
/// outside `damage`.
fn compare(before: &Frame, after: &Frame, damage: &[PhysicalSceneRect]) -> (usize, usize) {
    let (mut changed, mut outside) = (0, 0);
    for y in 0..after.height {
        for x in 0..after.width {
            let i = y as usize * before.stride + x as usize * 4;
            let j = y as usize * after.stride + x as usize * 4;
            if before.pixels[i..i + 4] != after.pixels[j..j + 4] {
                changed += 1;
                outside += usize::from(
                    !damage
                        .iter()
                        .any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height),
                );
            }
        }
    }
    (changed, outside)
}

#[test]
fn a_background_change_damages_only_its_box() {
    let (mut engine, _, b) = setup();
    let before = engine.scene().unwrap();
    engine
        .set_renderer_style(b, RendererStyleValue::BackgroundColor(Color::BLACK))
        .unwrap();
    let rects = engine.scene().unwrap().physical_damage_since(&before);
    assert!(!rects.is_empty());
    // The box is 40 by 20 at (0, 20). Its chunk is outset by one pixel in
    // the scrolling contents' recording and once more where that recording
    // is drawn into the document's.
    for r in rects {
        assert!(
            r.y >= 18 && r.x + r.width <= 42 && r.y + r.height <= 42,
            "{r:?}"
        );
    }
}

#[test]
fn a_change_without_visual_effect_damages_nothing() {
    let (mut engine, a, _) = setup();
    let before = engine.scene().unwrap();
    engine
        .set_renderer_style(a, RendererStyleValue::Color(Color::BLUE))
        .unwrap();
    let after = engine.scene().unwrap();
    assert_eq!(after.physical_damage_since(&before), Vec::new());
}

/// A layer with one draw folds into it, which rounds differently from a
/// real layer, so a layer gaining a second draw changes the first draw's
/// pixels although that draw did not change.
#[test]
fn an_opacity_group_gaining_a_draw_damages_the_draw_it_held() {
    let mut engine = engine();
    let root = engine.root();
    for value in [
        RendererStyleValue::OverflowX(Overflow::Hidden),
        RendererStyleValue::OverflowY(Overflow::Hidden),
    ] {
        engine.set_renderer_style(root, value).unwrap();
    }
    let color = Color::from_rgba8(12, 140, 90, 255);
    let outer = block(&mut engine, root, 200.0, 120.0, color);
    engine
        .set_renderer_style(outer, RendererStyleValue::Opacity(0.5))
        .unwrap();
    let inner = block(
        &mut engine,
        outer,
        80.0,
        96.0,
        Color::from_rgba8(12, 140, 91, 255),
    );
    engine
        .set_renderer_style(inner, RendererStyleValue::Opacity(0.5))
        .unwrap();
    let before = engine.scene().unwrap();
    block(&mut engine, inner, 11.0, 9.0, Color::BLUE);
    let after = engine.scene().unwrap();
    let damage = after.physical_damage_since(&before);
    let (changed, outside) = compare(&render(&before), &render(&after), &damage);
    assert!(changed > 11 * 9, "the held draw must change: {changed}");
    assert_eq!(outside, 0);
}

/// The engine builds scenes for geometry reads too, so a presenter can skip
/// some; its damage must span all of them.
#[test]
fn damage_spans_scenes_the_presenter_skipped() {
    let mut engine = engine();
    let root = engine.root();
    let mut scrollers = Vec::new();
    for _ in 0..2 {
        let scroller = block(&mut engine, root, 60.0, 40.0, Color::WHITE);
        engine
            .set_renderer_style(scroller, RendererStyleValue::OverflowY(Overflow::Scroll))
            .unwrap();
        block(&mut engine, scroller, 40.0, 10.0, Color::RED);
        block(&mut engine, scroller, 40.0, 200.0, Color::BLUE);
        scrollers.push(scroller);
    }
    let before = engine.scene().unwrap();
    engine.scroll_to(scrollers[0], 0.0, 5.0).unwrap();
    let skipped = engine.scene().unwrap();
    engine.scroll_to(scrollers[1], 0.0, 5.0).unwrap();
    let after = engine.scene().unwrap();
    assert_ne!(skipped.generation(), after.generation());
    let damage = after.physical_damage_since(&before);
    let (changed, outside) = compare(&render(&before), &render(&after), &damage);
    assert!(changed > 0);
    assert_eq!(outside, 0);
}

/// A blurred box shadow is the same draw in the next recording, so a change
/// beside it does not damage it; a change to the shadowed box damages its
/// blurred spread, not the whole viewport (shadcn components put a shadow
/// on every button and input).
#[test]
fn a_blurred_shadow_damages_only_its_spread() {
    use div_style::BoxShadow;
    let (mut engine, a, b) = setup();
    let shadow = |color| {
        RendererStyleValue::BoxShadow(vec![BoxShadow {
            offset_x: 0.0,
            offset_y: 1.0,
            blur_radius: 2.0,
            spread_radius: 0.0,
            color,
            inset: false,
        }])
    };
    engine
        .set_renderer_style(a, shadow(Color::from_rgba8(0, 0, 0, 128)))
        .unwrap();
    engine.scene().unwrap();
    // A change beside the shadow damages that box only.
    let before = engine.scene().unwrap();
    engine
        .set_renderer_style(b, RendererStyleValue::BackgroundColor(Color::BLACK))
        .unwrap();
    let after = engine.scene().unwrap();
    let damage = after.physical_damage_since(&before);
    assert!(!damage.is_empty());
    for r in &damage {
        assert!(
            r.y >= 18 && r.x + r.width <= 42 && r.y + r.height <= 42,
            "{r:?}"
        );
    }
    // A change to the shadow damages its box and blur, and every changed
    // pixel.
    let before = after;
    engine
        .set_renderer_style(a, shadow(Color::from_rgba8(200, 0, 0, 255)))
        .unwrap();
    let after = engine.scene().unwrap();
    let damage = after.physical_damage_since(&before);
    let (changed, outside) = compare(&render(&before), &render(&after), &damage);
    assert!(changed > 0);
    assert_eq!(outside, 0);
    for r in &damage {
        assert!(r.x + r.width <= 60 && r.y + r.height <= 60, "{r:?}");
    }
}

/// The damage of recoloring a 40 by 20 box at the top left of a page that
/// also holds what `rest` adds.
fn damage_beside(
    scale: f64,
    rest: impl FnOnce(&mut Engine, NodeHandle),
) -> (Vec<PhysicalSceneRect>, (usize, usize)) {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
        .unwrap();
    let target = block(&mut engine, root, 40.0, 20.0, Color::BLUE);
    rest(&mut engine, root);
    let before = engine.scene().unwrap();
    engine
        .set_renderer_style(target, RendererStyleValue::BackgroundColor(Color::RED))
        .unwrap();
    let after = engine.scene().unwrap();
    let damage = after.physical_damage_since(&before);
    let compared = compare(&render(&before), &render(&after), &damage);
    (damage, compared)
}

fn assert_only_the_box(name: &str, scale: f64, rest: impl FnOnce(&mut Engine, NodeHandle)) {
    let (damage, (changed, outside)) = damage_beside(scale, rest);
    let device = |css: u32| (f64::from(css) * scale) as u32;
    assert_eq!(changed as u32, device(40) * device(20), "{name}");
    assert_eq!(outside, 0, "{name}");
    for r in &damage {
        assert!(
            r.x + r.width <= device(40) + 2 && r.y + r.height <= device(20) + 2,
            "{name} at {scale}: {damage:?}"
        );
    }
}

fn background_row(engine: &mut Engine, root: NodeHandle, collapse: BorderCollapse) -> NodeHandle {
    let mut part = |parent, tag, display| {
        let node = engine.create_native_element(tag).unwrap();
        for value in [
            RendererStyleValue::Display(display),
            RendererStyleValue::Width(Length::px(96.0)),
            RendererStyleValue::Height(Length::px(32.0)),
        ] {
            engine.set_renderer_style(node, value).unwrap();
        }
        engine.append_child(parent, node).unwrap();
        node
    };
    let table = part(root, ElementTag::Table, Display::Table);
    let row = part(table, ElementTag::TableRow, Display::TableRow);
    part(row, ElementTag::TableCell, Display::TableCell);
    engine
        .set_renderer_style(table, RendererStyleValue::BorderCollapse(collapse))
        .unwrap();
    engine
        .set_renderer_style(row, RendererStyleValue::BackgroundColor(Color::BLUE))
        .unwrap();
    row
}

#[test]
fn table_backgrounds_keep_damage_local() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for collapse in [BorderCollapse::Separate, BorderCollapse::Collapse] {
            assert_only_the_box("beside a table", scale, |engine, root| {
                background_row(engine, root, collapse);
            });

            // A change inside the table must still reach every affected pixel.
            let mut engine =
                Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap())
                    .unwrap();
            let root = engine.root();
            let row = background_row(&mut engine, root, collapse);
            let before = engine.scene().unwrap();
            engine
                .set_renderer_style(row, RendererStyleValue::BackgroundColor(Color::RED))
                .unwrap();
            let after = engine.scene().unwrap();
            let damage = after.physical_damage_since(&before);
            let fresh = render(&after);
            let (changed, outside) = compare(&render(&before), &fresh, &damage);
            assert!(changed > 0, "{collapse:?} at {scale}");
            assert_eq!(outside, 0);
            let mut compositor = SoftwareCompositor::default();
            compositor.render(&before).unwrap();
            let partial = compositor.render(&after).unwrap();
            assert!(partial.pixels == fresh.pixels);
        }
    }
}

fn svg(
    engine: &mut Engine,
    parent: NodeHandle,
    name: &str,
    attributes: &[(&str, &str)],
) -> NodeHandle {
    let node = engine
        .create_foreign_element(div_dom::Namespace::Svg, None, name)
        .unwrap();
    for (attribute, value) in attributes {
        engine.set_attribute(node, *attribute, *value).unwrap();
    }
    engine.append_child(parent, node).unwrap();
    node
}

/// An inline `svg` elsewhere on the page is not painted again: its draws are
/// known one by one, also those in groups, clips, masks and markers.
#[test]
fn an_inline_svg_does_not_widen_the_damage() {
    for scale in [1.0, 2.0] {
        assert_only_the_box("svg", scale, |engine, root| {
            let outer = svg(engine, root, "svg", &[("width", "80"), ("height", "80")]);
            let rect = [("width", "20"), ("height", "20")];
            let clip = svg(engine, outer, "clipPath", &[("id", "clip")]);
            svg(engine, clip, "circle", &[("r", "15")]);
            let mask = svg(engine, outer, "mask", &[("id", "mask")]);
            svg(
                engine,
                mask,
                "rect",
                &[("width", "10"), ("height", "10"), ("fill", "white")],
            );
            let marker = svg(
                engine,
                outer,
                "marker",
                &[
                    ("id", "marker"),
                    ("markerWidth", "4"),
                    ("markerHeight", "4"),
                ],
            );
            svg(engine, marker, "rect", &rect);
            let group = svg(engine, outer, "g", &[("opacity", "0.5")]);
            svg(engine, group, "rect", &rect);
            svg(engine, group, "circle", &[("r", "9"), ("stroke", "red")]);
            svg(
                engine,
                outer,
                "path",
                &[("d", "M0 0h9v9"), ("marker-end", "url(#marker)")],
            );
            for (attribute, value) in [("clip-path", "url(#clip)"), ("mask", "url(#mask)")] {
                let node = svg(engine, outer, "rect", &rect);
                engine.set_attribute(node, attribute, value).unwrap();
            }
            // A dash is made again in every recording, the same.
            svg(engine, outer, "path", &dashed("M2 40h70"));
            svg(
                engine,
                outer,
                "circle",
                &[[("r", "12")].as_slice(), &dashed("")[1..]].concat(),
            );
        });
    }
}

fn dashed(d: &str) -> [(&str, &str); 4] {
    [
        ("d", d),
        ("stroke", "black"),
        ("stroke-dasharray", "5 5"),
        ("fill", "none"),
    ]
}

/// A dashed stroke that changes damages the dashes' bounds, not the page.
#[test]
fn a_dashed_stroke_damages_only_its_bounds() {
    for scale in [1.0, 2.0] {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap()).unwrap();
        let root = engine.root();
        engine
            .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
            .unwrap();
        let outer = svg(
            &mut engine,
            root,
            "svg",
            &[("width", "80"), ("height", "80")],
        );
        let path = svg(&mut engine, outer, "path", &dashed("M10 30h50v30"));
        for (attribute, value) in [("stroke", "red"), ("stroke-dasharray", "3 2")] {
            let before = engine.scene().unwrap();
            engine.set_attribute(path, attribute, value).unwrap();
            let after = engine.scene().unwrap();
            let damage = after.physical_damage_since(&before);
            let (changed, outside) = compare(&render(&before), &render(&after), &damage);
            assert!(changed > 0, "{attribute} at {scale}");
            assert_eq!(outside, 0, "{attribute} at {scale}");
            let device = |css: f64| (css * scale) as u32;
            for r in &damage {
                assert!(
                    r.width <= device(64.0) && r.height <= device(44.0),
                    "{attribute} at {scale}: {damage:?}"
                );
            }
        }
    }
}

/// Native control parts are drawn through the facade that tracks damage.
#[test]
fn native_controls_do_not_widen_the_damage() {
    for scale in [1.0, 1.5, 2.0] {
        assert_only_the_box("textarea", scale, |engine, root| {
            let node = engine.create_native_element(ElementTag::TextArea).unwrap();
            engine.append_child(root, node).unwrap();
        });
        assert_only_the_box("select", scale, |engine, root| {
            let node = engine.create_native_element(ElementTag::Select).unwrap();
            engine
                .set_renderer_style(node, RendererStyleValue::Width(Length::px(120.0)))
                .unwrap();
            engine
                .set_renderer_style(node, RendererStyleValue::Height(Length::px(32.0)))
                .unwrap();
            engine.append_child(root, node).unwrap();
        });
        assert_only_the_box("date", scale, |engine, root| {
            let node = engine.create_native_element(ElementTag::Input).unwrap();
            engine.set_attribute(node, "type", "date").unwrap();
            engine.append_child(root, node).unwrap();
        });
    }
}

/// An open modal dialog, whose backdrop covers the page, leaves the damage
/// of a change below it alone.
#[test]
fn a_modal_dialog_does_not_widen_the_damage() {
    let (damage, (changed, outside)) = damage_beside(1.0, |engine, root| {
        let dialog = engine
            .create_native_element_named(ElementTag::Div, "dialog")
            .unwrap();
        engine.append_child(root, dialog).unwrap();
        block(engine, dialog, 30.0, 30.0, Color::GREEN);
        engine.show_modal(dialog).unwrap();
    });
    assert_eq!((changed, outside), (40 * 20, 0));
    for r in &damage {
        assert!(r.x + r.width <= 42 && r.y + r.height <= 22, "{damage:?}");
    }
}
