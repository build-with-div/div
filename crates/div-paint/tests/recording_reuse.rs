//! RFC 0006 A4 step 1: the recording-reuse dry run, on the real layout and
//! paint walk. The negative control names the wrong node as changed, as a
//! missed invalidation would, and the dry run must report the difference.

// These tests draw with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, ViewportMetrics};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_paint::{
    record_fragment_with_reuse, FullRecordReason, RecordingChanges, RecordingReuse,
    RecordingReuseMode,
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

/// Records the page, recolors `changed`, and records again, telling the
/// recording that `named` changed.
fn second_frame(
    scrolling: bool,
    scale: f64,
    changed: usize,
    named: Option<usize>,
    second_generation: u64,
) -> (div_paint::RecordingReuseReport, Vec<NodeId>) {
    let (mut doc, boxes) = page(scrolling);
    let fragment = layout(&doc);
    let viewport =
        ViewportMetrics::from_logical_size(f64::from(WIDTH), f64::from(HEIGHT), scale).unwrap();
    let mut reuse = RecordingReuse::new(RecordingReuseMode::DryRun);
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
    assert!(
        pixels(&before) != pixels(&after),
        "recoloring box {changed} must change the frame"
    );
    (reuse.take_report(), boxes)
}

#[test]
fn unchanged_siblings_would_be_reused_and_equal_their_fresh_recordings() {
    for scrolling in [false, true] {
        for scale in [1.0, 2.0] {
            let (report, _) = second_frame(scrolling, scale, 5, Some(5), 1);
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
            let (report, boxes) = second_frame(scrolling, scale, 5, Some(9), 1);
            let label = format!("scrolling {scrolling}, scale {scale}");
            assert_eq!(report.mismatches.len(), 1, "{label}: {report:?}");
            assert_eq!(report.mismatches[0].node, boxes[5], "{label}");
        }
    }
}

#[test]
fn a_new_layout_generation_records_in_full() {
    let (report, _) = second_frame(false, 1.0, 5, Some(5), 2);
    assert_eq!(report.full_frames.get(&FullRecordReason::Layout), Some(&1));
    assert_eq!((report.intervals, report.reused), (0, 0));
    assert!(report.mismatches.is_empty());
}

#[test]
fn an_unattributed_change_records_in_full() {
    let (report, _) = second_frame(true, 1.0, 5, None, 1);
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
