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
use skia_safe::{Canvas, Image, Paint, M44};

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
}

impl RecordingReuse {
    pub fn new(mode: RecordingReuseMode) -> Self {
        Self {
            mode,
            kept: None,
            report: RecordingReuseReport::default(),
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

struct Kept {
    frame: FrameKey,
    layers: Vec<KeptLayer>,
}

struct KeptLayer {
    program: RecordedPaintProgram,
    blobs: HashMap<u32, u64>,
    intervals: HashMap<(NodeId, bool, u32), KeptInterval>,
}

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
/// index its `EnterOwner` operation will take.
pub(crate) fn enter_fragment(
    canvas: &Canvas,
    owner: PaintProgramOwner,
    start: usize,
    offset: Option<PhysicalOffset>,
    doc: Option<&Document>,
) {
    if !SESSION.with(|session| session.borrow().is_some()) {
        return;
    }
    let entry = EntryKey {
        matrix: m44_bits(&canvas.local_to_device()),
        level: crate::damage::level_state(canvas),
        save_depth: canvas.save_count(),
        offset: offset.map(|offset| (offset.left.raw(), offset.top.raw())),
        walk: crate::painter::walk_state(),
        opacity: crate::paint_record::reuse_opacity_state(canvas),
    };
    SESSION.with(|session| {
        let mut session = session.borrow_mut();
        let Some(session) = session.as_mut() else {
            return;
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
        for interval in &finished {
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
                "operation {offset}: kept {}, fresh {}",
                operation_name(a, x),
                operation_name(b, y)
            ));
        }
    }
    Ok(())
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
        && paint_comparable(a).is_ok()
        && paint_comparable(b).is_ok()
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
        // Nested pictures are not comparable in step 1.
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
        (O::SaveLayerAlpha(r, alpha), O::SaveLayerAlpha(s, beta)) => {
            option_rect_eq(r, s) && alpha.to_bits() == beta.to_bits()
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
    use super::{annotations_eq, paint_comparable, NotComparable};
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
}
