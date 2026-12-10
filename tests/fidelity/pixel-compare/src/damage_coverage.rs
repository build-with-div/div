//! `pixel_compare damage-coverage`: the RFC 0006 A1 gate.
//!
//! For every registered fixture, under the selected render profile, this
//! renders a full frame, applies one mutation, renders the next full frame,
//! and checks that every pixel that differs between the two lies inside the
//! next scene's physical damage. The mutations cover each invalidation
//! class Div has (paint, composite, layout, intrinsic, subtree), scrolling
//! and animation steps; they run in sequence on one engine, so each step is
//! compared with the frame before it.
//!
//! A last fixture, `damage/top-layer`, runs its own steps on two modal
//! dialogs inside a clipped, transformed and faded container (RFC 0015 PR
//! 3b): open one, move it, open a second over it, bring the first back to
//! the top, and close both.
//!
//! The over-damage it prints (damaged area over viewport area, and how many
//! steps fell back to the whole viewport) is a statistic, not a gate.
//!
//! Each frame is also rendered by one compositor kept for the fixture, which
//! rasters only the tiles the damage meets (RFC 0006 A2). That frame must
//! equal the full raster byte for byte.

use div_compositor::{Frame, PhysicalSceneRect, SceneSnapshot, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{AnimationTimeline, Engine, NodeHandle};
use div_geometry::{Length, ViewportMetrics};
use div_style::{
    AnimationOptions, Color, Display, FillMode, Keyframes, LengthValue, Overflow,
    PropertyKeyframes, RendererStyleValue, StyleProperty, StyleValue, Transform2D,
};

type Mutation = (&'static str, fn(&mut Engine, &[NodeHandle]) -> bool);

fn style(
    engine: &mut Engine,
    targets: &[NodeHandle],
    value: impl Fn() -> RendererStyleValue,
) -> bool {
    let mut any = false;
    for &node in targets {
        any |= engine.set_renderer_style(node, value()).is_ok();
    }
    any
}

const MUTATIONS: &[Mutation] = &[
    ("paint/background-color", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::BackgroundColor(Color::from_rgba8(12, 140, 90, 255))
        })
    }),
    ("paint/color", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::Color(Color::from_rgba8(200, 30, 60, 255))
        })
    }),
    ("composite/opacity", |engine, targets| {
        style(engine, targets, || RendererStyleValue::Opacity(0.5))
    }),
    ("layout/margin-left", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::MarginLeft(Length::px(7.0))
        })
    }),
    ("layout/width", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::Width(Length::px(37.0))
        })
    }),
    ("intrinsic/font-size", |engine, targets| {
        style(engine, targets, || RendererStyleValue::FontSize(21.0))
    }),
    ("subtree/append", |engine, targets| {
        let mut any = false;
        for &parent in targets {
            let Ok(child) = engine.create_native_element(ElementTag::Div) else {
                continue;
            };
            let _ = engine.set_renderer_style(child, RendererStyleValue::Display(Display::Block));
            let _ = engine.set_renderer_style(child, RendererStyleValue::Width(Length::px(11.0)));
            let _ = engine.set_renderer_style(child, RendererStyleValue::Height(Length::px(9.0)));
            let _ = engine.set_renderer_style(
                child,
                RendererStyleValue::BackgroundColor(Color::from_rgba8(30, 60, 200, 255)),
            );
            any |= engine.append_child(parent, child).is_ok();
        }
        any
    }),
    ("scroll/to-13", |engine, targets| {
        let mut any = false;
        for &node in targets.iter().chain(std::iter::once(&engine.root())) {
            any |= engine.scroll_to(node, 13.0, 13.0).is_ok();
        }
        any
    }),
    ("animation/start", |engine, targets| {
        let mut any = false;
        for &node in targets {
            let Ok(keyframes) = PropertyKeyframes::typed(
                StyleProperty::Opacity,
                Keyframes::from_values(0.2_f32, 0.9_f32),
            ) else {
                continue;
            };
            let options = AnimationOptions {
                duration_ms: 1000.0,
                fill: FillMode::Both,
                ..AnimationOptions::default()
            };
            any |= engine
                .animate(node, keyframes, options, AnimationTimeline::Document)
                .is_ok();
        }
        any
    }),
    ("animation/250ms", |engine, _| {
        engine.set_animation_time(250.0).is_ok()
    }),
    ("animation/600ms", |engine, _| {
        engine.set_animation_time(600.0).is_ok()
    }),
    ("subtree/display-none", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::Display(Display::None)
        })
    }),
    ("subtree/display-block", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::Display(Display::Block)
        })
    }),
    ("subtree/remove", |engine, targets| {
        let mut any = false;
        for &node in targets {
            any |= engine.remove(node).is_ok();
        }
        any
    }),
];

const TOP_LAYER_FIXTURE: &str = "damage/top-layer";

/// The top-layer fixture's steps; its targets are its two dialogs.
const TOP_LAYER_MUTATIONS: &[Mutation] = &[
    ("top-layer/show-modal", |engine, dialogs| {
        engine.show_modal(dialogs[0]).is_ok()
    }),
    ("top-layer/move", |engine, dialogs| {
        engine
            .set_property(
                dialogs[0],
                StyleProperty::MarginLeft,
                StyleValue::from(LengthValue::px(10.0)),
            )
            .is_ok()
    }),
    ("top-layer/show-second-modal", |engine, dialogs| {
        engine.show_modal(dialogs[1]).is_ok()
    }),
    ("top-layer/reorder", |engine, dialogs| {
        engine.close_dialog(dialogs[0], None).is_ok() && engine.show_modal(dialogs[0]).is_ok()
    }),
    ("top-layer/close", |engine, dialogs| {
        engine.close_dialog(dialogs[0], None).is_ok()
            && engine.close_dialog(dialogs[1], None).is_ok()
    }),
];

/// Content under a 40px clipped, scaled and faded container that holds two
/// closed 160x120 dialogs, which overlap when both are open. The fixture
/// sets the dialogs' position, insets, margins, padding and border itself.
fn top_layer_fixture(viewport: ViewportMetrics) -> Result<(Engine, Vec<NodeHandle>), String> {
    let mut engine = Engine::new(viewport).map_err(|e| e.to_string())?;
    let root = engine.root();
    let block = |engine: &mut Engine, parent: NodeHandle, values: &[RendererStyleValue]| {
        let node = engine.create_native_element(ElementTag::Div)?;
        engine.set_renderer_style(node, RendererStyleValue::Display(Display::Block))?;
        for value in values {
            engine.set_renderer_style(node, value.clone())?;
        }
        engine.append_child(parent, node)?;
        Ok::<_, div_engine::EngineError>(node)
    };
    let build = |engine: &mut Engine| {
        engine.set_renderer_style(root, RendererStyleValue::Display(Display::Block))?;
        for (red, green, blue) in [(200, 40, 40), (40, 40, 200), (40, 160, 40)] {
            block(
                engine,
                root,
                &[
                    RendererStyleValue::Height(Length::px(90.0)),
                    RendererStyleValue::BackgroundColor(Color::from_rgba8(red, green, blue, 255)),
                ],
            )?;
        }
        let container = block(
            engine,
            root,
            &[
                RendererStyleValue::Width(Length::px(40.0)),
                RendererStyleValue::Height(Length::px(40.0)),
                RendererStyleValue::OverflowX(Overflow::Hidden),
                RendererStyleValue::OverflowY(Overflow::Hidden),
                RendererStyleValue::Opacity(0.5),
                RendererStyleValue::Transform(Transform2D {
                    a: 0.5,
                    d: 0.5,
                    ..Transform2D::IDENTITY
                }),
            ],
        )?;
        let mut dialogs = Vec::new();
        for (margin_top, (red, green, blue)) in [(30.0, (230, 180, 20)), (80.0, (20, 180, 230))] {
            let dialog = engine.create_native_element_named(ElementTag::Div, "dialog")?;
            // The fixture sets the dialogs' geometry itself: fixed, zero
            // insets, auto margins and no padding or border; the margins'
            // top is set below.
            for (property, literal) in [
                (StyleProperty::Position, "fixed"),
                (StyleProperty::Top, "0px"),
                (StyleProperty::Right, "0px"),
                (StyleProperty::Bottom, "0px"),
                (StyleProperty::Left, "0px"),
                (StyleProperty::Margin, "auto"),
                (StyleProperty::Padding, "0px"),
            ] {
                let value = div_style::parse_literal(property, literal)
                    .map_err(|_| div_engine::EngineError::InvalidInput("dialog geometry"))?;
                engine.set_property(dialog, property, value)?;
            }
            engine.set_property(
                dialog,
                StyleProperty::Border,
                StyleValue::from(div_style::Border {
                    width: 0.0,
                    style: div_style::BorderStyle::None,
                    color: Color::from_rgba8(0, 0, 0, 255),
                }),
            )?;
            for (property, value) in [
                (
                    StyleProperty::Width,
                    StyleValue::from(LengthValue::px(160.0)),
                ),
                (
                    StyleProperty::Height,
                    StyleValue::from(LengthValue::px(120.0)),
                ),
                (
                    StyleProperty::MarginTop,
                    StyleValue::from(LengthValue::px(margin_top)),
                ),
                (
                    StyleProperty::BackgroundColor,
                    StyleValue::from(Color::from_rgba8(red, green, blue, 255)),
                ),
            ] {
                engine.set_property(dialog, property, value)?;
            }
            engine.append_child(container, dialog)?;
            dialogs.push(dialog);
        }
        Ok::<_, div_engine::EngineError>(dialogs)
    };
    let dialogs = build(&mut engine).map_err(|e| e.to_string())?;
    Ok((engine, dialogs))
}

fn elements(engine: &Engine) -> Vec<NodeHandle> {
    let mut out = Vec::new();
    let mut stack = vec![engine.root()];
    while let Some(node) = stack.pop() {
        out.push(node);
        if let Ok(children) = engine.children(node) {
            stack.extend(children.into_iter().rev());
        }
    }
    out
}

/// Three nodes spread through the tree (not the root), so a mutation
/// touches a shallow, a middle and a deep node.
fn targets(engine: &Engine) -> Vec<NodeHandle> {
    let nodes = elements(engine);
    if nodes.len() <= 1 {
        return Vec::new();
    }
    let rest = &nodes[1..];
    let mut picked = vec![rest[0], rest[rest.len() / 2], rest[rest.len() - 1]];
    picked.dedup();
    picked
}

fn frame(engine: &mut Engine) -> Result<(Frame, SceneSnapshot), String> {
    let scene = engine.scene().map_err(|e| e.to_string())?;
    let frame = SoftwareCompositor::default()
        .render(&scene)
        .map_err(|e| e.to_string())?;
    Ok((frame, scene))
}

struct Step {
    uncovered: usize,
    changed: usize,
    damaged_area: u64,
    full: bool,
}

fn compare(before: &Frame, after: &Frame, damage: &[PhysicalSceneRect]) -> Step {
    let mut step = Step {
        uncovered: 0,
        changed: 0,
        damaged_area: 0,
        full: damage.len() == 1
            && damage[0].x == 0
            && damage[0].y == 0
            && damage[0].width == after.width
            && damage[0].height == after.height,
    };
    let mut mask = vec![false; after.width as usize * after.height as usize];
    for rect in damage {
        for y in rect.y..(rect.y + rect.height).min(after.height) {
            for x in rect.x..(rect.x + rect.width).min(after.width) {
                mask[y as usize * after.width as usize + x as usize] = true;
            }
        }
    }
    step.damaged_area = mask.iter().filter(|&&m| m).count() as u64;
    if (before.width, before.height) != (after.width, after.height) {
        step.uncovered = usize::from(!step.full);
        return step;
    }
    for y in 0..after.height as usize {
        let a = &before.pixels[y * before.stride..y * before.stride + after.width as usize * 4];
        let b = &after.pixels[y * after.stride..y * after.stride + after.width as usize * 4];
        if a == b {
            continue;
        }
        for x in 0..after.width as usize {
            if a[x * 4..x * 4 + 4] != b[x * 4..x * 4 + 4] {
                step.changed += 1;
                if !mask[y * after.width as usize + x] {
                    step.uncovered += 1;
                }
            }
        }
    }
    step
}

/// Per-mutation statistics: steps, steps that changed no pixel, steps
/// damaged as one full-viewport rect, and the damaged and changed pixels.
#[derive(Default)]
struct Totals {
    steps: usize,
    unchanged: usize,
    full: usize,
    damaged: u64,
    changed: u64,
    area: u64,
}

/// Whether a retained compositor's frame equals the full raster, byte for
/// byte, including its size and stride.
fn same_frame(partial: &Frame, full: &Frame) -> bool {
    (partial.width, partial.height, partial.stride) == (full.width, full.height, full.stride)
        && partial.pixels == full.pixels
}

/// Runs the gate over `fixtures` and returns whether every step passed.
/// Each step is announced on stderr first, so an abort names its step.
pub fn run(
    fixtures: &[(&'static str, crate::TestBuilder)],
    viewport: ViewportMetrics,
    filter: Option<&str>,
) -> bool {
    // A filter is an id prefix, or one exact id when it ends in `$`.
    let selected = |id: &str| {
        filter.is_none_or(|filter| match filter.strip_suffix('$') {
            Some(exact) => id == exact,
            None => id.starts_with(filter),
        })
    };
    let mut summary = Summary {
        totals: MUTATIONS
            .iter()
            .chain(TOP_LAYER_MUTATIONS)
            .map(|_| Totals::default())
            .collect(),
        ..Summary::default()
    };
    for (id, builder) in fixtures {
        if !selected(id) {
            continue;
        }
        let Ok(mut engine) = builder(viewport) else {
            summary.errors += 1;
            continue;
        };
        let picked = targets(&engine);
        summary.run_steps(id, &mut engine, &picked, MUTATIONS, 0);
    }
    if selected(TOP_LAYER_FIXTURE) {
        match top_layer_fixture(viewport) {
            Ok((mut engine, dialogs)) => summary.run_steps(
                TOP_LAYER_FIXTURE,
                &mut engine,
                &dialogs,
                TOP_LAYER_MUTATIONS,
                MUTATIONS.len(),
            ),
            Err(error) => {
                println!("ERROR {TOP_LAYER_FIXTURE}: {error}");
                summary.errors += 1;
            }
        }
    }
    let Summary {
        steps,
        failures,
        partial_failures,
        fallbacks,
        errors,
        damaged,
        total_area,
        totals,
    } = summary;
    println!(
        "damage-coverage: {steps} steps, {failures} with uncovered pixels, \
         {partial_failures} with a partial frame unequal to the full raster, \
         {fallbacks} full-viewport, {errors} fixture errors; damaged area {:.1}% of the viewport",
        if total_area == 0 {
            0.0
        } else {
            damaged as f64 * 100.0 / total_area as f64
        }
    );
    for ((name, _), total) in MUTATIONS.iter().chain(TOP_LAYER_MUTATIONS).zip(&totals) {
        let percent = |part: u64| {
            if total.area == 0 {
                0.0
            } else {
                part as f64 * 100.0 / total.area as f64
            }
        };
        println!(
            "  {name}: {} steps, {} unchanged, {} full-viewport; damaged {:.1}%, changed {:.1}%",
            total.steps,
            total.unchanged,
            total.full,
            percent(total.damaged),
            percent(total.changed)
        );
    }
    failures == 0 && partial_failures == 0
}

/// The gate's counts over every fixture and step.
#[derive(Default)]
struct Summary {
    steps: usize,
    failures: usize,
    partial_failures: usize,
    fallbacks: usize,
    errors: usize,
    damaged: u64,
    total_area: u64,
    totals: Vec<Totals>,
}

impl Summary {
    /// Render `engine`, then apply each of `mutations` to `targets` in turn
    /// and check each frame against the one before it. `offset` is the
    /// first mutation's index in `totals`.
    fn run_steps(
        &mut self,
        id: &str,
        engine: &mut Engine,
        targets: &[NodeHandle],
        mutations: &[Mutation],
        offset: usize,
    ) {
        let Ok((mut previous, mut previous_scene)) = frame(engine) else {
            self.errors += 1;
            return;
        };
        let mut retained = SoftwareCompositor::default();
        match retained.render(&previous_scene) {
            Ok(partial) if same_frame(&partial, &previous) => {}
            _ => {
                self.partial_failures += 1;
                println!("PARTIAL {id} first frame: retained frame differs from the full raster");
            }
        }
        for (index, (name, mutation)) in mutations.iter().enumerate() {
            eprintln!("step {id} {name}");
            if !mutation(engine, targets) {
                continue;
            }
            let Ok((next, scene)) = frame(engine) else {
                self.errors += 1;
                break;
            };
            // What a presenter would use: the damage from the scene it last
            // presented, across any scenes the engine built in between.
            let damage = scene.physical_damage_since(&previous_scene);
            let step = compare(&previous, &next, &damage);
            match retained.render(&scene) {
                Ok(partial) if same_frame(&partial, &next) => {}
                _ => {
                    self.partial_failures += 1;
                    println!("PARTIAL {id} {name}: retained frame differs from the full raster");
                }
            }
            self.steps += 1;
            self.damaged += step.damaged_area;
            self.total_area += u64::from(next.width) * u64::from(next.height);
            self.fallbacks += usize::from(step.full);
            let total = &mut self.totals[offset + index];
            total.steps += 1;
            total.unchanged += usize::from(step.changed == 0);
            total.full += usize::from(step.full);
            total.damaged += step.damaged_area;
            total.changed += step.changed as u64;
            total.area += u64::from(next.width) * u64::from(next.height);
            if step.uncovered > 0 {
                self.failures += 1;
                println!(
                    "UNCOVERED {id} {name}: {} of {} changed pixels outside {} damage rects",
                    step.uncovered,
                    step.changed,
                    damage.len()
                );
            }
            previous = next;
            previous_scene = scene;
        }
    }
}
