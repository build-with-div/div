//! Recording reuse (RFC 0006 A4), step 1: deciding which fragment
//! recordings a frame could reuse, and checking that each would be exact.
//!
//! A fragment's recording is the run of program operations between its
//! fragment-phase `EnterOwner` and the matching `ExitOwner` (an interval).
//! When a frame is recorded with a [`RecordingReuse`] in
//! [`RecordingReuseMode::DryRun`], every interval of the program capture is
//! kept for the next frame. In the next frame, each fragment interval is
//! given a decision when it is entered: it may reuse the kept interval with
//! the same owner and occurrence only if all of these hold:
//!
//! - no layout ran since the kept recording (the same fragment tree), and
//!   no change since then is unattributed or structural (the caller says
//!   so through [`RecordingChanges`]);
//! - the fragment has a node, and no changed node is that node, one of its
//!   ancestors or one of its descendants;
//! - the state at entry is the same: the device matrix, the clip and layer
//!   state, the save depth, the fragment's paint offset, the painter's
//!   walk state and the canvas's opacity and LCD text state;
//! - no opacity group is waiting to fold its one draw, at entry or exit;
//! - the kept interval left the painter's walk state as it found it, apart
//!   from appending to the content background log, made
//!   no draw outside the observed facade, and holds only operations this
//!   module can compare exactly.
//!
//! The entries an interval appends to the content background log are part
//! of its recording: they are kept with it and compared in order, bit for
//! bit. Painting only appends to that log while a fragment inside it is
//! painted (`painter::BackgroundRecordingScope` asserts it).
//!
//! The dry run always records the frame fresh. After the frame, every
//! interval that would have been reused is compared, operation by
//! operation, with the fresh interval, and any difference is reported as a
//! mismatch. Nested intervals inside one that would be reused are covered by
//! that comparison and are not counted again.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;

use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use skia_safe::{Canvas, Flattenable, Image, Paint, Picture, M44};

use crate::paint_program::{OwnedDraw, PaintProgramOwner, ProgramOperation, RecordedPaintProgram};
use crate::painter::BackgroundAnnotation;

/// How a recording uses the previous frame's recording. Not stable API:
/// it exists for the reuse gate and may change in any release.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordingReuseMode {
    /// Record every frame fresh and keep nothing.
    #[default]
    Off,
    /// Record every frame fresh, decide which intervals could have been
    /// reused, and compare each of them with its fresh recording.
    DryRun,
    /// Replay each interval that may be reused instead of painting it.
    On,
    /// Record each frame twice, once as `On` and once fresh, keep and return
    /// the fresh recording, and report every difference between the two
    /// whole recordings as a mismatch.
    Verify,
}

/// What changed since the previous recording. Not stable API.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub enum RecordingChanges {
    /// Something changed that is not attributed to nodes, or that changed
    /// the tree's structure: nothing may be reused.
    Unknown(FullRecordReason),
    /// Only these nodes changed.
    Nodes(Vec<NodeId>),
}

/// Why a whole frame was recorded without any reuse. Not stable API.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FullRecordReason {
    /// There is no kept recording.
    NoPreviousRecording,
    /// Layout ran since the kept recording.
    Layout,
    /// A node was inserted or removed since the kept recording.
    Structure,
    /// A change since the kept recording is not attributed to a node.
    Unattributed,
    /// The viewport or raster configuration changed.
    Viewport,
    /// The kept recording has a draw that escaped the observed facade.
    IncompletePrevious,
}

/// Why one interval would not be reused. Not stable API.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReuseRefusal {
    /// The node, an ancestor or a descendant changed.
    ChangedNode,
    /// The fragment has no node, so what it holds is not known by node.
    Anonymous,
    /// The kept recording has no interval with this owner and occurrence.
    NotKept,
    /// The state at entry differs from the kept interval's.
    EntryState,
    /// An opacity group is waiting to fold its one draw.
    OpenOpacityFold,
    /// The kept interval changed the painter's walk state; the value names
    /// the first piece of state that changed (see `painter::WALK_STATE_NAMES`).
    WalkSideEffect(u8),
    /// The kept interval has a draw that escaped the observed facade.
    Escaped,
    /// The kept interval holds an operation that is not compared exactly.
    NotComparable(NotComparable),
}

/// Operations the comparison does not compare exactly in step 1. Not stable
/// API.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotComparable {
    /// A paint with a shader, filter, mask filter, path effect or
    /// non-mode blender.
    PaintEffect,
    /// A nested picture.
    Picture,
    /// A text blob without a registered content fingerprint.
    UnregisteredTextBlob,
}

/// One reused interval that differs from its fresh recording. Not stable API.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub struct ReuseMismatch {
    pub node: NodeId,
    pub owns_element_box: bool,
    pub occurrence: u32,
    /// The capture layer: 0 for the document canvas, then nested captures
    /// in the order they first enter a fragment.
    pub layer: usize,
    pub detail: String,
}

/// Counts over every frame recorded with reuse. Not stable API.
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct RecordingReuseReport {
    pub frames: u64,
    /// Frames recorded without any reuse decision, by reason.
    pub full_frames: HashMap<FullRecordReason, u64>,
    /// Outermost fragment intervals given a decision.
    pub intervals: u64,
    /// Outermost intervals that would be reused.
    pub reused: u64,
    /// Operations inside intervals that would be reused.
    pub reused_operations: u64,
    /// Operations in all captured programs.
    pub operations: u64,
    pub refusals: HashMap<ReuseRefusal, u64>,
    pub mismatches: Vec<ReuseMismatch>,
}

/// The state a recording keeps for the next frame. Not stable API.
#[doc(hidden)]
#[derive(Default)]
pub struct RecordingReuse {
    mode: RecordingReuseMode,
    kept: Option<Kept>,
    report: RecordingReuseReport,
    /// Kept in every mode: it decides only what the picture leaves out.
    pub(crate) ink: crate::offscreen::InkMemory,
}

impl RecordingReuse {
    pub fn new(mode: RecordingReuseMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn mode(&self) -> RecordingReuseMode {
        self.mode
    }

    /// Changes the mode and forgets the kept recording.
    pub fn set_mode(&mut self, mode: RecordingReuseMode) {
        self.mode = mode;
        self.kept = None;
    }

    /// Forgets the kept recording, so the next frame records in full.
    pub fn forget(&mut self) {
        self.kept = None;
        self.ink = Default::default();
    }

    pub fn report(&self) -> &RecordingReuseReport {
        &self.report
    }

    pub fn take_report(&mut self) -> RecordingReuseReport {
        std::mem::take(&mut self.report)
    }
}

/// What decides a whole frame's paint besides the fragment tree.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FrameKey {
    pub(crate) viewport: div_geometry::ViewportMetrics,
    pub(crate) raster: div_geometry::RasterConfiguration,
    pub(crate) layout_generation: u64,
}

#[derive(Clone)]
struct Kept {
    frame: FrameKey,
    layers: Vec<KeptLayer>,
}

#[derive(Clone)]
struct KeptLayer {
    program: RecordedPaintProgram,
    blobs: HashMap<u32, u64>,
    intervals: HashMap<(NodeId, bool, u32), KeptInterval>,
    /// Each interval's key by the index of its `EnterOwner`.
    by_start: HashMap<usize, (NodeId, bool, u32)>,
}

#[derive(Clone)]
struct KeptInterval {
    range: Range<usize>,
    entry: EntryKey,
    refusal: Option<ReuseRefusal>,
    annotations: Vec<BackgroundAnnotation>,
}

/// The state at an interval's entry.
#[derive(Clone, PartialEq)]
struct EntryKey {
    matrix: [u32; 16],
    level: Option<u64>,
    save_depth: usize,
    offset: Option<(i32, i32)>,
    walk: [u64; crate::painter::WALK_STATES],
    opacity: crate::paint_record::ReuseOpacityState,
    /// Whether a content background log is open.
    log_open: bool,
}

struct OpenInterval {
    canvas: usize,
    layer: usize,
    owner: PaintProgramOwner,
    occurrence: u32,
    start: usize,
    entry: EntryKey,
    escaped: bool,
    /// The background log's generation and length at entry.
    log: (u64, Option<usize>),
    decision: Option<usize>,
    /// Whether this interval holds a count in `Session::reusing`.
    in_reuse: bool,
}

struct FinishedInterval {
    owner: PaintProgramOwner,
    occurrence: u32,
    range: Range<usize>,
    entry: EntryKey,
    refusal: Option<ReuseRefusal>,
    /// The content background entries the interval appended, in order.
    annotations: Vec<BackgroundAnnotation>,
}

struct Decision {
    layer: usize,
    owner: PaintProgramOwner,
    occurrence: u32,
    kept_range: Range<usize>,
    kept_annotations: Vec<BackgroundAnnotation>,
    /// The index of the fresh interval in its layer's finished list.
    finished: Option<usize>,
}

struct Session {
    /// Whether intervals that may be reused are replayed (`On`).
    replay: bool,
    /// Nodes that changed, and every ancestor of one, when reuse is open.
    changed: Option<(HashSet<NodeId>, HashSet<NodeId>)>,
    kept: Option<Kept>,
    /// Live capturing canvases and their layer index.
    canvases: Vec<(usize, usize)>,
    next_layer: usize,
    open: Vec<OpenInterval>,
    finished: Vec<Vec<FinishedInterval>>,
    programs: Vec<Option<RecordedPaintProgram>>,
    occurrences: HashMap<(usize, NodeId, bool), u32>,
    decisions: Vec<Decision>,
    /// Open intervals whose decision is to reuse.
    reusing: usize,
    intervals: u64,
    refusals: HashMap<ReuseRefusal, u64>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

fn canvas_id(canvas: &Canvas) -> usize {
    canvas as *const Canvas as usize
}

/// Runs `record` with a reuse session and updates `reuse` from it.
pub(crate) fn with_session<T>(
    reuse: &mut RecordingReuse,
    doc: &Document,
    frame: FrameKey,
    changes: RecordingChanges,
    record: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    reuse.report.frames += 1;
    let replay = reuse.mode == RecordingReuseMode::On;
    let kept = reuse.kept.take();
    let full = match (&changes, &kept) {
        (RecordingChanges::Unknown(reason), _) => Some(*reason),
        (_, None) => Some(FullRecordReason::NoPreviousRecording),
        (_, Some(kept)) if kept.frame.layout_generation != frame.layout_generation => {
            Some(FullRecordReason::Layout)
        }
        (_, Some(kept)) if kept.frame != frame => Some(FullRecordReason::Viewport),
        (_, Some(kept))
            if kept
                .layers
                .iter()
                .any(|layer| !layer.program.reasons.is_empty()) =>
        {
            Some(FullRecordReason::IncompletePrevious)
        }
        _ => None,
    };
    let changed = match (full, changes) {
        (None, RecordingChanges::Nodes(nodes)) => {
            let changed: HashSet<NodeId> = nodes.into_iter().collect();
            let mut ancestors = HashSet::new();
            for &node in &changed {
                let mut at = node;
                while !at.is_none() && ancestors.insert(at) {
                    at = doc.node(at).parent;
                }
            }
            Some((changed, ancestors))
        }
        _ => None,
    };
    if let Some(reason) = full {
        *reuse.report.full_frames.entry(reason).or_default() += 1;
    }
    SESSION.with(|session| {
        *session.borrow_mut() = Some(Session {
            replay,
            changed,
            kept: if full.is_none() { kept } else { None },
            canvases: Vec::new(),
            next_layer: 0,
            open: Vec::new(),
            finished: Vec::new(),
            programs: Vec::new(),
            occurrences: HashMap::new(),
            decisions: Vec::new(),
            reusing: 0,
            intervals: 0,
            refusals: HashMap::new(),
        })
    });
    let result = record();
    let session = SESSION
        .with(|session| session.borrow_mut().take())
        .expect("reuse session");
    if result.is_ok() {
        finish(reuse, frame, session);
    }
    result
}

/// Records the frame twice with `record` (RecordingReuseMode::Verify):
/// first replaying what may be reused, then fresh as the dry run does. The
/// fresh recording is kept and returned; every difference between the two
/// whole recordings is reported as a mismatch.
pub(crate) fn verify<T>(
    reuse: &mut RecordingReuse,
    doc: &Document,
    frame: FrameKey,
    changes: RecordingChanges,
    record: impl Fn() -> Result<T, String>,
) -> Result<T, String> {
    let mut with_reuse = RecordingReuse {
        mode: RecordingReuseMode::On,
        kept: reuse.kept.clone(),
        ..RecordingReuse::default()
    };
    with_session(&mut with_reuse, doc, frame, changes.clone(), &record)?;
    reuse.mode = RecordingReuseMode::DryRun;
    let result = with_session(reuse, doc, frame, changes, &record);
    reuse.mode = RecordingReuseMode::Verify;
    let result = result?;
    // The replaying pass's own check of each replayed interval against the
    // interval it replayed.
    reuse
        .report
        .mismatches
        .extend(with_reuse.report.mismatches.drain(..));
    if let Some(detail) = whole_difference(with_reuse.kept.as_ref(), reuse.kept.as_ref()) {
        reuse.report.mismatches.push(ReuseMismatch {
            node: NodeId::NONE,
            owns_element_box: false,
            occurrence: 0,
            layer: detail.0,
            detail: detail.1,
        });
    }
    Ok(result)
}

/// The first difference between two whole recordings: the layer and what
/// differs.
fn whole_difference(replayed: Option<&Kept>, fresh: Option<&Kept>) -> Option<(usize, String)> {
    let (replayed, fresh) = match (replayed, fresh) {
        (None, None) => return None,
        (Some(replayed), Some(fresh)) => (replayed, fresh),
        (replayed, _) => {
            return Some((
                0,
                format!(
                    "whole recording: only the {} pass kept a recording",
                    if replayed.is_some() {
                        "replaying"
                    } else {
                        "fresh"
                    }
                ),
            ))
        }
    };
    if replayed.layers.len() != fresh.layers.len() {
        return Some((
            0,
            format!(
                "whole recording: {} layers replayed, {} fresh",
                replayed.layers.len(),
                fresh.layers.len()
            ),
        ));
    }
    for (layer, (a, b)) in replayed.layers.iter().zip(&fresh.layers).enumerate() {
        let (pa, pb) = (&a.program, &b.program);
        let difference = compare(
            Side {
                program: pa,
                blobs: &a.blobs,
            },
            0..pa.operations.len(),
            Side {
                program: pb,
                blobs: &b.blobs,
            },
            0..pb.operations.len(),
        )
        .err()
        .or_else(|| {
            (format!("{:?}", pa.source_events) != format!("{:?}", pb.source_events)).then(|| {
                format!(
                    "source events: {} replayed, {} fresh, or their values differ",
                    pa.source_events.len(),
                    pb.source_events.len()
                )
            })
        })
        .or_else(|| {
            (pa.canvas_queries != pb.canvas_queries).then(|| {
                format!(
                    "canvas queries: {} replayed, {} fresh",
                    pa.canvas_queries, pb.canvas_queries
                )
            })
        })
        .or_else(|| {
            (pa.reasons != pb.reasons).then(|| {
                format!(
                    "incomplete reasons: {:?} replayed, {:?} fresh",
                    pa.reasons, pb.reasons
                )
            })
        });
        if let Some(difference) = difference {
            return Some((layer, format!("whole recording: {difference}")));
        }
    }
    None
}

fn layer_of(session: &mut Session, canvas: usize) -> usize {
    if let Some(&(_, layer)) = session.canvases.iter().find(|(c, _)| *c == canvas) {
        return layer;
    }
    let layer = session.next_layer;
    session.next_layer += 1;
    session.canvases.push((canvas, layer));
    if session.finished.len() <= layer {
        session.finished.resize_with(layer + 1, Vec::new);
        session.programs.resize_with(layer + 1, || None);
    }
    layer
}

fn has_dirty_ancestor_or_self(
    changed: &HashSet<NodeId>,
    doc: Option<&Document>,
    node: NodeId,
) -> bool {
    let Some(doc) = doc else {
        // Without the document the ancestors are unknown.
        return true;
    };
    let mut at = node;
    while !at.is_none() {
        if changed.contains(&at) {
            return true;
        }
        at = doc.node(at).parent;
    }
    false
}

/// A fragment-phase owner is entered on a capturing canvas. `start` is the
/// index its `EnterOwner` operation will take. Returns true when the
/// fragment's kept recording is to be replayed ([`replay`]) instead of
/// painting the fragment.
pub(crate) fn enter_fragment(
    canvas: &Canvas,
    owner: PaintProgramOwner,
    start: usize,
    offset: Option<PhysicalOffset>,
    doc: Option<&Document>,
) -> bool {
    if !SESSION.with(|session| session.borrow().is_some()) {
        return false;
    }
    let entry = EntryKey {
        matrix: m44_bits(&canvas.local_to_device()),
        level: crate::damage::level_state(canvas),
        save_depth: canvas.save_count(),
        offset: offset.map(|offset| (offset.left.raw(), offset.top.raw())),
        walk: crate::painter::walk_state(),
        opacity: crate::paint_record::reuse_opacity_state(canvas),
        log_open: crate::painter::annotation_log_mark().1.is_some(),
    };
    SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let Some(session) = session.as_mut() else {
            return false;
        };
        let id = canvas_id(canvas);
        let layer = layer_of(session, id);
        let occurrence = {
            let count = session
                .occurrences
                .entry((layer, owner.node_id, owner.owns_element_box))
                .or_default();
            *count += 1;
            *count - 1
        };
        let mut decision = None;
        let mut in_reuse = false;
        if session.reusing > 0 {
            // Inside an interval that would be reused: covered by it.
            session.reusing += 1;
            in_reuse = true;
        } else if session.changed.is_some() {
            session.intervals += 1;
            let refusal = decide(session, layer, owner, occurrence, &entry, doc);
            match refusal {
                Ok((kept_range, kept_annotations)) => {
                    decision = Some(session.decisions.len());
                    session.decisions.push(Decision {
                        layer,
                        owner,
                        occurrence,
                        kept_range,
                        kept_annotations,
                        finished: None,
                    });
                    session.reusing += 1;
                    in_reuse = true;
                }
                Err(refusal) => *session.refusals.entry(refusal).or_default() += 1,
            }
        }
        session.open.push(OpenInterval {
            canvas: id,
            layer,
            owner,
            occurrence,
            start,
            entry,
            escaped: false,
            log: crate::painter::annotation_log_mark(),
            decision,
            in_reuse,
        });
        session.replay && decision.is_some()
    })
}

/// What one nested owner of a replayed interval needs when it is left.
struct NestedOwner {
    /// For a fragment-phase owner: its `EnterOwner` index in the kept
    /// program and in this recording, and its occurrence in this recording.
    fragment: Option<(usize, usize, u32)>,
}

/// Replays the kept recording of the fragment interval just entered on
/// `canvas`, which [`enter_fragment`] decided to reuse. The interval's own
/// `EnterOwner` and `ExitOwner` are the painter's; every operation between
/// them goes through the same facade a fresh walk paints through, so the
/// capture, the damage observer and opacity folding see what they would
/// have seen. Nested fragment intervals are kept again with their kept
/// state, at their new place.
pub(crate) fn replay(canvas: &Canvas) {
    use crate::paint_program::{self as program, PaintOwnerPhase};
    use crate::paint_record::PaintCanvas;
    // Painting through the facade re-enters this module, so nothing of the
    // session stays borrowed while it runs. Nested intervals are inside one
    // being reused, so they take no decision and need no kept recording.
    let (kept, layer, kept_range, annotations) = SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let session = session.as_mut().expect("a reuse session");
        let id = canvas_id(canvas);
        let open = session
            .open
            .iter()
            .rev()
            .find(|open| open.canvas == id)
            .expect("an entered interval");
        let decision = &session.decisions[open.decision.expect("a decision to reuse")];
        (
            session.kept.take().expect("a kept recording"),
            decision.layer,
            decision.kept_range.clone(),
            decision.kept_annotations.clone(),
        )
    });
    let kept_layer = &kept.layers[layer];
    let operations = &kept_layer.program.operations;
    let tracked: &dyn PaintCanvas = canvas;
    let base = program::capture_base_save_count(canvas).expect("a capture");
    let new_start = program::operation_count(canvas).expect("a capture") - 1;
    let mut owners: Vec<NestedOwner> = Vec::new();
    for index in kept_range.start + 1..kept_range.end - 1 {
        match &operations[index] {
            ProgramOperation::Save => {
                tracked.save();
            }
            ProgramOperation::OpacityBarrier => {
                tracked.legacy_helper_boundary();
            }
            ProgramOperation::SaveLayerAlpha(bounds, alpha, preserve_lcd_text) => {
                tracked.save_alpha_layer_tracked(*bounds, *alpha, *preserve_lcd_text);
            }
            ProgramOperation::SaveLayer {
                bounds,
                paint,
                flags,
            } => {
                tracked.save_layer_owned(*bounds, paint.as_ref(), *flags);
            }
            ProgramOperation::SaveLayerBackdrop(paint, backdrop, area, flags) => {
                tracked.save_layer_backdrop(paint, backdrop, *area, *flags);
            }
            ProgramOperation::Restore => {
                tracked.restore();
            }
            ProgramOperation::RestoreTo(count) => {
                tracked.restore_to_count(base + count);
            }
            ProgramOperation::Translate(offset) => {
                tracked.translate(*offset);
            }
            ProgramOperation::Scale(scale) => {
                tracked.scale(*scale);
            }
            ProgramOperation::Rotate(angle, point) => {
                tracked.rotate(*angle, *point);
            }
            ProgramOperation::Concat(matrix) => {
                tracked.concat(matrix);
            }
            ProgramOperation::Concat44(matrix) => {
                tracked.concat_44(matrix);
            }
            // A device matrix: the interval is replayed only at the same
            // device matrix and save depth it was recorded at.
            ProgramOperation::SetMatrix(matrix) => {
                tracked.set_matrix(matrix);
            }
            ProgramOperation::ClipRect(rect, op, aa) => {
                tracked.clip_rect(rect, *op, *aa);
            }
            ProgramOperation::ClipRRect(rect, op, aa) => {
                tracked.clip_rrect(rect, *op, *aa);
            }
            ProgramOperation::ClipPath(path, op, aa) => {
                path.with_path(|path| tracked.clip_path(path, *op, *aa));
            }
            ProgramOperation::Draw(draw) => {
                let draw = &kept_layer.program.chunks[*draw].draw;
                if let OwnedDraw::TextBlob(blob, _, _) = draw {
                    // The registry is cleared when a recording starts; the
                    // blob is drawn again without being rebuilt.
                    if let Some(&fingerprint) = kept_layer.blobs.get(&blob.unique_id()) {
                        div_text::blob_fingerprint::register_text_blob_fingerprint(
                            blob,
                            fingerprint,
                        );
                    }
                }
                draw.replay(tracked);
            }
            ProgramOperation::EnterOwner(owner, phase, role) => {
                let at = program::operation_count(canvas).expect("a capture");
                program::replay_enter_owner(canvas, *owner, *phase, *role);
                let fragment = (*phase == PaintOwnerPhase::Fragment).then(|| {
                    let occurrence = next_occurrence(canvas, *owner);
                    (index, at, occurrence)
                });
                owners.push(NestedOwner { fragment });
            }
            ProgramOperation::ExitOwner => {
                program::replay_exit_owner(canvas);
                let nested = owners.pop().expect("a nested owner");
                if let Some((kept_start, at, occurrence)) = nested.fragment {
                    let end = program::operation_count(canvas).expect("a capture");
                    keep_nested(canvas, kept_layer, kept_start, at..end, occurrence);
                }
            }
            ProgramOperation::Property(_) => {
                program::record_operation(canvas, operations[index].clone());
            }
        }
    }
    assert!(owners.is_empty(), "a kept interval's owners are balanced");
    let events: Vec<_> = kept_layer
        .program
        .source_events
        .iter()
        .filter(|event| event.operation > kept_range.start && event.operation < kept_range.end)
        .cloned()
        .collect();
    let queries = events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                crate::source_layer_program::PaintSourceEventKind::CanvasQuery
            )
        })
        .count();
    program::replay_side_metadata(
        canvas,
        &events,
        new_start as isize - kept_range.start as isize,
        queries,
    );
    let appended = crate::painter::append_annotations(&annotations);
    debug_assert!(appended, "the entry state holds whether a log is open");
    SESSION.with(|session| {
        if let Some(session) = session.borrow_mut().as_mut() {
            session.kept = Some(kept);
        }
    });
}

/// Counts one more fragment interval of `owner` on `canvas`'s layer.
fn next_occurrence(canvas: &Canvas, owner: PaintProgramOwner) -> u32 {
    SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let session = session.as_mut().expect("a reuse session");
        let layer = layer_of(session, canvas_id(canvas));
        let count = session
            .occurrences
            .entry((layer, owner.node_id, owner.owns_element_box))
            .or_default();
        *count += 1;
        *count - 1
    })
}

/// Keeps a nested interval of a replayed one at its new `range`, with the
/// state it was kept with.
fn keep_nested(
    canvas: &Canvas,
    kept_layer: &KeptLayer,
    kept_start: usize,
    range: Range<usize>,
    occurrence: u32,
) {
    let key = kept_layer.by_start[&kept_start];
    let interval = &kept_layer.intervals[&key];
    SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let session = session.as_mut().expect("a reuse session");
        let layer = layer_of(session, canvas_id(canvas));
        session.finished[layer].push(FinishedInterval {
            owner: PaintProgramOwner {
                node_id: key.0,
                owns_element_box: key.1,
            },
            occurrence,
            range,
            entry: interval.entry.clone(),
            refusal: interval.refusal,
            annotations: interval.annotations.clone(),
        });
    });
}

fn decide(
    session: &Session,
    layer: usize,
    owner: PaintProgramOwner,
    occurrence: u32,
    entry: &EntryKey,
    doc: Option<&Document>,
) -> Result<(Range<usize>, Vec<BackgroundAnnotation>), ReuseRefusal> {
    let (Some((changed, ancestors)), Some(kept)) = (&session.changed, &session.kept) else {
        // Not reached: a full frame has no kept recording in the session.
        return Err(ReuseRefusal::NotKept);
    };
    if owner.node_id.is_none() {
        return Err(ReuseRefusal::Anonymous);
    }
    if ancestors.contains(&owner.node_id) || has_dirty_ancestor_or_self(changed, doc, owner.node_id)
    {
        return Err(ReuseRefusal::ChangedNode);
    }
    let interval = kept
        .layers
        .get(layer)
        .and_then(|kept| {
            kept.intervals
                .get(&(owner.node_id, owner.owns_element_box, occurrence))
        })
        .ok_or(ReuseRefusal::NotKept)?;
    if entry.opacity.pending_fold {
        return Err(ReuseRefusal::OpenOpacityFold);
    }
    if let Some(refusal) = interval.refusal {
        return Err(refusal);
    }
    if interval.entry != *entry {
        return Err(ReuseRefusal::EntryState);
    }
    Ok((interval.range.clone(), interval.annotations.clone()))
}

/// The fragment-phase owner entered last on `canvas` is left. `end` is the
/// operation count after its `ExitOwner`.
pub(crate) fn exit_fragment(canvas: &Canvas, end: usize) {
    if !SESSION.with(|session| session.borrow().is_some()) {
        return;
    }
    let walk = crate::painter::walk_state();
    let log = crate::painter::annotation_log_mark();
    let opacity = crate::paint_record::reuse_opacity_state(canvas);
    SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let Some(session) = session.as_mut() else {
            return;
        };
        let id = canvas_id(canvas);
        let Some(position) = session.open.iter().rposition(|open| open.canvas == id) else {
            return;
        };
        let open = session.open.remove(position);
        if open.in_reuse {
            session.reusing -= 1;
        }
        let side_effect = open
            .entry
            .walk
            .iter()
            .zip(walk.iter())
            .position(|(before, after)| before != after);
        // The background log may only have grown: the same log, no shorter.
        let log_kept = log.0 == open.log.0
            && match (open.log.1, log.1) {
                (None, None) => true,
                (Some(before), Some(after)) => after >= before,
                _ => false,
            };
        let annotations = match open.log.1 {
            Some(start) if log_kept => crate::painter::annotations_from(start),
            _ => Vec::new(),
        };
        let refusal = if open.escaped {
            Some(ReuseRefusal::Escaped)
        } else if !log_kept {
            Some(ReuseRefusal::WalkSideEffect(4))
        } else if let Some(state) = side_effect {
            Some(ReuseRefusal::WalkSideEffect(state as u8))
        } else if opacity.pending_fold || open.entry.opacity.pending_fold {
            Some(ReuseRefusal::OpenOpacityFold)
        } else {
            None
        };
        let finished = &mut session.finished[open.layer];
        if let Some(decision) = open.decision {
            session.decisions[decision].finished = Some(finished.len());
        }
        finished.push(FinishedInterval {
            owner: open.owner,
            occurrence: open.occurrence,
            range: open.start..end,
            entry: open.entry,
            refusal,
            annotations,
        });
    });
}

/// A draw escaped the observed facade on `canvas`.
pub(crate) fn note_escape(canvas: &Canvas) {
    SESSION.with(|session| {
        if let Some(session) = session.borrow_mut().as_mut() {
            let id = canvas_id(canvas);
            for open in session.open.iter_mut().filter(|open| open.canvas == id) {
                open.escaped = true;
            }
        }
    });
}

/// A capture on `canvas` ends with `program`.
pub(crate) fn finish_capture(canvas: &Canvas, program: RecordedPaintProgram) {
    SESSION.with(|session| {
        if let Some(session) = session.borrow_mut().as_mut() {
            let id = canvas_id(canvas);
            if let Some(index) = session.canvases.iter().position(|(c, _)| *c == id) {
                let (_, layer) = session.canvases.remove(index);
                session.programs[layer] = Some(program);
            }
        }
    });
}

fn finish(reuse: &mut RecordingReuse, frame: FrameKey, session: Session) {
    let Session {
        kept,
        finished,
        programs,
        decisions,
        intervals,
        refusals,
        ..
    } = session;
    let report = &mut reuse.report;
    report.intervals += intervals;
    for (refusal, count) in refusals {
        *report.refusals.entry(refusal).or_default() += count;
    }
    let mut layers = Vec::with_capacity(programs.len());
    for (program, finished) in programs.into_iter().zip(finished) {
        let Some(program) = program else {
            // A layer whose capture did not end inside the recording keeps
            // nothing; its intervals are not reused next frame.
            layers.push(None);
            continue;
        };
        report.operations += program.operations.len() as u64;
        let blobs = blob_fingerprints(&program);
        let mut incomparable = vec![0u32; program.operations.len() + 1];
        let mut first = vec![None; program.operations.len()];
        for (index, operation) in program.operations.iter().enumerate() {
            let kind = operation_comparable(&program, &blobs, operation).err();
            first[index] = kind;
            incomparable[index + 1] = incomparable[index] + u32::from(kind.is_some());
        }
        let mut intervals = HashMap::new();
        let mut by_start = HashMap::new();
        for interval in &finished {
            by_start.insert(
                interval.range.start,
                (
                    interval.owner.node_id,
                    interval.owner.owns_element_box,
                    interval.occurrence,
                ),
            );
            let refusal = interval.refusal.or_else(|| {
                let range = interval.range.clone();
                (incomparable[range.end] != incomparable[range.start]).then(|| {
                    let kind = first[range]
                        .iter()
                        .flatten()
                        .next()
                        .copied()
                        .expect("an incomparable operation");
                    ReuseRefusal::NotComparable(kind)
                })
            });
            intervals.insert(
                (
                    interval.owner.node_id,
                    interval.owner.owns_element_box,
                    interval.occurrence,
                ),
                KeptInterval {
                    range: interval.range.clone(),
                    entry: interval.entry.clone(),
                    refusal,
                    annotations: interval.annotations.clone(),
                },
            );
        }
        layers.push(Some((
            KeptLayer {
                program,
                blobs,
                intervals,
                by_start,
            },
            finished,
        )));
    }
    if let Some(kept) = &kept {
        for decision in &decisions {
            let fresh = layers
                .get(decision.layer)
                .and_then(Option::as_ref)
                .zip(decision.finished)
                .map(|((layer, finished), index)| (layer, &finished[index]));
            let kept_layer = &kept.layers[decision.layer];
            let detail = match fresh {
                None => Some("the fresh interval was not captured".to_string()),
                Some((_, interval)) if interval.refusal == Some(ReuseRefusal::Escaped) => {
                    Some("the fresh interval has a draw outside the facade".to_string())
                }
                Some((layer, interval)) => {
                    report.reused += 1;
                    report.reused_operations += interval.range.len() as u64;
                    compare(
                        Side {
                            program: &kept_layer.program,
                            blobs: &kept_layer.blobs,
                        },
                        decision.kept_range.clone(),
                        Side {
                            program: &layer.program,
                            blobs: &layer.blobs,
                        },
                        interval.range.clone(),
                    )
                    .and_then(|()| {
                        if annotations_eq(&decision.kept_annotations, &interval.annotations) {
                            Ok(())
                        } else {
                            Err(format!(
                                "background annotations: {} kept, {} fresh, or their values differ",
                                decision.kept_annotations.len(),
                                interval.annotations.len()
                            ))
                        }
                    })
                    .err()
                }
            };
            if let Some(detail) = detail {
                report.mismatches.push(ReuseMismatch {
                    node: decision.owner.node_id,
                    owns_element_box: decision.owner.owns_element_box,
                    occurrence: decision.occurrence,
                    layer: decision.layer,
                    detail,
                });
            }
        }
    }
    let mut kept_layers = Vec::with_capacity(layers.len());
    for layer in layers {
        match layer {
            Some((layer, _)) => kept_layers.push(layer),
            None => {
                reuse.kept = None;
                return;
            }
        }
    }
    reuse.kept = Some(Kept {
        frame,
        layers: kept_layers,
    });
}

fn blob_fingerprints(program: &RecordedPaintProgram) -> HashMap<u32, u64> {
    let mut blobs = HashMap::new();
    for chunk in &program.chunks {
        if let OwnedDraw::TextBlob(blob, _, _) = &chunk.draw {
            if let Some(fingerprint) = div_text::blob_fingerprint::text_blob_fingerprint(blob) {
                blobs.insert(blob.unique_id(), fingerprint);
            }
        }
    }
    blobs
}

fn paint_comparable(paint: &Paint) -> Result<(), NotComparable> {
    if paint.shader().is_some()
        || paint.color_filter().is_some()
        || paint.image_filter().is_some()
        || paint.mask_filter().is_some()
        || paint.path_effect().is_some()
        || paint.as_blend_mode().is_none()
    {
        return Err(NotComparable::PaintEffect);
    }
    Ok(())
}

fn operation_comparable(
    program: &RecordedPaintProgram,
    blobs: &HashMap<u32, u64>,
    operation: &ProgramOperation,
) -> Result<(), NotComparable> {
    match operation {
        ProgramOperation::SaveLayer {
            paint: Some(paint), ..
        } => paint_comparable(paint),
        ProgramOperation::SaveLayerBackdrop(..) => Err(NotComparable::PaintEffect),
        ProgramOperation::Draw(index) => draw_comparable(blobs, &program.chunks[*index].draw),
        _ => Ok(()),
    }
}

fn draw_comparable(blobs: &HashMap<u32, u64>, draw: &OwnedDraw) -> Result<(), NotComparable> {
    match draw {
        OwnedDraw::Clear(_) | OwnedDraw::Color(..) => Ok(()),
        OwnedDraw::Rect(_, paint)
        | OwnedDraw::Line(_, _, paint)
        | OwnedDraw::Oval(_, paint)
        | OwnedDraw::Circle(_, _, paint)
        | OwnedDraw::RRect(_, paint)
        | OwnedDraw::RoundRect(_, _, _, paint)
        | OwnedDraw::DRRect(_, _, paint)
        | OwnedDraw::Path(_, paint)
        | OwnedDraw::Image(_, _, _, _, paint)
        | OwnedDraw::String(_, _, _, paint) => paint_comparable(paint),
        OwnedDraw::ImageNine(_, _, _, _, paint) => paint.as_ref().map_or(Ok(()), paint_comparable),
        OwnedDraw::TextBlob(blob, _, paint) => {
            if !blobs.contains_key(&blob.unique_id()) {
                return Err(NotComparable::UnregisteredTextBlob);
            }
            paint_comparable(paint)
        }
        OwnedDraw::Picture(..) => Err(NotComparable::Picture),
    }
}

#[derive(Clone, Copy)]
struct Side<'a> {
    program: &'a RecordedPaintProgram,
    blobs: &'a HashMap<u32, u64>,
}

/// Compares two intervals operation by operation. Both must be comparable.
fn compare(a: Side<'_>, ar: Range<usize>, b: Side<'_>, br: Range<usize>) -> Result<(), String> {
    if ar.len() != br.len() {
        return Err(format!(
            "{} operations kept, {} recorded fresh",
            ar.len(),
            br.len()
        ));
    }
    for (offset, (x, y)) in a.program.operations[ar]
        .iter()
        .zip(&b.program.operations[br])
        .enumerate()
    {
        if !operation_equal(a, x, b, y) {
            return Err(format!(
                "operation {offset}: kept {}, fresh {}{}",
                operation_name(a, x),
                operation_name(b, y),
                text_blob_difference(a, x, b, y)
            ));
        }
    }
    Ok(())
}

/// For two text blobs that compare unequal: what each one draws, so a
/// report tells a changed font object from changed glyphs.
fn text_blob_difference(
    a: Side<'_>,
    x: &ProgramOperation,
    b: Side<'_>,
    y: &ProgramOperation,
) -> String {
    let blob = |side: Side<'_>, operation: &ProgramOperation| match operation {
        ProgramOperation::Draw(index) => match &side.program.chunks[*index].draw {
            OwnedDraw::TextBlob(blob, origin, _) => Some(format!(
                "fingerprint {:?}, origin ({}, {}), runs [{}]",
                side.blobs.get(&blob.unique_id()),
                origin.x,
                origin.y,
                skia_safe::TextBlobIter::new(blob)
                    .map(|run| {
                        let typeface = run.typeface().as_ref();
                        format!(
                            "{} #{} {:?}",
                            typeface.map_or_else(String::new, |t| t.family_name()),
                            typeface.map_or(0, |t| t.unique_id()),
                            run.glyph_indices
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            )),
            _ => None,
        },
        _ => None,
    };
    match (blob(a, x), blob(b, y)) {
        (Some(kept), Some(fresh)) => format!(" (kept {kept}; fresh {fresh})"),
        _ => String::new(),
    }
}

fn operation_name(side: Side<'_>, operation: &ProgramOperation) -> String {
    match operation {
        ProgramOperation::Draw(index) => {
            let draw = &side.program.chunks[*index].draw;
            format!("Draw({})", draw_name(draw))
        }
        other => {
            let name = format!("{:?}", std::mem::discriminant(other));
            name
        }
    }
}

fn draw_name(draw: &OwnedDraw) -> &'static str {
    match draw {
        OwnedDraw::Clear(_) => "Clear",
        OwnedDraw::Color(..) => "Color",
        OwnedDraw::Rect(..) => "Rect",
        OwnedDraw::Line(..) => "Line",
        OwnedDraw::Oval(..) => "Oval",
        OwnedDraw::Circle(..) => "Circle",
        OwnedDraw::RRect(..) => "RRect",
        OwnedDraw::RoundRect(..) => "RoundRect",
        OwnedDraw::DRRect(..) => "DRRect",
        OwnedDraw::Path(..) => "Path",
        OwnedDraw::Image(..) => "Image",
        OwnedDraw::ImageNine(..) => "ImageNine",
        OwnedDraw::TextBlob(..) => "TextBlob",
        OwnedDraw::String(..) => "String",
        OwnedDraw::Picture(..) => "Picture",
    }
}

fn bits(values: &[f32]) -> impl Iterator<Item = u32> + '_ {
    values.iter().map(|value| value.to_bits())
}

fn rect_eq(a: &skia_safe::Rect, b: &skia_safe::Rect) -> bool {
    bits(&[a.left, a.top, a.right, a.bottom]).eq(bits(&[b.left, b.top, b.right, b.bottom]))
}

/// Bit-for-bit equality of two annotation sequences, in order.
fn annotations_eq(a: &[BackgroundAnnotation], b: &[BackgroundAnnotation]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((c, area, rect), (d, area2, rect2))| {
            bits(&[c.r, c.g, c.b, c.a, *area]).eq(bits(&[d.r, d.g, d.b, d.a, *area2]))
                && option_rect_eq(rect, rect2)
        })
}

fn option_rect_eq(a: &Option<skia_safe::Rect>, b: &Option<skia_safe::Rect>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => rect_eq(a, b),
        _ => false,
    }
}

fn point_eq(a: skia_safe::Point, b: skia_safe::Point) -> bool {
    a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits()
}

fn matrix_eq(a: &skia_safe::Matrix, b: &skia_safe::Matrix) -> bool {
    (0..9).all(|index| a[index].to_bits() == b[index].to_bits())
}

fn m44_bits(matrix: &M44) -> [u32; 16] {
    let mut values = [0.0; 16];
    matrix.get_row_major(&mut values);
    values.map(f32::to_bits)
}

fn m44_eq(a: &M44, b: &M44) -> bool {
    m44_bits(a) == m44_bits(b)
}

fn rrect_eq(a: &skia_safe::RRect, b: &skia_safe::RRect) -> bool {
    rect_eq(a.rect(), b.rect())
        && a.radii_ref()
            .iter()
            .zip(b.radii_ref())
            .all(|(x, y)| point_eq(*x, *y))
}

fn color4f_eq(a: &skia_safe::Color4f, b: &skia_safe::Color4f) -> bool {
    bits(&[a.r, a.g, a.b, a.a]).eq(bits(&[b.r, b.g, b.b, b.a]))
}

fn paint_eq(a: &Paint, b: &Paint) -> bool {
    color4f_eq(&a.color4f(), &b.color4f())
        && a.style() == b.style()
        && a.stroke_width().to_bits() == b.stroke_width().to_bits()
        && a.stroke_miter().to_bits() == b.stroke_miter().to_bits()
        && a.stroke_cap() == b.stroke_cap()
        && a.stroke_join() == b.stroke_join()
        && a.is_anti_alias() == b.is_anti_alias()
        && a.is_dither() == b.is_dither()
        && a.as_blend_mode() == b.as_blend_mode()
        && flattenable_eq(a.shader(), b.shader())
        && flattenable_eq(a.color_filter(), b.color_filter())
        && flattenable_eq(a.image_filter(), b.image_filter())
        && flattenable_eq(a.mask_filter(), b.mask_filter())
        && flattenable_eq(a.path_effect(), b.path_effect())
        && flattenable_eq(a.blender(), b.blender())
}

/// Paint effects and nested pictures compare by their serialized bytes. A
/// kept interval that holds one is never replayed (`NotComparable`), so they
/// only meet here when Verify compares two whole recordings, where both
/// passes recorded them fresh.
fn flattenable_eq<T: Flattenable>(a: Option<T>, b: Option<T>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.serialize().as_bytes() == b.serialize().as_bytes(),
        _ => false,
    }
}

fn picture_eq(a: &Picture, b: &Picture) -> bool {
    a.unique_id() == b.unique_id()
        || (rect_eq(&a.cull_rect(), &b.cull_rect())
            && a.serialize().as_bytes() == b.serialize().as_bytes())
}

fn option_paint_eq(a: &Option<Paint>, b: &Option<Paint>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => paint_eq(a, b),
        _ => false,
    }
}

fn image_eq(a: &Image, b: &Image) -> bool {
    if a.unique_id() == b.unique_id() {
        return true;
    }
    // The painter rasters some small images again in every recording; equal
    // pixels and image info draw the same.
    let (Some(x), Some(y)) = (a.peek_pixels(), b.peek_pixels()) else {
        return false;
    };
    let (xi, yi) = (x.info(), y.info());
    if xi.width() != yi.width()
        || xi.height() != yi.height()
        || xi.color_type() != yi.color_type()
        || xi.alpha_type() != yi.alpha_type()
        || xi
            .color_space()
            .map(|space| space.serialize().as_bytes().to_vec())
            != yi
                .color_space()
                .map(|space| space.serialize().as_bytes().to_vec())
    {
        return false;
    }
    let row = usize::try_from(xi.width()).unwrap_or(0) * xi.bytes_per_pixel();
    let rows = usize::try_from(xi.height()).unwrap_or(0);
    let (Some(xb), Some(yb)) = (x.bytes(), y.bytes()) else {
        return false;
    };
    let (xs, ys) = (x.row_bytes(), y.row_bytes());
    if rows == 0 || row == 0 {
        return true;
    }
    if xb.len() < xs * (rows - 1) + row || yb.len() < ys * (rows - 1) + row {
        return false;
    }
    (0..rows).all(|r| xb[r * xs..r * xs + row] == yb[r * ys..r * ys + row])
}

fn font_eq(a: &skia_safe::Font, b: &skia_safe::Font) -> bool {
    let mut x = DefaultHasher::new();
    let mut y = DefaultHasher::new();
    div_text::blob_fingerprint::hash_font(a, &mut x);
    div_text::blob_fingerprint::hash_font(b, &mut y);
    x.finish() == y.finish()
}

fn draw_eq(a: Side<'_>, x: &OwnedDraw, b: Side<'_>, y: &OwnedDraw) -> bool {
    use OwnedDraw as D;
    match (x, y) {
        (D::Clear(c), D::Clear(d)) => color4f_eq(c, d),
        (D::Color(c, m), D::Color(d, n)) => color4f_eq(c, d) && m == n,
        (D::Rect(r, p), D::Rect(s, q)) | (D::Oval(r, p), D::Oval(s, q)) => {
            rect_eq(r, s) && paint_eq(p, q)
        }
        (D::Line(r1, r2, p), D::Line(s1, s2, q)) => {
            point_eq(*r1, *s1) && point_eq(*r2, *s2) && paint_eq(p, q)
        }
        (D::Circle(c, r, p), D::Circle(d, s, q)) => {
            point_eq(*c, *d) && r.to_bits() == s.to_bits() && paint_eq(p, q)
        }
        (D::RRect(r, p), D::RRect(s, q)) => rrect_eq(r, s) && paint_eq(p, q),
        (D::RoundRect(r, rx, ry, p), D::RoundRect(s, sx, sy, q)) => {
            rect_eq(r, s)
                && rx.to_bits() == sx.to_bits()
                && ry.to_bits() == sy.to_bits()
                && paint_eq(p, q)
        }
        (D::DRRect(o, i, p), D::DRRect(t, j, q)) => {
            rrect_eq(o, t) && rrect_eq(i, j) && paint_eq(p, q)
        }
        (D::Path(r, p), D::Path(s, q)) => {
            r.with_path(|r| s.with_path(|s| r == s)) && paint_eq(p, q)
        }
        (D::Image(i, src, dst, sampling, p), D::Image(j, src2, dst2, sampling2, q)) => {
            image_eq(i, j)
                && match (src, src2) {
                    (None, None) => true,
                    (Some((r, c)), Some((s, d))) => rect_eq(r, s) && c == d,
                    _ => false,
                }
                && rect_eq(dst, dst2)
                && sampling == sampling2
                && paint_eq(p, q)
        }
        (D::ImageNine(i, center, dst, filter, p), D::ImageNine(j, center2, dst2, filter2, q)) => {
            image_eq(i, j)
                && center == center2
                && rect_eq(dst, dst2)
                && filter == filter2
                && option_paint_eq(p, q)
        }
        (D::TextBlob(r, o, p), D::TextBlob(s, t, q)) => {
            matches!(
                (a.blobs.get(&r.unique_id()), b.blobs.get(&s.unique_id())),
                (Some(x), Some(y)) if x == y
            ) && point_eq(*o, *t)
                && paint_eq(p, q)
        }
        (D::String(r, o, f, p), D::String(s, t, g, q)) => {
            r == s && point_eq(*o, *t) && font_eq(f, g) && paint_eq(p, q)
        }
        (D::Picture(r, m, p), D::Picture(s, n, q)) => {
            picture_eq(r, s)
                && match (m, n) {
                    (None, None) => true,
                    (Some(m), Some(n)) => matrix_eq(m, n),
                    _ => false,
                }
                && option_paint_eq(p, q)
        }
        _ => false,
    }
}

fn operation_equal(a: Side<'_>, x: &ProgramOperation, b: Side<'_>, y: &ProgramOperation) -> bool {
    use ProgramOperation as O;
    match (x, y) {
        (O::Save, O::Save)
        | (O::OpacityBarrier, O::OpacityBarrier)
        | (O::Restore, O::Restore)
        | (O::ExitOwner, O::ExitOwner) => true,
        (O::SaveLayerAlpha(r, alpha, lcd), O::SaveLayerAlpha(s, beta, other_lcd)) => {
            option_rect_eq(r, s) && alpha.to_bits() == beta.to_bits() && lcd == other_lcd
        }
        (
            O::SaveLayer {
                bounds: r,
                paint: p,
                flags: f,
            },
            O::SaveLayer {
                bounds: s,
                paint: q,
                flags: g,
            },
        ) => option_rect_eq(r, s) && option_paint_eq(p, q) && f == g,
        (O::RestoreTo(m), O::RestoreTo(n)) => m == n,
        (O::Translate(v), O::Translate(w)) => point_eq(*v, *w),
        (O::Scale((sx, sy)), O::Scale((tx, ty))) => {
            sx.to_bits() == tx.to_bits() && sy.to_bits() == ty.to_bits()
        }
        (O::Rotate(r, p), O::Rotate(s, q)) => {
            r.to_bits() == s.to_bits()
                && match (p, q) {
                    (None, None) => true,
                    (Some(p), Some(q)) => point_eq(*p, *q),
                    _ => false,
                }
        }
        (O::Concat(m), O::Concat(n)) => matrix_eq(m, n),
        (O::Concat44(m), O::Concat44(n)) | (O::SetMatrix(m), O::SetMatrix(n)) => m44_eq(m, n),
        (O::ClipRect(r, op, aa), O::ClipRect(s, op2, aa2)) => {
            rect_eq(r, s) && op == op2 && aa == aa2
        }
        (O::ClipRRect(r, op, aa), O::ClipRRect(s, op2, aa2)) => {
            rrect_eq(r, s) && op == op2 && aa == aa2
        }
        (O::ClipPath(r, op, aa), O::ClipPath(s, op2, aa2)) => {
            r.with_path(|r| s.with_path(|s| r == s)) && op == op2 && aa == aa2
        }
        (O::Draw(i), O::Draw(j)) => {
            draw_eq(a, &a.program.chunks[*i].draw, b, &b.program.chunks[*j].draw)
        }
        (O::EnterOwner(o, p, r), O::EnterOwner(t, q, s)) => o == t && p == q && r == s,
        (O::Property(m), O::Property(n)) => m == n,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{annotations_eq, paint_comparable, paint_eq, picture_eq, NotComparable};
    use div_style::Color;
    use skia_safe::{Paint, Rect};

    #[test]
    fn walk_state_is_deterministic() {
        assert_eq!(crate::painter::walk_state(), crate::painter::walk_state());
    }

    #[test]
    fn annotations_compare_in_order_and_bit_for_bit() {
        let a = (
            Color::from_rgba8(1, 2, 3, 255),
            4.0,
            Some(Rect::new(0.0, 0.0, 2.0, 2.0)),
        );
        let b = (Color::from_rgba8(1, 2, 3, 255), 4.0, None);
        assert!(annotations_eq(&[a, b], &[a, b]));
        assert!(!annotations_eq(&[a, b], &[b, a]));
        assert!(!annotations_eq(&[a], &[a, a]));
        let negative_zero = (a.0, -0.0, a.2);
        let zero = (a.0, 0.0, a.2);
        assert!(!annotations_eq(&[zero], &[negative_zero]));
    }

    #[test]
    fn a_paint_effect_is_not_compared() {
        let mut paint = Paint::default();
        assert_eq!(paint_comparable(&paint), Ok(()));
        paint.set_shader(skia_safe::shaders::color(skia_safe::Color::RED));
        assert_eq!(paint_comparable(&paint), Err(NotComparable::PaintEffect));
    }

    fn picture(color: skia_safe::Color) -> skia_safe::Picture {
        let mut recorder = skia_safe::PictureRecorder::new();
        let canvas = recorder.begin_recording(Rect::new(0.0, 0.0, 8.0, 8.0), false);
        let mut paint = Paint::default();
        paint.set_color(color);
        canvas.draw_rect(Rect::new(1.0, 1.0, 5.0, 5.0), &paint);
        recorder
            .finish_recording_as_picture(None)
            .expect("a picture")
    }

    #[test]
    fn pictures_recorded_apart_compare_by_content() {
        let (a, b) = (
            picture(skia_safe::Color::RED),
            picture(skia_safe::Color::RED),
        );
        assert_ne!(a.unique_id(), b.unique_id());
        assert!(picture_eq(&a, &b));
        assert!(!picture_eq(&a, &picture(skia_safe::Color::BLUE)));
    }

    #[test]
    fn paint_effects_compare_by_content() {
        let with = |color| {
            let mut paint = Paint::default();
            paint.set_shader(skia_safe::shaders::color(color));
            paint
        };
        assert!(paint_eq(
            &with(skia_safe::Color::RED),
            &with(skia_safe::Color::RED)
        ));
        assert!(!paint_eq(
            &with(skia_safe::Color::RED),
            &with(skia_safe::Color::BLUE)
        ));
        assert!(!paint_eq(&with(skia_safe::Color::RED), &Paint::default()));
    }
}
