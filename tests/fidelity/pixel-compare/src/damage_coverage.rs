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
//! The over-damage it prints (damaged area over viewport area, and how many
//! steps fell back to the whole viewport) is a statistic, not a gate.
//!
//! Each frame is also rendered by one compositor kept for the fixture, which
//! rasters only the tiles the damage meets (RFC 0006 A2). That frame must
//! equal the full raster byte for byte.
//!
//! Each such frame is then presented as a window does (RFC 0006 A3): only
//! the rects the compositor reports as changed are copied onto the frame
//! presented before it. The presented buffer must also equal the full
//! raster byte for byte.
//!
//! Unless `--reuse off` is given, the engine records in the recording-reuse
//! dry run (RFC 0006 A4): each frame is recorded fresh, and every fragment
//! recording the previous frame's could have replaced is compared with its
//! fresh recording, operation by operation. Any difference fails the gate.
//!
//! The mutations above change shallow nodes too, and a change blocks reuse
//! for its node's ancestors and descendants, so they leave few recordings
//! to decide on. Each fixture is therefore also built a second time, and
//! paint-only mutations change three of its leaf elements (the `leaf/`
//! rows): the rest of the page can be reused, so the dry run decides on,
//! and checks, most of it.

use div_compositor::{Frame, PhysicalSceneRect, SceneSnapshot, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{AnimationTimeline, Engine, NodeHandle};
use div_geometry::{Length, ViewportMetrics};
use div_paint::{RecordingReuseMode, RecordingReuseReport};
use div_style::{
    AnimationOptions, Color, Display, FillMode, Keyframes, PropertyKeyframes, RendererStyleValue,
    StyleProperty,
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

/// Paint-only mutations of leaf elements, run on a second build of each
/// fixture, like a moving part on an otherwise still page.
const LEAF_MUTATIONS: &[Mutation] = &[
    ("leaf/background-color", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::BackgroundColor(Color::from_rgba8(12, 140, 90, 255))
        })
    }),
    ("leaf/color", |engine, targets| {
        style(engine, targets, || {
            RendererStyleValue::Color(Color::from_rgba8(200, 30, 60, 255))
        })
    }),
    ("leaf/opacity", |engine, targets| {
        style(engine, targets, || RendererStyleValue::Opacity(0.5))
    }),
    ("leaf/opacity-again", |engine, targets| {
        style(engine, targets, || RendererStyleValue::Opacity(0.75))
    }),
];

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

/// Three leaf elements spread through the tree: elements, not the root,
/// whose children are all text.
fn leaves(engine: &Engine) -> Vec<NodeHandle> {
    let is_text = |node| matches!(engine.element_tag(node), Ok(ElementTag::Text));
    let leaves: Vec<NodeHandle> = elements(engine)
        .into_iter()
        .skip(1)
        .filter(|&node| {
            !is_text(node)
                && engine
                    .children(node)
                    .is_ok_and(|children| children.into_iter().all(is_text))
        })
        .collect();
    if leaves.is_empty() {
        return Vec::new();
    }
    let mut picked = vec![
        leaves[0],
        leaves[leaves.len() / 2],
        leaves[leaves.len() - 1],
    ];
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
    /// Fragment intervals given a reuse decision, and those that would
    /// be reused.
    intervals: u64,
    reused: u64,
}

/// Adds `part` to `total`, and prints and counts `part`'s mismatches.
fn absorb(total: &mut RecordingReuseReport, part: RecordingReuseReport, step: &str) -> usize {
    for mismatch in &part.mismatches {
        println!(
            "REUSE {step}: node {:?} (element box {}, occurrence {}, layer {}): {}",
            mismatch.node,
            mismatch.owns_element_box,
            mismatch.occurrence,
            mismatch.layer,
            mismatch.detail
        );
    }
    let mismatches = part.mismatches.len();
    total.frames += part.frames;
    for (reason, count) in part.full_frames {
        *total.full_frames.entry(reason).or_default() += count;
    }
    total.intervals += part.intervals;
    total.reused += part.reused;
    total.reused_operations += part.reused_operations;
    total.operations += part.operations;
    for (refusal, count) in part.refusals {
        *total.refusals.entry(refusal).or_default() += count;
    }
    total.mismatches.extend(part.mismatches);
    mismatches
}

/// Whether a retained compositor's frame equals the full raster, byte for
/// byte, including its size and stride.
fn same_frame(partial: &Frame, full: &Frame) -> bool {
    (partial.width, partial.height, partial.stride) == (full.width, full.height, full.stride)
        && partial.pixels == full.pixels
}

/// Runs the gate over `fixtures` and returns whether every step passed.
/// Presents `frame`, which `retained` just returned, onto `shown`, the
/// frame presented before it: only the rects of `last_render_damage`, or
/// the whole frame when there are none. Returns the area copied, or `None`
/// for a whole frame.
fn present(shown: &mut Option<Frame>, retained: &SoftwareCompositor, frame: &Frame) -> Option<u64> {
    let damage = retained.last_render_damage();
    let Some((buffer, damage)) = shown.as_mut().zip(damage).filter(|(buffer, _)| {
        (buffer.width, buffer.height, buffer.stride) == (frame.width, frame.height, frame.stride)
    }) else {
        *shown = Some(frame.clone());
        return None;
    };
    let mut area = 0;
    for rect in damage {
        let right = (rect.x + rect.width).min(frame.width) as usize;
        let bottom = (rect.y + rect.height).min(frame.height);
        for y in rect.y..bottom {
            let row = y as usize * frame.stride;
            let span = row + rect.x as usize * 4..row + right * 4;
            buffer.pixels[span.clone()].copy_from_slice(&frame.pixels[span]);
        }
        area += u64::from(rect.width) * u64::from(rect.height);
    }
    buffer.scene_generation = frame.scene_generation;
    Some(area)
}

/// The running counts of one `run`.
#[derive(Default)]
struct Counters {
    steps: usize,
    failures: usize,
    fallbacks: usize,
    errors: usize,
    partial_failures: usize,
    present_failures: usize,
    partial_presents: usize,
    presented_area: u64,
    reuse_failures: usize,
    damaged: u64,
    total_area: u64,
    reuse_total: RecordingReuseReport,
}

/// Renders `engine`'s first frame, then applies each of `mutations` to the
/// nodes `pick` chooses, checking each step.
fn sequence(
    id: &str,
    mut engine: Engine,
    reuse: RecordingReuseMode,
    mutations: &[Mutation],
    pick: fn(&Engine) -> Vec<NodeHandle>,
    totals: &mut [Totals],
    c: &mut Counters,
) {
    engine.set_recording_reuse_mode(reuse);
    let Ok((mut previous, mut previous_scene)) = frame(&mut engine) else {
        c.errors += 1;
        return;
    };
    c.reuse_failures += absorb(
        &mut c.reuse_total,
        engine.take_recording_reuse_report(),
        &format!("{id} first frame"),
    );
    let mut retained = SoftwareCompositor::default();
    let mut shown = None;
    match retained.render(&previous_scene) {
        Ok(partial) if same_frame(&partial, &previous) => {
            present(&mut shown, &retained, &partial);
        }
        _ => {
            c.partial_failures += 1;
            println!("PARTIAL {id} first frame: retained frame differs from the full raster");
        }
    }
    let picked = pick(&engine);
    for (index, (name, mutation)) in mutations.iter().enumerate() {
        eprintln!("step {id} {name}");
        if !mutation(&mut engine, &picked) {
            continue;
        }
        let Ok((next, scene)) = frame(&mut engine) else {
            c.errors += 1;
            break;
        };
        let report = engine.take_recording_reuse_report();
        totals[index].intervals += report.intervals;
        totals[index].reused += report.reused;
        c.reuse_failures += absorb(&mut c.reuse_total, report, &format!("{id} {name}"));
        // What a presenter would use: the damage from the scene it last
        // presented, across any scenes the engine built in between.
        let damage = scene.physical_damage_since(&previous_scene);
        let step = compare(&previous, &next, &damage);
        match retained.render(&scene) {
            Ok(partial) if same_frame(&partial, &next) => {
                if let Some(area) = present(&mut shown, &retained, &partial) {
                    c.partial_presents += 1;
                    c.presented_area += area;
                }
                if !shown.as_ref().is_some_and(|shown| same_frame(shown, &next)) {
                    c.present_failures += 1;
                    println!("PRESENT {id} {name}: presented buffer differs from the full raster");
                }
            }
            _ => {
                c.partial_failures += 1;
                shown = None;
                println!("PARTIAL {id} {name}: retained frame differs from the full raster");
            }
        }
        c.steps += 1;
        c.damaged += step.damaged_area;
        c.total_area += u64::from(next.width) * u64::from(next.height);
        c.fallbacks += usize::from(step.full);
        let total = &mut totals[index];
        total.steps += 1;
        total.unchanged += usize::from(step.changed == 0);
        total.full += usize::from(step.full);
        total.damaged += step.damaged_area;
        total.changed += step.changed as u64;
        total.area += u64::from(next.width) * u64::from(next.height);
        if step.uncovered > 0 {
            c.failures += 1;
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

/// Runs the gate over `fixtures` and returns whether every step passed.
/// Each step is announced on stderr first, so an abort names its step.
pub fn run(
    fixtures: &[(&'static str, crate::TestBuilder)],
    viewport: ViewportMetrics,
    filter: Option<&str>,
    reuse: RecordingReuseMode,
) -> bool {
    let mut c = Counters::default();
    let mut totals: Vec<Totals> = MUTATIONS.iter().map(|_| Totals::default()).collect();
    let mut leaf_totals: Vec<Totals> = LEAF_MUTATIONS.iter().map(|_| Totals::default()).collect();
    for (id, builder) in fixtures {
        // A filter is an id prefix, or one exact id when it ends in `$`.
        let selected = filter.is_none_or(|filter| match filter.strip_suffix('$') {
            Some(exact) => id.len() == exact.len() && id.starts_with(exact),
            None => id.starts_with(filter),
        });
        if !selected {
            continue;
        }
        let Ok(engine) = builder(viewport) else {
            c.errors += 1;
            continue;
        };
        sequence(id, engine, reuse, MUTATIONS, targets, &mut totals, &mut c);
        let Ok(engine) = builder(viewport) else {
            c.errors += 1;
            continue;
        };
        sequence(
            id,
            engine,
            reuse,
            LEAF_MUTATIONS,
            leaves,
            &mut leaf_totals,
            &mut c,
        );
    }
    let Counters {
        steps,
        failures,
        fallbacks,
        errors,
        partial_failures,
        present_failures,
        partial_presents,
        presented_area,
        reuse_failures,
        damaged,
        total_area,
        reuse_total,
    } = c;
    println!(
        "damage-coverage: {steps} steps, {failures} with uncovered pixels, \
         {partial_failures} with a partial frame unequal to the full raster, \
         {present_failures} with a presented buffer unequal to the full raster, \
         {fallbacks} full-viewport, {errors} fixture errors; damaged area {:.1}% of the viewport",
        if total_area == 0 {
            0.0
        } else {
            damaged as f64 * 100.0 / total_area as f64
        }
    );
    println!(
        "  presented: {partial_presents} of {steps} steps by their damage only, \
         copying {:.1}% of the viewport",
        if total_area == 0 {
            0.0
        } else {
            presented_area as f64 * 100.0 / total_area as f64
        }
    );
    for ((name, _), total) in MUTATIONS
        .iter()
        .zip(&totals)
        .chain(LEAF_MUTATIONS.iter().zip(&leaf_totals))
    {
        let percent = |part: u64| {
            if total.area == 0 {
                0.0
            } else {
                part as f64 * 100.0 / total.area as f64
            }
        };
        println!(
            "  {name}: {} steps, {} unchanged, {} full-viewport; damaged {:.1}%, changed {:.1}%; \
             {} of {} fragment recordings would be reused",
            total.steps,
            total.unchanged,
            total.full,
            percent(total.damaged),
            percent(total.changed),
            total.reused,
            total.intervals
        );
    }
    if reuse != RecordingReuseMode::Off {
        print_reuse(reuse, &reuse_total, reuse_failures);
    }
    failures == 0 && partial_failures == 0 && present_failures == 0 && reuse_failures == 0
}

fn print_reuse(mode: RecordingReuseMode, total: &RecordingReuseReport, failures: usize) {
    let (name, verb) = match mode {
        RecordingReuseMode::DryRun => ("dry run", "would be reused"),
        RecordingReuseMode::On => ("on", "were replayed"),
        RecordingReuseMode::Verify => ("verify", "were replayed and checked"),
        RecordingReuseMode::Off => unreachable!("reuse is on"),
    };
    println!(
        "recording reuse ({name}): {} frames, {failures} mismatched intervals; \
         {} of {} fragment recordings {verb}, holding {} of {} operations",
        total.frames, total.reused, total.intervals, total.reused_operations, total.operations
    );
    let mut full: Vec<_> = total.full_frames.iter().collect();
    full.sort();
    for (reason, count) in full {
        println!("  full frame, {reason:?}: {count}");
    }
    let mut refusals: Vec<_> = total.refusals.iter().collect();
    refusals.sort();
    for (refusal, count) in refusals {
        println!("  not reused, {refusal:?}: {count}");
    }
}
