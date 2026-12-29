//! RFC 0006 A4: recording reuse on the real layout and paint walk, in the
//! dry run, replaying (`On`) and checking every frame both ways (`Verify`).
//! The negative controls name the wrong node as changed, as a missed
//! invalidation would: the dry run and `Verify` must report the difference,
//! and `On` must then paint the stale recording, which shows it replays.

// These tests draw with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, ViewportMetrics};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_paint::{
    record_fragment, record_fragment_with_reuse, FullRecordReason, RecordingChanges,
    RecordingReuse, RecordingReuseMode,
};
use div_style::{Color, Overflow, StyleProperty};

const WIDTH: f32 = 160.0;
const HEIGHT: f32 = 120.0;
const BOXES: usize = 12;

/// Twelve boxes in a column. When `scrolling`, they overflow a scrolling
/// root, so the walk records them in the viewport's nested content layer.
fn page(scrolling: bool) -> (Document, Vec<NodeId>) {
    let mut doc = Document::new();
    let root = doc.root();
    doc.apply_style_property(
        root,
        StyleProperty::BackgroundColor,
        &Color::WHITE.into(),
        (WIDTH, HEIGHT),
    )
    .unwrap();
    if scrolling {
        doc.apply_style_property(
            root,
            StyleProperty::OverflowY,
            &Overflow::Scroll.into(),
            (WIDTH, HEIGHT),
        )
        .unwrap();
    }
    let height = if scrolling { 20.0 } else { 8.0 };
    let mut boxes = Vec::new();
    for index in 0..BOXES {
        let node = doc.create_node(ElementTag::Div);
        let style = doc.node(node).style.derive(|style| {
            style.display = div_style::Display::Block;
            style.width = div_geometry::Length::px(40.0 + index as f32 * 5.0);
            style.height = div_geometry::Length::px(height);
            // Each box is then its own stacking context, which paints its
            // background inside its own recording (an in-flow block's
            // background is painted by its stacking context's).
            style.opacity = 0.5;
        });
        doc.node_mut(node).style = style;
        doc.append_child(root, node);
        set_background(
            &mut doc,
            node,
            Color::from_rgba8(10 * index as u8, 120, 200, 255),
        );
        boxes.push(node);
    }
    (doc, boxes)
}

fn pixels(picture: &div_paint::RecordedPicture) -> Vec<u8> {
    let mut surface = div_paint::rasterize_picture(picture).unwrap();
    let image = surface.image_snapshot();
    let info = image
        .image_info()
        .with_color_type(skia_safe::ColorType::RGBA8888);
    let mut bytes = vec![0; info.compute_min_byte_size()];
    assert!(image.read_pixels(
        &info,
        &mut bytes,
        info.min_row_bytes(),
        (0, 0),
        skia_safe::image::CachingHint::Allow
    ));
    bytes
}

fn layout(doc: &Document) -> Fragment {
    let space = ConstraintSpace::for_root(
        LayoutUnit::from_f64(f64::from(WIDTH)),
        LayoutUnit::from_f64(f64::from(HEIGHT)),
    );
    block_layout(doc, doc.root(), &space)
}

fn set_background(doc: &mut Document, node: NodeId, color: Color) {
    doc.apply_style_property(
        node,
        StyleProperty::BackgroundColor,
        &color.into(),
        (WIDTH, HEIGHT),
    )
    .unwrap();
}

fn recolor(doc: &mut Document, node: NodeId) {
    set_background(doc, node, Color::from_rgba8(250, 20, 20, 255));
}

/// The second frame: its reuse report, the boxes, its pixels and the
/// pixels of the same document recorded fresh.
struct Second {
    report: div_paint::RecordingReuseReport,
    boxes: Vec<NodeId>,
    pixels: Vec<u8>,
    fresh: Vec<u8>,
}

/// Records the page, recolors `changed`, and records again in `mode`,
/// telling the recording that `named` changed.
fn second_frame(
    mode: RecordingReuseMode,
    scrolling: bool,
    scale: f64,
    changed: usize,
    named: Option<usize>,
    second_generation: u64,
) -> Second {
    let (mut doc, boxes) = page(scrolling);
    let fragment = layout(&doc);
    let viewport =
        ViewportMetrics::from_logical_size(f64::from(WIDTH), f64::from(HEIGHT), scale).unwrap();
    let mut reuse = RecordingReuse::new(mode);
    let before = record_fragment_with_reuse(
        &doc,
        &fragment,
        viewport,
        &mut reuse,
        1,
        RecordingChanges::Nodes(Vec::new()),
    )
    .unwrap();
    let first = reuse.take_report();
    assert_eq!(
        first
            .full_frames
            .get(&FullRecordReason::NoPreviousRecording),
        Some(&1)
    );
    recolor(&mut doc, boxes[changed]);
    let changes = match named {
        Some(named) => RecordingChanges::Nodes(vec![boxes[named]]),
        None => RecordingChanges::Unknown(FullRecordReason::Unattributed),
    };
    let after = record_fragment_with_reuse(
        &doc,
        &fragment,
        viewport,
        &mut reuse,
        second_generation,
        changes,
    )
    .unwrap();
    let fresh = pixels(&record_fragment(&doc, &fragment, viewport).unwrap());
    assert!(
        pixels(&before) != fresh,
        "recoloring box {changed} must change the frame"
    );
    Second {
        report: reuse.take_report(),
        boxes,
        pixels: pixels(&after),
        fresh,
    }
}

#[test]
fn unchanged_siblings_would_be_reused_and_equal_their_fresh_recordings() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let Second { report, .. } =
                second_frame(RecordingReuseMode::DryRun, scrolling, scale, 5, Some(5), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            assert!(
                report.mismatches.is_empty(),
                "{label}: {:?}",
                report.mismatches
            );
            assert!(
                report.full_frames.is_empty(),
                "{label}: {:?}",
                report.full_frames
            );
            assert_eq!(report.reused, (BOXES - 1) as u64, "{label}: {report:?}");
            assert!(report.reused_operations > 0, "{label}");
        }
    }
}

#[test]
fn a_change_named_on_the_wrong_node_is_reported() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let Second { report, boxes, .. } =
                second_frame(RecordingReuseMode::DryRun, scrolling, scale, 5, Some(9), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            assert_eq!(report.mismatches.len(), 1, "{label}: {report:?}");
            assert_eq!(report.mismatches[0].node, boxes[5], "{label}");
        }
    }
}

#[test]
fn a_new_layout_generation_records_in_full() {
    let Second { report, .. } = second_frame(RecordingReuseMode::DryRun, false, 1.0, 5, Some(5), 2);
    assert_eq!(report.full_frames.get(&FullRecordReason::Layout), Some(&1));
    assert_eq!((report.intervals, report.reused), (0, 0));
    assert!(report.mismatches.is_empty());
}

#[test]
fn an_unattributed_change_records_in_full() {
    let Second { report, .. } = second_frame(RecordingReuseMode::DryRun, true, 1.0, 5, None, 1);
    assert_eq!(
        report.full_frames.get(&FullRecordReason::Unattributed),
        Some(&1)
    );
    assert_eq!((report.intervals, report.reused), (0, 0));
    assert!(report.mismatches.is_empty());
}

#[test]
fn off_keeps_nothing() {
    let (doc, _) = page(false);
    let fragment = layout(&doc);
    let viewport =
        ViewportMetrics::from_logical_size(f64::from(WIDTH), f64::from(HEIGHT), 1.0).unwrap();
    let mut reuse = RecordingReuse::new(RecordingReuseMode::Off);
    for _ in 0..2 {
        record_fragment_with_reuse(
            &doc,
            &fragment,
            viewport,
            &mut reuse,
            1,
            RecordingChanges::Nodes(Vec::new()),
        )
        .unwrap();
    }
    let report = reuse.take_report();
    assert_eq!((report.frames, report.intervals), (0, 0));
}

#[test]
fn on_replays_unchanged_siblings_and_paints_the_fresh_frame() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let second = second_frame(RecordingReuseMode::On, scrolling, scale, 5, Some(5), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            let report = &second.report;
            assert!(
                report.mismatches.is_empty(),
                "{label}: {:?}",
                report.mismatches
            );
            assert_eq!(report.reused, (BOXES - 1) as u64, "{label}: {report:?}");
            assert!(
                second.pixels == second.fresh,
                "{label}: replayed pixels differ"
            );
        }
    }
}

#[test]
fn verify_finds_no_difference_when_the_change_is_named() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let second = second_frame(RecordingReuseMode::Verify, scrolling, scale, 5, Some(5), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            let report = &second.report;
            assert!(
                report.mismatches.is_empty(),
                "{label}: {:?}",
                report.mismatches
            );
            assert_eq!(report.reused, (BOXES - 1) as u64, "{label}: {report:?}");
            assert!(
                second.pixels == second.fresh,
                "{label}: the kept frame is not the fresh one"
            );
        }
    }
}

#[test]
fn verify_reports_a_change_named_on_the_wrong_node() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let second = second_frame(RecordingReuseMode::Verify, scrolling, scale, 5, Some(9), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            let whole: Vec<_> = second
                .report
                .mismatches
                .iter()
                .filter(|m| m.detail.starts_with("whole recording"))
                .collect();
            assert_eq!(whole.len(), 1, "{label}: {:?}", second.report.mismatches);
            // Verify returns the fresh recording, never the replayed one.
            assert!(second.pixels == second.fresh, "{label}");
        }
    }
}

#[test]
fn on_with_a_missed_change_paints_the_stale_recording() {
    let second = second_frame(RecordingReuseMode::On, false, 1.0, 5, Some(9), 1);
    assert!(
        second.pixels != second.fresh,
        "box 5 was replayed from before its change, so the frame must differ"
    );
}

/// A recording made by replaying is kept and replayed again: three frames,
/// a different box changed in each, checked both ways every frame.
#[test]
fn replayed_recordings_are_kept_and_replayed_again() {
    for scrolling in [false, true] {
        let (mut doc, boxes) = page(scrolling);
        let fragment = layout(&doc);
        let viewport =
            ViewportMetrics::from_logical_size(f64::from(WIDTH), f64::from(HEIGHT), 1.0).unwrap();
        let mut reuse = RecordingReuse::new(RecordingReuseMode::Verify);
        let mut on = RecordingReuse::new(RecordingReuseMode::On);
        let first = RecordingChanges::Nodes(Vec::new());
        record_fragment_with_reuse(&doc, &fragment, viewport, &mut reuse, 1, first.clone())
            .unwrap();
        record_fragment_with_reuse(&doc, &fragment, viewport, &mut on, 1, first).unwrap();
        for changed in [5, 2, 9] {
            recolor(&mut doc, boxes[changed]);
            let changes = RecordingChanges::Nodes(vec![boxes[changed]]);
            record_fragment_with_reuse(&doc, &fragment, viewport, &mut reuse, 1, changes.clone())
                .unwrap();
            let replayed =
                record_fragment_with_reuse(&doc, &fragment, viewport, &mut on, 1, changes).unwrap();
            let fresh = record_fragment(&doc, &fragment, viewport).unwrap();
            assert!(
                pixels(&replayed) == pixels(&fresh),
                "scrolling {scrolling}, box {changed}: replayed pixels differ"
            );
        }
        let report = reuse.take_report();
        assert!(
            report.mismatches.is_empty(),
            "scrolling {scrolling}: {:?}",
            report.mismatches
        );
        assert_eq!(
            report.reused,
            3 * (BOXES - 1) as u64,
            "scrolling {scrolling}: {report:?}"
        );
        let on = on.take_report();
        assert!(
            on.mismatches.is_empty(),
            "scrolling {scrolling}: {:?}",
            on.mismatches
        );
        assert_eq!(
            on.reused,
            3 * (BOXES - 1) as u64,
            "scrolling {scrolling}: {on:?}"
        );
    }
}

/// Text in a CSS opacity group keeps its LCD antialiasing when the group is
/// replayed, as in a fresh recording.
#[test]
fn replayed_opacity_groups_keep_lcd_text() {
    let mut doc = Document::new_with_raster_configuration(
        div_text::FontCollection::system(),
        div_geometry::RasterConfiguration::chromium_linux_lcd(),
        1.0,
    );
    let root = doc.root();
    set_background(&mut doc, root, Color::WHITE);
    let mut boxes = Vec::new();
    for _ in 0..2 {
        let node = doc.create_node(ElementTag::Div);
        doc.node_mut(node).style = doc.node(node).style.derive(|style| {
            style.display = div_style::Display::Block;
            style.height = div_geometry::Length::px(40.0);
            style.opacity = 0.6;
        });
        doc.append_child(root, node);
        let text = doc.create_node(ElementTag::Text);
        doc.node_mut(text).text = Some("minimum willow".into());
        doc.append_child(node, text);
        boxes.push(node);
    }
    let fragment = layout(&doc);
    let viewport =
        ViewportMetrics::from_logical_size(f64::from(WIDTH), f64::from(HEIGHT), 1.0).unwrap();
    let mut reuse = RecordingReuse::new(RecordingReuseMode::On);
    let mut record = |doc: &Document, changes: Vec<NodeId>| {
        let changes = RecordingChanges::Nodes(changes);
        record_fragment_with_reuse(doc, &fragment, viewport, &mut reuse, 1, changes).unwrap()
    };
    record(&doc, Vec::new());
    recolor(&mut doc, boxes[0]);
    let replayed = pixels(&record(&doc, vec![boxes[0]]));
    let fresh = pixels(&record_fragment(&doc, &fragment, viewport).unwrap());
    // The second group is on white, so only LCD text has colour in it.
    let second = |pixels: &[u8]| pixels[(WIDTH as usize * 40 * 4)..].to_vec();
    let colored = second(&fresh)
        .chunks_exact(4)
        .any(|pixel| pixel[0] != pixel[1] || pixel[1] != pixel[2]);
    assert!(second(&fresh).chunks_exact(4).any(|pixel| pixel[1] < 255));
    assert_eq!(
        colored,
        !cfg!(target_os = "macos"),
        "CoreText draws grey text"
    );
    assert!(replayed == fresh, "the replayed group lost its LCD text");
    assert!(reuse.take_report().reused > 0);
}
