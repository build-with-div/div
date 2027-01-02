//! Paint chunks and the damage between two recordings (RFC 0006 A1).
//!
//! Chromium's `PaintController` keeps paint as chunks, and
//! `RasterInvalidator::Generate` damages the old and the new rect of every
//! chunk that changed. Div records one picture, so this module observes that
//! recording through the canvas facade (`paint_record.rs`) and groups its
//! draws into chunks: a maximal run of draws with the same owner (the
//! fragment the painter is in, and its phase). It does not change what is
//! recorded.
//!
//! Each draw has bounds in the recording's coordinates, which hold every
//! pixel it can change, and a fingerprint of everything that decides those
//! pixels: its operands, its paint, the matrix and the clips and layers
//! around it. A chunk folds its draws' fingerprints and unites their bounds.
//! [`PaintChunks::damage_since`] compares two recordings:
//!
//! - a chunk that is new, gone, or whose fingerprint or bounds changed
//!   damages its old and its new bounds;
//! - unchanged chunks whose paint order changed damage their bounds (those
//!   outside the longest run that kept its order);
//! - anything this module cannot vouch for damages the whole viewport: a
//!   draw that escaped the facade, an unbalanced save stack, or a recording
//!   without observed chunks.
//!
//! A pixel changes only if some draw that can touch it changed, appeared,
//! vanished or moved in paint order, so the damage covers every changed
//! pixel. The damage-coverage test checks this on full frames.
//!
//! Two kinds of draw spread beyond their geometry, and both are bounded by
//! the clip instead: draws inside a layer with an image filter or a blend
//! mode that changes the backdrop under transparent pixels (bounded by the
//! clip at the layer's save), and draws whose paint has a mask filter, a
//! path effect or an image filter that cannot bound itself.
//!
//! A layer holding exactly one draw can be folded into that draw, by the
//! recorder (cc's `SaveLayerAlphaOp` folding) or by SkRecord's optimizer, and
//! a folded draw rounds differently from one composited through a layer. So
//! the sequence of operations in a one-draw layer is part of that draw's
//! fingerprint, and a layer that gains or loses a draw damages the draw it
//! held.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use div_dom::NodeId;
use skia_safe::wrapper::PointerWrapper;
use skia_safe::{
    BlendMode, Blender, Canvas, ClipOp, ColorFilter, ImageFilter, MaskFilter, Matrix, Paint,
    PaintStyle, PathEffect, Rect, Shader,
};

pub(crate) mod samples;
use crate::backdrop_raster::BackdropReach;
use crate::paint_program::{OwnedDraw, PaintOwnerPhase, ProgramOperation};

/// Who painted a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ChunkOwner {
    /// The fragment's node, or `None` for draws outside every fragment
    /// (the canvas background).
    pub(crate) node: Option<NodeId>,
    /// Whether the draws come from the fragment itself or its contents.
    pub(crate) contents: bool,
    /// Whether the fragment owns its element's box.
    pub(crate) owns_element_box: bool,
    /// Whether the draws belong to the viewport overlay (scrollbars).
    pub(crate) overlay: bool,
}

/// One chunk of a recording.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PaintChunk {
    pub(crate) owner: ChunkOwner,
    /// How many chunks with the same owner come before it.
    pub(crate) occurrence: u32,
    /// Every pixel the chunk can change, in the recording's coordinates.
    pub(crate) bounds: Rect,
    pub(crate) fingerprint: u64,
    /// For a chunk of a nested recording drawn through a translation (the
    /// scrolling contents), what it draws apart from that translation.
    pub(crate) moves: Option<Moves>,
    /// A rect over which every pixel the chunk changes changes the same way
    /// (solid fills that cover it), so moving other content under or over
    /// it leaves its part of every pixel there the same.
    pub(crate) uniform: Option<Rect>,
    /// A single unlayered solid can pass through an unchanged outer picture.
    plain_cover: bool,
}

/// A chunk's drawing without its translation: two chunks with the
/// same `drawing` and `clip` draw the same pixels, moved by the difference
/// of their `translation`s, inside `clip`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Moves {
    pub(crate) drawing: u64,
    pub(crate) clip: Rect,
    pub(crate) translation: (f32, f32),
    /// A single flat draw in a nested scrolling box, recorded at unit scale.
    fill: bool,
}

/// Content that moved as a whole between two recordings: inside `clip`,
/// every pixel of the new recording that the damage beside it does not
/// cover equals the old recording's pixel `delta` before it, where that
/// lies inside `clip` too (a scroll).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shift {
    pub(crate) clip: Rect,
    pub(crate) delta: (f32, f32),
    pub(crate) fill: bool,
}

/// A recording's chunks, in paint order.
#[derive(Clone, Default)]
pub(crate) struct PaintChunks {
    chunks: Vec<PaintChunk>,
    /// Whether every draw went through the observed facade.
    complete: bool,
    /// Whether some draw is dithered, anywhere.
    pub(crate) dithered: bool,
    /// Whether a raster clipped to part of a tile can give a pixel other
    /// bytes than the whole tile does: a dithered draw inside a layer, or
    /// a layer with an image filter. A layer's pixels start at the clip's
    /// corner, so the clip moves its dither pattern, and a filter reads
    /// the layer up to that clip.
    pub(crate) clip_sensitive: bool,
    /// The draws whose pixels can depend on where a clip cuts them, in the
    /// recording's coordinates: Skia rasters a rounded rect, an oval, a
    /// path, a line or a blur that a clip cuts with other edge pixels than
    /// the uncut one. A raster whose clip cuts one of these must cut it as
    /// the full raster does.
    pub(crate) dependent: Vec<ClipDependent>,
    pub(crate) samples: Vec<samples::Samples>,
    /// The filtered backdrops that read the pixels around their own, in
    /// paint order and in the recording's coordinates.
    pub(crate) backdrops: Vec<BackdropReach>,
    /// Effects whose identity is in a fingerprint stay alive while the
    /// chunks do, so no later effect can reuse their address.
    _retained: Vec<Retained>,
}

impl std::fmt::Debug for PaintChunks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaintChunks")
            .field("chunks", &self.chunks)
            .field("complete", &self.complete)
            .finish()
    }
}

/// A draw or clip sensitive to the raster clip. A clip that misses the
/// draw or lies inside its solid interior is safe. Other clips must keep
/// its edges intact (see `tests/clip_edge_aa.rs`). A curve in a layer
/// can also need the original raster origin even when all its edges fit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClipDependent {
    /// This edge can be rasterized in coordinates relative to a layer.
    pub(crate) layered: bool,
    /// A curved edge whose coverage can depend on its origin.
    pub(crate) curved: bool,
    /// All the draw can touch, clipped by nothing.
    pub(crate) bounds: Rect,
    /// Where it leaves every pixel solid or untouched, whatever the clip
    /// (possibly empty): a clip inside this changes nothing.
    pub(crate) inside: Rect,
}

impl ClipDependent {
    fn mapped(&self, matrix: &Matrix) -> Option<Self> {
        if matrix.has_perspective() {
            return None;
        }
        let bounds = matrix.map_rect(self.bounds).0.with_outset((1.0, 1.0));
        let inside = if matrix.rect_stays_rect() && !self.inside.is_empty() {
            let inside = matrix.map_rect(self.inside).0.with_inset((1.0, 1.0));
            if inside.is_empty() {
                Rect::new_empty()
            } else {
                inside
            }
        } else {
            Rect::new_empty()
        };
        Some(Self {
            bounds,
            inside,
            ..*self
        })
    }
}

// The solid inside of a rounded rect: two pixels clear of its edges and
// of its corners' squares.
fn rounded_interior(rrect: &skia_safe::RRect) -> Rect {
    let radius = rrect
        .radii_ref()
        .iter()
        .fold(0.0f32, |most, corner| most.max(corner.x).max(corner.y));
    let inside = rrect.rect().with_inset((radius + 2.0, radius + 2.0));
    if inside.is_empty() {
        Rect::new_empty()
    } else {
        inside
    }
}

// The rasterizer rounds curved coverage at the destination. A whole
// pixel shift can therefore change coverage even away from clip edges.
fn has_corners(rect: &skia_safe::RRect) -> bool {
    rect.radii_ref().iter().any(|r| r.x > 0.0 && r.y > 0.0)
}

fn curved_draw(draw: &OwnedDraw) -> bool {
    match draw {
        OwnedDraw::Path(path, _) => path.with_path(curved_path),
        OwnedDraw::RRect(rect, _) => has_corners(rect),
        OwnedDraw::DRRect(outer, inner, _) => has_corners(outer) || has_corners(inner),
        OwnedDraw::RoundRect(_, x, y, _) => *x > 0.0 && *y > 0.0,
        OwnedDraw::Circle(..) | OwnedDraw::Oval(..) => true,
        _ => false,
    }
}

fn curved_path(path: &skia_safe::Path) -> bool {
    !skia_safe::PathSegmentMask::LINE.contains(path.segment_masks())
}

/// The part of `draw` its clip can change, or `None` when no clip changes
/// its pixels inside the clip: a clear, a fill, text, or a plain rect on
/// whole device pixels.
fn clip_dependent(draw: &OwnedDraw, matrix: &Matrix) -> Option<ClipDependent> {
    let plain = |paint: &Paint| {
        paint.mask_filter().is_none()
            && paint.path_effect().is_none()
            && paint.image_filter().is_none()
            && paint.style() == PaintStyle::Fill
    };
    let inside = match draw {
        OwnedDraw::Clear(_) | OwnedDraw::Color(..) => return None,
        OwnedDraw::TextBlob(_, _, paint) | OwnedDraw::String(_, _, _, paint) if plain(paint) => {
            return None
        }
        OwnedDraw::Rect(rect, paint) if plain(paint) => {
            if matrix.rect_stays_rect() {
                let mapped = matrix.map_rect(rect.sorted()).0;
                let whole = |value: f32| value == value.round();
                if [mapped.left, mapped.top, mapped.right, mapped.bottom]
                    .into_iter()
                    .all(whole)
                {
                    return None;
                }
            }
            let inside = rect.sorted().with_inset((2.0, 2.0));
            if inside.is_empty() {
                Rect::new_empty()
            } else {
                inside
            }
        }
        OwnedDraw::RRect(rrect, paint) if plain(paint) => rounded_interior(rrect),
        OwnedDraw::RoundRect(rect, rx, ry, paint) if plain(paint) => {
            rounded_interior(&skia_safe::RRect::new_rect_xy(rect.sorted(), *rx, *ry))
        }
        // A border: its hole is untouched.
        OwnedDraw::DRRect(_, inner, paint) if plain(paint) => rounded_interior(inner),
        _ => Rect::new_empty(),
    };
    let local = local_bounds(draw)?;
    ClipDependent {
        layered: false,
        curved: curved_draw(draw),
        bounds: local,
        inside,
    }
    .mapped(matrix)
}

#[derive(Clone)]
#[allow(dead_code)]
enum Retained {
    Shader(Shader),
    ColorFilter(ColorFilter),
    ImageFilter(ImageFilter),
    MaskFilter(MaskFilter),
    PathEffect(PathEffect),
    Blender(Blender),
}

impl PaintChunks {
    pub(crate) fn chunks(&self) -> &[PaintChunk] {
        &self.chunks
    }

    fn append(&mut self, other: PaintChunks) {
        self.complete &= other.complete;
        self.dithered |= other.dithered;
        self.clip_sensitive |= other.clip_sensitive;
        self.dependent.extend(other.dependent);
        self.samples.extend(other.samples);
        self.backdrops.extend(other.backdrops);
        self.chunks.extend(other.chunks);
        self.retained_mut().extend(other._retained);
    }

    fn retained_mut(&mut self) -> &mut Vec<Retained> {
        &mut self._retained
    }

    /// The damage from `previous` to `self`, in the recording's
    /// coordinates, or `None` when only the whole viewport is safe.
    pub(crate) fn damage_since(&self, previous: &PaintChunks) -> Option<Vec<Rect>> {
        self.compare(previous, false).map(|(damage, _)| damage)
    }

    /// The damage from `previous` to `self` beside one [`Shift`], when the
    /// spliced chunks that changed all moved by one translation inside one
    /// clip (a scroll); otherwise the damage alone, as [`Self::damage_since`]
    /// gives it. `None` when only the whole viewport is safe.
    ///
    /// With a shift, a pixel inside the clip that no damage covers is drawn
    /// by the same moved chunks, in the same order, as the pixel `delta`
    /// before it was: a chunk that didn't move with them, or changed, or
    /// came or went, damages where it is and where its old pixels were
    /// moved to, and the strip the shift brings in from outside the clip is
    /// damaged too.
    pub(crate) fn damage_and_shift_since(
        &self,
        previous: &PaintChunks,
    ) -> Option<(Vec<Rect>, Option<Shift>)> {
        self.compare(previous, true)
    }

    fn compare(
        &self,
        previous: &PaintChunks,
        allow_shift: bool,
    ) -> Option<(Vec<Rect>, Option<Shift>)> {
        if !self.complete || !previous.complete {
            return None;
        }

        // A change in ink, or a scroll, usually leaves the chunks in
        // the same order. In that case the old index is the new index.
        // No lookup table, matched bits or subsequence search is needed.
        let key = |chunk: &PaintChunk| (chunk.owner, chunk.occurrence);
        let aligned = self
            .chunks
            .iter()
            .map(key)
            .eq(previous.chunks.iter().map(key));
        let old = (!aligned).then(|| {
            previous
                .chunks
                .iter()
                .enumerate()
                .map(|(i, chunk)| (key(chunk), i))
                .collect::<HashMap<_, _>>()
        });
        let index = |i: usize, chunk: &PaintChunk| match &old {
            Some(old) => old.get(&key(chunk)).copied(),
            None => Some(i),
        };
        let shift = if allow_shift {
            Self::common_shift(self.chunks.iter().enumerate().filter_map(|(i, chunk)| {
                let before = &previous.chunks[index(i, chunk)?];
                Some((before, chunk))
            }))
        } else {
            None
        };
        let moved_old = |rect: Rect| -> Option<Rect> {
            let shift = shift?;
            let mut rect = rect.with_offset(shift.delta);
            rect.intersect(shift.clip).then_some(rect)
        };
        let mut damage = Vec::new();
        let mut matched = (!aligned).then(|| vec![false; previous.chunks.len()]);
        let mut kept = Vec::new();
        for (new_index, chunk) in self.chunks.iter().enumerate() {
            let Some(old_index) = index(new_index, chunk) else {
                damage.push(chunk.bounds);
                continue;
            };
            if let Some(matched) = &mut matched {
                matched[old_index] = true;
            }
            let before = &previous.chunks[old_index];
            if !shift.is_some_and(|shift| moved_by(before, chunk, &shift)) {
                if before.fingerprint != chunk.fingerprint || before.bounds != chunk.bounds {
                    damage.push(before.bounds);
                    damage.extend(moved_old(before.bounds));
                    damage.push(chunk.bounds);
                    continue;
                }
                // The shift moved even this unchanged chunk's old pixels,
                // unless they are the same all over the clip.
                if let Some(shift) = shift {
                    let covers_clip = chunk
                        .uniform
                        .is_some_and(|cover| rect_contains(&cover, &shift.clip));
                    if before.bounds.intersects(shift.clip) && !covers_clip {
                        damage.extend(moved_old(before.bounds));
                        damage.push(chunk.bounds);
                    }
                }
            }
            if !aligned {
                kept.push((old_index, new_index));
            }
        }
        if let Some(matched) = matched {
            for (chunk, found) in previous.chunks.iter().zip(matched) {
                if !found {
                    damage.push(chunk.bounds);
                    damage.extend(moved_old(chunk.bounds));
                }
            }
            let in_order = longest_increasing(&kept);
            for (position, &(_, new_index)) in kept.iter().enumerate() {
                if !in_order[position] {
                    damage.push(self.chunks[new_index].bounds);
                }
            }
        }
        if let Some(shift) = shift {
            // What the shift brings in from outside the clip.
            let (dx, dy) = shift.delta;
            let clip = shift.clip;
            if dy > 0.0 {
                damage.push(Rect::new(clip.left, clip.top, clip.right, clip.top + dy));
            } else if dy < 0.0 {
                damage.push(Rect::new(
                    clip.left,
                    clip.bottom + dy,
                    clip.right,
                    clip.bottom,
                ));
            }
            if dx > 0.0 {
                damage.push(Rect::new(clip.left, clip.top, clip.left + dx, clip.bottom));
            } else if dx < 0.0 {
                damage.push(Rect::new(
                    clip.right + dx,
                    clip.top,
                    clip.right,
                    clip.bottom,
                ));
            }
        }
        damage.retain(|rect| !rect.is_empty());
        Some((damage, shift))
    }

    /// The one translation by which every changed spliced chunk moved, in
    /// one clip, if there is one.
    fn common_shift<'a>(
        pairs: impl Iterator<Item = (&'a PaintChunk, &'a PaintChunk)>,
    ) -> Option<Shift> {
        let mut shift: Option<Shift> = None;
        let mut fills = 0;
        for (before, chunk) in pairs {
            if before.fingerprint == chunk.fingerprint {
                continue;
            }
            let (Some(a), Some(b)) = (before.moves, chunk.moves) else {
                continue;
            };
            if a.fill != b.fill || a.drawing != b.drawing || a.clip != b.clip {
                continue;
            }
            let delta = (
                b.translation.0 - a.translation.0,
                b.translation.1 - a.translation.1,
            );
            if delta == (0.0, 0.0) {
                continue;
            }
            if b.fill {
                fills += 1;
            }
            let candidate = Shift {
                clip: b.clip,
                delta,
                fill: b.fill,
            };
            match shift {
                None => shift = Some(candidate),
                Some(found) if found == candidate => {}
                // Two scrolls at once: damage both instead.
                Some(_) => return None,
            }
        }
        shift.filter(|shift| {
            // Moving an entire surface for a single small change costs more
            // than drawing the damage. Require repeated moving items.
            (!shift.fill || fills >= 3)
                && shift.clip.is_finite()
                && shift.clip != UNBOUNDED
                && shift.delta.0.abs() < shift.clip.width()
                && shift.delta.1.abs() < shift.clip.height()
        })
    }
}

fn flat_paint(paint: &Paint) -> bool {
    paint.style() == PaintStyle::Fill
        && paint.shader().is_none()
        && paint.color_filter().is_none()
        && paint.image_filter().is_none()
        && paint.mask_filter().is_none()
        && paint.path_effect().is_none()
        && paint.blender().is_none()
        && !paint.is_dither()
}

/// The rect over which `draw` changes every pixel the same way: a solid
/// fill without effects, mapped by a matrix that keeps rects rects, and
/// clipped by a rectangular clip. Anti-aliased edges lie on its border.
fn uniform_cover(draw: &OwnedDraw, matrix: &Matrix, clip: Rect) -> Option<Rect> {
    let mut cover = match draw {
        OwnedDraw::Clear(_) | OwnedDraw::Color(..) => clip,
        OwnedDraw::Rect(rect, paint) if flat_paint(paint) && matrix.rect_stays_rect() => {
            matrix.map_rect(rect.sorted()).0
        }
        _ => return None,
    };
    (cover.intersect(clip) && !cover.is_empty()).then_some(cover)
}

fn is_identity_transform(matrix: &Matrix) -> bool {
    matrix.is_translate() && matrix.translate_x() == 0. && matrix.translate_y() == 0.
}

/// Only straight vertical motion of the actual scroll contents at unit
/// scale, under a hard clip, with a single unfiltered operation. The
/// identity includes the original geometry, paint and text blob.
/// Keep text baselines on the whole or half pixel grid on both sides
/// of the move. Leave subpixel changes to normal damage tracking.
fn moving_draw(
    observer: &mut Observer,
    scroll: ScrollClip,
    draw: &OwnedDraw,
    matrix: &Matrix,
    clip: Rect,
) -> Option<Moves> {
    let ScrollClip::Scrolled(translation) = scroll else {
        return None;
    };
    let clip = if clip == UNBOUNDED {
        observer.base_clip?
    } else {
        clip
    };
    let whole = |v: f32| v.abs() <= 1_000_000. && v == v.round();
    if !matrix.is_translate()
        || (matrix.translate_x(), matrix.translate_y()) != translation
        || !whole(translation.1)
    {
        return None;
    }
    let aligned = |v: f32| whole(v * 2.0);
    match draw {
        OwnedDraw::Rect(r, p)
            if r.width() >= clip.width() * 0.5
                && flat_paint(p)
                && [r.left, r.right, r.top, r.bottom].into_iter().all(whole) => {}
        OwnedDraw::TextBlob(_, point, p)
            if aligned(point.y) && point.x.is_finite() && flat_paint(p) => {}
        _ => return None,
    }
    let mut h = DefaultHasher::new();
    observer.top().state.hash(&mut h);
    hash_draw(observer, draw, &mut h);
    Some(Moves {
        drawing: h.finish(),
        translation,
        clip,
        fill: true,
    })
}

fn rect_contains(outer: &Rect, inner: &Rect) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// Whether `after` is `before` moved by `shift`.
fn moved_by(before: &PaintChunk, after: &PaintChunk, shift: &Shift) -> bool {
    let (Some(a), Some(b)) = (before.moves, after.moves) else {
        return false;
    };
    a.fill == shift.fill
        && b.fill == shift.fill
        && a.drawing == b.drawing
        && a.clip == shift.clip
        && b.clip == shift.clip
        && (
            b.translation.0 - a.translation.0,
            b.translation.1 - a.translation.1,
        ) == shift.delta
}

/// Marks the members of one longest subsequence of `kept` whose old
/// indices increase (patience sorting).
fn longest_increasing(kept: &[(usize, usize)]) -> Vec<bool> {
    let mut tails: Vec<usize> = Vec::new();
    let mut previous = vec![usize::MAX; kept.len()];
    for (position, &(old_index, _)) in kept.iter().enumerate() {
        let slot = tails.partition_point(|&tail| kept[tail].0 < old_index);
        if slot > 0 {
            previous[position] = tails[slot - 1];
        }
        if slot == tails.len() {
            tails.push(position);
        } else {
            tails[slot] = position;
        }
    }
    let mut member = vec![false; kept.len()];
    let mut at = tails.last().copied();
    while let Some(position) = at {
        member[position] = true;
        at = (previous[position] != usize::MAX).then_some(previous[position]);
    }
    member
}

/// A simple element scroll can move flat draws without recording a
/// separate picture. Its clip and transform must be exact in device pixels.
#[derive(Clone, Copy)]
enum ScrollClip {
    Other,
    Hard,
    Scrolled((f32, f32)),
}

pub(crate) fn scrolled_items(canvas: &Canvas, clip: Rect, translation: (f32, f32)) {
    with_observer(canvas, |observer| {
        if observer.overlay
            || translation.0 != 0.
            || translation.1 != translation.1.round()
            || !canvas.is_clip_rect()
            || clip_rect(canvas) != Some(clip)
        {
            return;
        }
        let level = observer.levels.last_mut().expect("saved scroll clip");
        if matches!(level.scroll, ScrollClip::Hard) {
            level.scroll = ScrollClip::Scrolled(translation);
        }
    });
}

/// The clip, layer and matrix state at one save depth.
#[derive(Clone, Copy)]
struct Level {
    state: u64,
    scroll: ScrollClip,
    /// Bounds for every draw inside a layer whose output spreads past its
    /// draws' geometry.
    spread: Option<Rect>,
    /// Set on the level a layer's save pushed.
    layer: Option<LayerShape>,
}

/// What decides whether a layer can fold into its one draw.
#[derive(Clone, Copy)]
struct LayerShape {
    /// Draws inside the layer, at any depth, including clipped-out ones:
    /// they are still recorded, so they still prevent folding.
    draws: u32,
    /// A hash of the kinds of operation inside the layer, in order.
    operations: u64,
    /// The first chunk that can hold a draw of this layer.
    first_chunk: usize,
}

/// An open layer that an image filter draws.
struct OpenFilter {
    /// How many levels were open under it.
    under: usize,
    filter: skia_safe::ImageFilter,
    matrix: Matrix,
    clip: Rect,
}

struct Observer {
    canvas: usize,
    base_save_count: usize,
    /// For a nested recording, its canvas's initial clip. Skia records
    /// draws outside a recording's bounds, and they replay wherever the
    /// picture is drawn, so that clip bounds nothing.
    base_clip: Option<Rect>,
    overlay: bool,
    // Keep the control draws separate. Their chunk alone can span
    // the whole window when there is a bar on each axis.
    overlay_ink: Vec<Rect>,
    levels: Vec<Level>,
    /// The open layers with an image filter, outermost first.
    filters: Vec<OpenFilter>,
    owners: Vec<(NodeId, bool, bool)>,
    occurrences: HashMap<ChunkOwner, u32>,
    open: Option<PaintChunk>,
    chunks: PaintChunks,
}

thread_local! {
    static OBSERVERS: RefCell<Vec<Observer>> = const { RefCell::new(Vec::new()) };
    /// The chunks of nested recordings, by picture id, until the next
    /// recording starts.
    static PICTURES: RefCell<HashMap<u32, Arc<PaintChunks>>> = RefCell::new(HashMap::new());
}

/// A draw's bounds when nothing bounds it.
pub(crate) const UNBOUNDED: Rect = Rect {
    left: -1.0e9,
    top: -1.0e9,
    right: 1.0e9,
    bottom: 1.0e9,
};

/// Registers the chunks of a nested recording under its picture.
pub(crate) fn register_picture(picture: &skia_safe::Picture, chunks: PaintChunks) {
    PICTURES.with(|pictures| {
        pictures
            .borrow_mut()
            .insert(picture.unique_id(), Arc::new(chunks))
    });
}

/// Forgets every registered picture; called when a recording starts.
pub(crate) fn clear_registered_pictures() {
    PICTURES.with(|pictures| pictures.borrow_mut().clear());
}

fn registered_picture(picture: &skia_safe::Picture) -> Option<Arc<PaintChunks>> {
    PICTURES.with(|pictures| pictures.borrow().get(&picture.unique_id()).cloned())
}

fn with_observer(canvas: &Canvas, action: impl FnOnce(&mut Observer)) {
    OBSERVERS.with(|observers| {
        if let Some(observer) = observers
            .borrow_mut()
            .iter_mut()
            .rev()
            .find(|o| o.canvas == canvas as *const Canvas as usize)
        {
            action(observer);
        }
    });
}

pub(crate) fn is_observing(canvas: &Canvas) -> bool {
    OBSERVERS.with(|observers| {
        observers
            .borrow()
            .iter()
            .any(|o| o.canvas == canvas as *const Canvas as usize)
    })
}

/// Observes one recording canvas for as long as it lives.
pub(crate) struct ChunkScope<'a> {
    canvas: &'a Canvas,
}

impl<'a> ChunkScope<'a> {
    pub(crate) fn new(canvas: &'a Canvas, overlay: bool) -> Self {
        OBSERVERS.with(|observers| {
            observers.borrow_mut().push(Observer {
                canvas: canvas as *const Canvas as usize,
                base_save_count: canvas.save_count(),
                base_clip: None,
                overlay,
                overlay_ink: Vec::new(),
                levels: vec![Level {
                    scroll: ScrollClip::Other,
                    layer: None,
                    state: 0,
                    spread: None,
                }],
                filters: Vec::new(),
                owners: Vec::new(),
                occurrences: HashMap::new(),
                open: None,
                chunks: PaintChunks {
                    chunks: Vec::new(),
                    complete: true,
                    dithered: false,
                    clip_sensitive: false,
                    dependent: Vec::new(),
                    samples: Vec::new(),
                    backdrops: Vec::new(),
                    _retained: Vec::new(),
                },
            })
        });
        Self { canvas }
    }

    /// Observes `nested`, a recording whose picture `outer` will draw,
    /// when `outer` is observed. Its draws keep `outer`'s current owner
    /// until they enter their own.
    pub(crate) fn nested(outer: &Canvas, nested: &'a Canvas) -> Option<Self> {
        let (overlay, owners) = OBSERVERS.with(|observers| {
            observers
                .borrow()
                .iter()
                .rev()
                .find(|o| o.canvas == outer as *const Canvas as usize)
                .map(|o| (o.overlay, o.owners.clone()))
        })?;
        let scope = Self::new(nested, overlay);
        with_observer(nested, |observer| {
            observer.owners = owners;
            observer.base_clip = clip_rect(nested);
        });
        Some(scope)
    }

    /// The chunks observed so far.
    pub(crate) fn finish(self) -> PaintChunks {
        self.finish_with_ink().0
    }

    pub(crate) fn finish_with_ink(self) -> (PaintChunks, Vec<Rect>) {
        let mut ink = Vec::new();
        let mut result = PaintChunks::default();
        with_observer(self.canvas, |observer| {
            observer.close();
            if observer.canvas_depth(self.canvas) != Some(0) {
                observer.chunks.complete = false;
            }
            if observer.overlay {
                if observer.chunks.complete {
                    ink = std::mem::take(&mut observer.overlay_ink);
                } else {
                    ink.push(UNBOUNDED);
                }
            }
            result = std::mem::take(&mut observer.chunks);
        });
        (result, ink)
    }
}

impl Drop for ChunkScope<'_> {
    fn drop(&mut self) {
        OBSERVERS.with(|observers| {
            let mut observers = observers.borrow_mut();
            if let Some(index) = observers
                .iter()
                .rposition(|o| o.canvas == self.canvas as *const Canvas as usize)
            {
                observers.remove(index);
            }
        });
    }
}

/// Appends the overlay recording's chunks after the content's.
pub(crate) fn concatenate(mut content: PaintChunks, overlay: Option<PaintChunks>) -> PaintChunks {
    if let Some(overlay) = overlay {
        content.append(overlay);
    }
    content
}

impl Observer {
    fn canvas_depth(&self, canvas: &Canvas) -> Option<usize> {
        canvas.save_count().checked_sub(self.base_save_count)
    }

    // A solid fill can acquire a curved, antialiased edge solely from
    // its clip. Moving only a slice of that edge has the same hazards
    // as moving a rounded rectangle or path drawn directly.
    fn note_clip_edge(&mut self, canvas: &Canvas, bounds: Rect, inside: Rect, curved: bool) {
        let edge = ClipDependent {
            bounds,
            inside,
            curved,
            layered: self.in_layer(),
        };
        match edge.mapped(&canvas.local_to_device_as_3x3()) {
            Some(edge) => self.chunks.dependent.push(edge),
            None => self.chunks.clip_sensitive = true,
        }
    }

    /// Whether a layer is open.
    fn in_layer(&self) -> bool {
        self.levels.iter().any(|level| level.layer.is_some())
    }

    fn top(&self) -> Level {
        *self.levels.last().expect("base level")
    }

    fn new_layer(&self) -> Option<LayerShape> {
        Some(LayerShape {
            draws: 0,
            operations: 0,
            first_chunk: self.chunks.chunks.len(),
        })
    }

    /// Adds one operation to the shape of every open layer.
    fn note_in_layers(&mut self, operation: impl Hash + Copy) {
        for level in &mut self.levels {
            if let Some(layer) = &mut level.layer {
                let mut h = DefaultHasher::new();
                layer.operations.hash(&mut h);
                operation.hash(&mut h);
                layer.operations = h.finish();
            }
        }
    }

    fn note_draw(&mut self) {
        self.note_in_layers(u8::MAX);
        for level in &mut self.levels {
            if let Some(layer) = &mut level.layer {
                layer.draws = layer.draws.saturating_add(1);
            }
        }
    }

    /// Pops one save level. A closing layer with one draw folds its shape
    /// into the chunks that can hold that draw.
    fn pop_level(&mut self) {
        let Some(level) = self.levels.pop() else {
            return;
        };
        while self
            .filters
            .last()
            .is_some_and(|open| open.under >= self.levels.len())
        {
            self.filters.pop();
        }
        self.note_in_layers(u8::MAX - 1);
        let Some(layer) = level.layer.filter(|layer| layer.draws == 1) else {
            return;
        };
        let first = layer.first_chunk.min(self.chunks.chunks.len());
        for chunk in self.chunks.chunks[first..]
            .iter_mut()
            .chain(self.open.as_mut())
        {
            let mut h = DefaultHasher::new();
            chunk.fingerprint.hash(&mut h);
            16u8.hash(&mut h);
            layer.operations.hash(&mut h);
            chunk.fingerprint = h.finish();
        }
    }

    /// Keeps a backdrop's reach, spread by the filters of the open layers.
    fn note_backdrop(&mut self, reach: Option<BackdropReach>) {
        let reach = self.filters.iter().rev().fold(reach, |reach, open| {
            reach?.spread(&open.filter, &open.matrix, open.clip)
        });
        self.chunks.backdrops.extend(reach);
    }

    /// Where the canvas lets a draw show. A nested recording's own bounds
    /// limit nothing.
    fn open_clip(&self, canvas: &Canvas) -> Option<Rect> {
        let clip = clip_rect(canvas)?;
        Some(if self.base_clip == Some(clip) {
            UNBOUNDED
        } else {
            clip
        })
    }

    fn close(&mut self) {
        if let Some(chunk) = self.open.take() {
            self.chunks.chunks.push(chunk);
        }
    }

    fn owner(&self) -> ChunkOwner {
        match self.owners.last() {
            Some(&(node, contents, owns_element_box)) => ChunkOwner {
                node: Some(node),
                contents,
                owns_element_box,
                overlay: self.overlay,
            },
            None => ChunkOwner {
                node: None,
                contents: false,
                owns_element_box: false,
                overlay: self.overlay,
            },
        }
    }

    fn retain_paint(&mut self, paint: &Paint, h: &mut DefaultHasher) {
        hash_paint(paint, h);
        let retained = self.chunks.retained_mut();
        if let Some(shader) = paint.shader() {
            retained.push(Retained::Shader(shader));
        }
        if let Some(filter) = paint.color_filter() {
            retained.push(Retained::ColorFilter(filter));
        }
        if let Some(filter) = paint.image_filter() {
            retained.push(Retained::ImageFilter(filter));
        }
        if let Some(filter) = paint.mask_filter() {
            retained.push(Retained::MaskFilter(filter));
        }
        if let Some(effect) = paint.path_effect() {
            retained.push(Retained::PathEffect(effect));
        }
        if let Some(blender) = paint.blender() {
            retained.push(Retained::Blender(blender));
        }
    }
}

impl Observer {
    /// Adds a registered nested recording's chunks, mapped to this canvas,
    /// in place of the one picture draw, so each keeps its owner and only
    /// changed ones damage.
    fn splice(
        &mut self,
        nested: &PaintChunks,
        matrix: Matrix,
        picture_matrix: Option<Matrix>,
        paint: Option<&Paint>,
        clip: Rect,
    ) {
        let top = self.top();
        let matrix = match picture_matrix {
            Some(picture_matrix) => Matrix::concat(&matrix, &picture_matrix),
            None => matrix,
        };
        self.chunks.complete &= nested.complete;
        self.chunks.dithered |= nested.dithered;
        self.chunks.clip_sensitive |= nested.clip_sensitive || nested.dithered && self.in_layer();
        let layered = self.in_layer() || paint.is_some();
        for dependent in &nested.dependent {
            match dependent.mapped(&matrix) {
                Some(mapped) => self.chunks.dependent.push(mapped.with_layer(layered)),
                None => self.chunks.clip_sensitive = true,
            }
        }
        self.chunks
            .retained_mut()
            .extend(nested._retained.iter().cloned());
        self.close();
        // A viewport picture at its original origin with no paint or
        // surrounding effects can carry a nested scroll through unchanged.
        let passthrough =
            top.state == 0 && !self.overlay && paint.is_none() && is_identity_transform(&matrix);
        for chunk in nested.chunks() {
            let bounds = if matrix.has_perspective() {
                clip
            } else {
                let mut mapped = matrix.map_rect(chunk.bounds).0.with_outset((1.0, 1.0));
                if !mapped.intersect(clip) {
                    continue;
                }
                mapped
            };
            let mut h = DefaultHasher::new();
            15u8.hash(&mut h);
            top.state.hash(&mut h);
            hash_matrix(&matrix, &mut h);
            hash_rect(&clip, &mut h);
            if let Some(paint) = paint {
                hash_paint(paint, &mut h);
            }
            chunk.fingerprint.hash(&mut h);
            hash_rect(&chunk.bounds, &mut h);
            // The same hash with the matrix's translation left out.
            let fill = chunk
                .moves
                .filter(|m| passthrough && m.fill && rect_contains(&clip, &m.clip));
            let moves = fill.or_else(|| {
                (!matrix.has_perspective()).then(|| {
                    let mut untranslated = matrix;
                    untranslated.set_translate((0.0, 0.0));
                    let mut d = DefaultHasher::new();
                    15u8.hash(&mut d);
                    top.state.hash(&mut d);
                    hash_matrix(&untranslated, &mut d);
                    hash_rect(&clip, &mut d);
                    if let Some(paint) = paint {
                        hash_paint(paint, &mut d);
                    }
                    chunk.fingerprint.hash(&mut d);
                    hash_rect(&chunk.bounds, &mut d);
                    chunk.moves.map(|inner| inner.drawing).hash(&mut d);
                    Moves {
                        drawing: d.finish(),
                        clip,
                        translation: (matrix.translate_x(), matrix.translate_y()),
                        fill: false,
                    }
                })
            });
            let owner = ChunkOwner {
                overlay: self.overlay,
                ..chunk.owner
            };
            let occurrence = self.occurrences.entry(owner).or_insert(0);
            if self.overlay {
                self.overlay_ink.push(bounds);
            }
            self.chunks.chunks.push(PaintChunk {
                owner,
                occurrence: *occurrence,
                bounds,
                fingerprint: h.finish(),
                moves,
                plain_cover: false,
                uniform: chunk
                    .uniform
                    .filter(|r| passthrough && chunk.plain_cover && rect_contains(&clip, r)),
            });
            *occurrence += 1;
        }
    }
}

/// Whether a picture drawn with `paint` changes only pixels its own draws
/// cover: plain source-over with at most a uniform alpha.
fn splices_through(paint: &Paint) -> bool {
    paint.shader().is_none()
        && paint.color_filter().is_none()
        && paint.image_filter().is_none()
        && paint.mask_filter().is_none()
        && paint.path_effect().is_none()
        && paint.blender().is_none()
        && paint.as_blend_mode() == Some(BlendMode::SrcOver)
}

fn identity<N, T: PointerWrapper<N>>(handle: &T) -> usize {
    handle.inner() as *const N as usize
}

fn hash_matrix(matrix: &Matrix, h: &mut impl Hasher) {
    for index in 0..9 {
        matrix[index].to_bits().hash(h);
    }
}

fn hash_rect(rect: &Rect, h: &mut impl Hasher) {
    for v in [rect.left, rect.top, rect.right, rect.bottom] {
        v.to_bits().hash(h);
    }
}

fn hash_paint(paint: &Paint, h: &mut impl Hasher) {
    let color = paint.color4f();
    for v in [color.r, color.g, color.b, color.a] {
        v.to_bits().hash(h);
    }
    paint.as_blend_mode().map(|mode| mode as i32).hash(h);
    (paint.style() as i32).hash(h);
    paint.stroke_width().to_bits().hash(h);
    paint.stroke_miter().to_bits().hash(h);
    (paint.stroke_cap() as i32).hash(h);
    (paint.stroke_join() as i32).hash(h);
    paint.is_anti_alias().hash(h);
    paint.is_dither().hash(h);
    match paint.shader() {
        Some(shader) => hash_shader(&shader, h),
        None => 0u8.hash(h),
    }
    paint.color_filter().map(|s| identity(&s)).hash(h);
    paint.image_filter().map(|s| identity(&s)).hash(h);
    use skia_safe::Flattenable;
    match paint.mask_filter() {
        Some(filter) => hash_flattened(filter.serialize(), identity(&filter), h),
        None => 0u8.hash(h),
    }
    match paint.path_effect() {
        Some(effect) => hash_flattened(effect.serialize(), identity(&effect), h),
        None => 0u8.hash(h),
    }
    paint.blender().map(|s| identity(&s)).hash(h);
}

/// Serialized shaders up to this many bytes are fingerprinted by content.
const HASHED_SHADER_BYTES: usize = 1 << 16;

/// Fingerprints a shader. The painter makes its gradients again in every
/// recording, so their identity always changes although they draw the same.
/// A shader without an image is hashed by its serialized form, which
/// describes all it draws; an image shader, or a large one, by its identity.
fn hash_shader(shader: &Shader, h: &mut impl Hasher) {
    use skia_safe::Flattenable;
    if !shader.is_a_image() {
        let data = shader.serialize();
        if data.len() <= HASHED_SHADER_BYTES {
            1u8.hash(h);
            data.as_bytes().hash(h);
            return;
        }
    }
    2u8.hash(h);
    identity(shader).hash(h);
}

/// Fingerprints a mask filter or a path effect, which hold no image, by its
/// serialized form: the painter makes its blurs and dashes again in every
/// recording. A large one is hashed by its identity.
fn hash_flattened(data: skia_safe::Data, identity: usize, h: &mut impl Hasher) {
    if data.len() <= HASHED_SHADER_BYTES {
        1u8.hash(h);
        data.as_bytes().hash(h);
    } else {
        2u8.hash(h);
        identity.hash(h);
    }
}

/// Whether compositing a layer with `mode` leaves the backdrop unchanged
/// where the layer is transparent.
fn neutral_under_transparent(mode: Option<BlendMode>) -> bool {
    use BlendMode::*;
    match mode {
        None => false,
        Some(mode) => !matches!(
            mode,
            Clear | Src | SrcIn | DstIn | SrcOut | DstATop | Modulate
        ),
    }
}

/// `rect` grown by what `paint` can add around a draw's geometry, or `None`
/// when the paint cannot bound it.
fn paint_bounds(paint: &Paint, rect: Rect) -> Option<Rect> {
    if paint.path_effect().is_some() {
        return None;
    }
    let mut rect = rect;
    if let Some(filter) = paint.mask_filter() {
        let outset = crate::blur_mask_filters::blur_outset(&filter)?;
        rect = rect.with_outset((outset, outset));
    }
    if paint.style() != PaintStyle::Fill {
        let radius = paint.stroke_width().max(1.0) / 2.0;
        let factor = paint.stroke_miter().max(std::f32::consts::SQRT_2);
        let outset = radius * factor;
        rect = rect.with_outset((outset, outset));
    }
    if let Some(filter) = paint.image_filter() {
        if !filter.can_compute_fast_bounds() {
            return None;
        }
        rect = filter.compute_fast_bounds(rect);
    }
    Some(rect)
}

/// The bounds of `path` drawn with `paint`, whose path effect (a dash, for
/// example) Skia applies first: the bounds of the path the effect makes,
/// grown as `paint` without the effect grows a path.
fn effect_bounds(paint: &Paint, path: &skia_safe::Path) -> Option<Rect> {
    let effect = paint.path_effect()?;
    if effect.needs_ctm() {
        return None;
    }
    let stroke = skia_safe::StrokeRec::from_paint(paint, None, None);
    let cull = path
        .bounds()
        .with_outset((paint.stroke_width() + 1.0, paint.stroke_width() + 1.0));
    let (made, made_stroke) = effect.filter_path(path, &stroke, cull)?;
    // An effect that widens the stroke is drawn wider than `paint` says.
    if made_stroke.width() > stroke.width() {
        return None;
    }
    let mut plain = paint.clone();
    plain.set_path_effect(None);
    paint_bounds(&plain, made.compute_bounds())
}

fn local_bounds(draw: &OwnedDraw) -> Option<Rect> {
    match draw {
        OwnedDraw::Clear(_) | OwnedDraw::Color(..) => None,
        OwnedDraw::Rect(rect, paint) | OwnedDraw::Oval(rect, paint) => {
            paint_bounds(paint, rect.sorted())
        }
        OwnedDraw::RoundRect(rect, _, _, paint) => paint_bounds(paint, rect.sorted()),
        OwnedDraw::Line(a, b, paint) if paint.path_effect().is_some() => {
            let mut path = skia_safe::PathBuilder::new();
            path.move_to(*a).line_to(*b);
            effect_bounds(paint, &path.detach())
        }
        OwnedDraw::Line(a, b, paint) => paint_bounds(
            paint,
            Rect::new(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)),
        ),
        OwnedDraw::Circle(center, radius, paint) => paint_bounds(
            paint,
            Rect::new(
                center.x - radius,
                center.y - radius,
                center.x + radius,
                center.y + radius,
            ),
        ),
        OwnedDraw::RRect(rrect, paint) => paint_bounds(paint, *rrect.rect()),
        OwnedDraw::DRRect(outer, _, paint) => paint_bounds(paint, *outer.rect()),
        OwnedDraw::Path(path, paint) => path.with_path(|path| {
            if path.is_inverse_fill_type() {
                None
            } else if paint.path_effect().is_some() {
                effect_bounds(paint, path)
            } else {
                paint_bounds(paint, *path.bounds())
            }
        }),
        OwnedDraw::Image(_, _, dst, _, paint) => paint_bounds(paint, dst.sorted()),
        OwnedDraw::ImageNine(_, _, dst, _, paint) => match paint {
            Some(paint) => paint_bounds(paint, dst.sorted()),
            None => Some(dst.sorted()),
        },
        OwnedDraw::TextBlob(blob, origin, paint) => {
            paint_bounds(paint, blob.bounds().with_offset(*origin))
        }
        OwnedDraw::String(text, origin, font, paint) => {
            let (_, bounds) = font.measure_str(text, Some(paint));
            paint_bounds(paint, bounds.with_offset(*origin))
        }
        OwnedDraw::Picture(picture, matrix, paint) => {
            // A picture can draw outside its cull rect; only the chunks of
            // a registered recording bound it.
            let chunks = registered_picture(picture)?;
            let mut rect = Rect::new_empty();
            for chunk in chunks.chunks() {
                rect.join(chunk.bounds);
            }
            if let Some(matrix) = matrix {
                if matrix.has_perspective() {
                    return None;
                }
                rect = matrix.map_rect(rect).0;
            }
            match paint {
                Some(paint) => paint_bounds(paint, rect),
                None => Some(rect),
            }
        }
    }
}

fn hash_draw(observer: &mut Observer, draw: &OwnedDraw, h: &mut DefaultHasher) {
    match draw {
        OwnedDraw::Clear(color) => {
            0u8.hash(h);
            for v in [color.r, color.g, color.b, color.a] {
                v.to_bits().hash(h);
            }
        }
        OwnedDraw::Color(color, mode) => {
            1u8.hash(h);
            for v in [color.r, color.g, color.b, color.a] {
                v.to_bits().hash(h);
            }
            (*mode as i32).hash(h);
        }
        OwnedDraw::Rect(rect, paint) => {
            2u8.hash(h);
            hash_rect(rect, h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Line(a, b, paint) => {
            3u8.hash(h);
            for v in [a.x, a.y, b.x, b.y] {
                v.to_bits().hash(h);
            }
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Oval(rect, paint) => {
            4u8.hash(h);
            hash_rect(rect, h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Circle(center, radius, paint) => {
            5u8.hash(h);
            for v in [center.x, center.y, *radius] {
                v.to_bits().hash(h);
            }
            observer.retain_paint(paint, h);
        }
        OwnedDraw::RRect(rrect, paint) => {
            6u8.hash(h);
            hash_rrect(rrect, h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::RoundRect(rect, rx, ry, paint) => {
            7u8.hash(h);
            hash_rect(rect, h);
            rx.to_bits().hash(h);
            ry.to_bits().hash(h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::DRRect(outer, inner, paint) => {
            8u8.hash(h);
            hash_rrect(outer, h);
            hash_rrect(inner, h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Path(path, paint) => {
            9u8.hash(h);
            path.with_path(|path| path.serialize().as_bytes().hash(h));
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Image(image, src, dst, sampling, paint) => {
            10u8.hash(h);
            hash_image(image, h);
            if let Some((rect, constraint)) = src {
                hash_rect(rect, h);
                (*constraint as i32).hash(h);
            }
            hash_rect(dst, h);
            format!("{sampling:?}").hash(h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::ImageNine(image, center, dst, filter, paint) => {
            11u8.hash(h);
            hash_image(image, h);
            [center.left, center.top, center.right, center.bottom].hash(h);
            hash_rect(dst, h);
            (*filter as i32).hash(h);
            if let Some(paint) = paint {
                observer.retain_paint(paint, h);
            }
        }
        OwnedDraw::TextBlob(blob, origin, paint) => {
            12u8.hash(h);
            match div_text::blob_fingerprint::text_blob_fingerprint(blob) {
                Some(fingerprint) => (true, fingerprint).hash(h),
                // Blob ids are never reused within a process.
                None => (false, u64::from(blob.unique_id())).hash(h),
            }
            origin.x.to_bits().hash(h);
            origin.y.to_bits().hash(h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::String(text, origin, font, paint) => {
            13u8.hash(h);
            text.hash(h);
            origin.x.to_bits().hash(h);
            origin.y.to_bits().hash(h);
            div_text::blob_fingerprint::hash_font(font, h);
            observer.retain_paint(paint, h);
        }
        OwnedDraw::Picture(picture, matrix, paint) => {
            14u8.hash(h);
            match registered_picture(picture) {
                Some(chunks) => {
                    chunks.complete.hash(h);
                    for chunk in chunks.chunks() {
                        chunk.fingerprint.hash(h);
                        hash_rect(&chunk.bounds, h);
                    }
                    observer
                        .chunks
                        .retained_mut()
                        .extend(chunks._retained.iter().cloned());
                }
                // Picture ids are never reused within a process.
                None => picture.unique_id().hash(h),
            }
            if let Some(matrix) = matrix {
                hash_matrix(matrix, h);
            }
            if let Some(paint) = paint {
                observer.retain_paint(paint, h);
            }
        }
    }
}

/// Raster images up to this many bytes are fingerprinted by their pixels.
const HASHED_IMAGE_BYTES: usize = 1 << 20;

/// Fingerprints an image. The painter rasters some images again in every
/// recording (a composited scrollbar's track, for one), so their ids always
/// change although their pixels do not. A small raster image is hashed by
/// its pixels and image info instead: drawn the same way, the same pixels
/// give the same output (RFC 0006 A2). Any other image is hashed by its id,
/// which is never reused within a process.
fn hash_image(image: &skia_safe::Image, h: &mut impl Hasher) {
    if let Some(pixmap) = image.peek_pixels() {
        let info = pixmap.info();
        let row = usize::try_from(info.width()).unwrap_or(0) * info.bytes_per_pixel();
        let rows = usize::try_from(info.height()).unwrap_or(0);
        let stride = pixmap.row_bytes();
        if let Some(bytes) = pixmap.bytes() {
            if row > 0 && rows > 0 && row * rows <= HASHED_IMAGE_BYTES && stride >= row {
                if bytes.len() >= stride * (rows - 1) + row {
                    true.hash(h);
                    (info.width(), info.height()).hash(h);
                    (info.color_type() as i32, info.alpha_type() as i32).hash(h);
                    info.color_space()
                        .map(|space| space.serialize().as_bytes().to_vec())
                        .hash(h);
                    for y in 0..rows {
                        bytes[y * stride..y * stride + row].hash(h);
                    }
                    return;
                }
            }
        }
    }
    (false, image.unique_id()).hash(h);
}

fn hash_rrect(rrect: &skia_safe::RRect, h: &mut impl Hasher) {
    hash_rect(rrect.rect(), h);
    for radius in rrect.radii_ref() {
        radius.x.to_bits().hash(h);
        radius.y.to_bits().hash(h);
    }
}

fn clip_rect(canvas: &Canvas) -> Option<Rect> {
    canvas
        .device_clip_bounds()
        .filter(|bounds| !bounds.is_empty())
        .map(|bounds| Rect::from(bounds))
}

/// A state operation on the canvas, before Skia applies it.
pub(crate) fn observe_operation(canvas: &Canvas, operation: &ProgramOperation) {
    with_observer(canvas, |observer| {
        observer.note_in_layers(std::mem::discriminant(operation));
        let mut h = DefaultHasher::new();
        let top = observer.top();
        top.state.hash(&mut h);
        match operation {
            ProgramOperation::Save => observer.levels.push(Level { layer: None, ..top }),
            ProgramOperation::SaveLayerAlpha(bounds, alpha, preserve_lcd_text) => {
                20u8.hash(&mut h);
                preserve_lcd_text.hash(&mut h);
                bounds.map(|b| hash_rect(&b, &mut h));
                alpha.to_bits().hash(&mut h);
                hash_matrix(&canvas.local_to_device_as_3x3(), &mut h);
                let layer = observer.new_layer();
                observer.levels.push(Level {
                    scroll: ScrollClip::Other,
                    state: h.finish(),
                    spread: top.spread,
                    layer,
                });
            }
            ProgramOperation::SaveLayer {
                bounds,
                paint,
                flags,
            } => {
                21u8.hash(&mut h);
                bounds.map(|b| hash_rect(&b, &mut h));
                flags.bits().hash(&mut h);
                let matrix = canvas.local_to_device_as_3x3();
                hash_matrix(&matrix, &mut h);
                let mut spread = top.spread;
                if let Some(paint) = paint {
                    if let Some(filter) = paint.image_filter() {
                        observer.chunks.clip_sensitive = true;
                        observer.filters.push(OpenFilter {
                            under: observer.levels.len(),
                            filter,
                            matrix,
                            clip: observer.open_clip(canvas).unwrap_or_default(),
                        });
                    }
                    observer.retain_paint(paint, &mut h);
                    let spreads = paint.image_filter().is_some()
                        || !neutral_under_transparent(paint.as_blend_mode())
                        || paint.blender().is_some() && paint.as_blend_mode().is_none();
                    if spreads && spread.is_none() {
                        let mut bounds_rect = clip_rect(canvas).unwrap_or_default();
                        if let Some(layer) = bounds {
                            if paint.image_filter().is_none() {
                                let mapped = matrix.map_rect(*layer).0;
                                if !bounds_rect.intersect(mapped) {
                                    bounds_rect = Rect::default();
                                }
                            }
                        }
                        spread = Some(bounds_rect);
                    }
                }
                let layer = observer.new_layer();
                observer.levels.push(Level {
                    scroll: ScrollClip::Other,
                    state: h.finish(),
                    spread,
                    layer,
                });
            }
            // Its pixels depend on all that is under it, also outside a
            // damaged part.
            ProgramOperation::SaveLayerBackdrop(_, filter, area, _) => {
                observer.chunks.complete = false;
                let matrix = canvas.local_to_device_as_3x3();
                let reach = observer
                    .open_clip(canvas)
                    .and_then(|clip| BackdropReach::new(filter, *area, &matrix, clip));
                observer.note_backdrop(reach);
                let layer = observer.new_layer();
                observer.levels.push(Level {
                    scroll: ScrollClip::Other,
                    state: h.finish(),
                    spread: top.spread,
                    layer,
                });
            }
            ProgramOperation::ClipRect(rect, op, aa) => {
                22u8.hash(&mut h);
                hash_rect(rect, &mut h);
                hash_clip(*op, *aa, canvas, &mut h);
                let next = observer.levels.last_mut().expect("base level");
                next.state = h.finish();
                next.scroll = if top.state == 0
                    && !aa
                    && *op == ClipOp::Intersect
                    && is_identity_transform(&canvas.local_to_device_as_3x3())
                {
                    ScrollClip::Hard
                } else {
                    ScrollClip::Other
                };
            }
            ProgramOperation::ClipRRect(rrect, op, aa) => {
                if *aa {
                    observer.note_clip_edge(
                        canvas,
                        *rrect.rect(),
                        rounded_interior(rrect),
                        has_corners(rrect),
                    );
                }
                23u8.hash(&mut h);
                hash_rrect(rrect, &mut h);
                hash_clip(*op, *aa, canvas, &mut h);
                let next = observer.levels.last_mut().expect("base level");
                next.state = h.finish();
                next.scroll = ScrollClip::Other;
            }
            ProgramOperation::ClipPath(path, op, aa) => {
                24u8.hash(&mut h);
                path.with_path(|path| {
                    if *aa {
                        observer.note_clip_edge(
                            canvas,
                            *path.bounds(),
                            Rect::new_empty(),
                            curved_path(path),
                        );
                    }
                    path.serialize().as_bytes().hash(&mut h);
                });
                hash_clip(*op, *aa, canvas, &mut h);
                let next = observer.levels.last_mut().expect("base level");
                next.state = h.finish();
                next.scroll = ScrollClip::Other;
            }
            // The matrix is read at each draw.
            _ => {}
        }
    });
}

fn hash_clip(op: ClipOp, aa: bool, canvas: &Canvas, h: &mut impl Hasher) {
    (op as i32).hash(h);
    aa.hash(h);
    hash_matrix(&canvas.local_to_device_as_3x3(), h);
}

/// A restore, before Skia applies it.
pub(crate) fn observe_restore(canvas: &Canvas) {
    with_observer(canvas, |observer| {
        if observer.levels.len() > 1 {
            observer.pop_level();
        } else {
            observer.chunks.complete = false;
        }
    });
}

/// A `restore_to_count(count)`, before Skia applies it.
pub(crate) fn observe_restore_to(canvas: &Canvas, count: usize) {
    with_observer(canvas, |observer| {
        match count.checked_sub(observer.base_save_count) {
            Some(depth) => {
                while observer.levels.len() > depth + 1 {
                    observer.pop_level();
                }
            }
            None => observer.chunks.complete = false,
        }
    });
}

/// The clip, layer and matrix state at the current save depth of an
/// observed canvas (`recording_reuse` compares it at a fragment's entry).
pub(crate) fn level_state(canvas: &Canvas) -> Option<u64> {
    let mut state = None;
    with_observer(canvas, |observer| {
        let top = observer.top();
        let mut h = DefaultHasher::new();
        top.state.hash(&mut h);
        top.spread.map(|rect| hash_rect(&rect, &mut h));
        top.layer.is_some().hash(&mut h);
        observer.levels.len().hash(&mut h);
        state = Some(h.finish());
    });
    state
}

pub(crate) fn enter_owner(
    canvas: &Canvas,
    node: NodeId,
    owns_element_box: bool,
    phase: PaintOwnerPhase,
) {
    with_observer(canvas, |observer| {
        observer
            .owners
            .push((node, phase == PaintOwnerPhase::Contents, owns_element_box));
    });
}

pub(crate) fn exit_owner(canvas: &Canvas) {
    with_observer(canvas, |observer| {
        observer.owners.pop();
    });
}

/// A draw that escaped the facade: only the whole viewport is safe.
pub(crate) fn mark_incomplete(canvas: &Canvas) {
    with_observer(canvas, |observer| observer.chunks.complete = false);
}

/// One draw, before Skia records it.
pub(crate) fn observe_draw(canvas: &Canvas, draw: &OwnedDraw) {
    with_observer(canvas, |observer| {
        // The levels must follow the canvas's save stack; if they do not,
        // a save or restore escaped the facade.
        if observer.canvas_depth(canvas) != Some(observer.levels.len() - 1) {
            observer.chunks.complete = false;
        }
        observer.note_draw();
        let dithered = match draw {
            OwnedDraw::Clear(_) | OwnedDraw::Color(..) => false,
            OwnedDraw::Rect(_, paint)
            | OwnedDraw::Line(_, _, paint)
            | OwnedDraw::Oval(_, paint)
            | OwnedDraw::Circle(_, _, paint)
            | OwnedDraw::RRect(_, paint)
            | OwnedDraw::RoundRect(_, _, _, paint)
            | OwnedDraw::DRRect(_, _, paint)
            | OwnedDraw::Path(_, paint)
            | OwnedDraw::Image(_, _, _, _, paint)
            | OwnedDraw::TextBlob(_, _, paint)
            | OwnedDraw::String(_, _, _, paint) => paint.is_dither(),
            OwnedDraw::ImageNine(_, _, _, _, paint) => paint.as_ref().is_some_and(Paint::is_dither),
            OwnedDraw::Picture(picture, _, paint) => {
                paint.as_ref().is_some_and(Paint::is_dither)
                    || registered_picture(picture).is_none_or(|chunks| chunks.dithered)
            }
        };
        if dithered {
            observer.chunks.dithered = true;
            if observer.in_layer() {
                observer.chunks.clip_sensitive = true;
            }
        }
        {
            let matrix = canvas.local_to_device_as_3x3();
            // A spliced picture brings its own (see `Observer::splice`).
            let spliced = matches!(draw, OwnedDraw::Picture(picture, _, paint)
                if observer.top().spread.is_none()
                    && paint.as_ref().is_none_or(splices_through)
                    && registered_picture(picture).is_some());
            if !spliced {
                match (clip_dependent(draw, &matrix), local_bounds(draw)) {
                    (Some(dependent), _) => observer.chunks.dependent.push(dependent.with_layer(
                        observer.in_layer() || matches!(draw, OwnedDraw::Picture(_, _, Some(_))),
                    )),
                    // Only its clip bounds it.
                    (None, None) if !matches!(draw, OwnedDraw::Clear(_) | OwnedDraw::Color(..)) => {
                        match clip_rect(canvas) {
                            Some(clip) => observer.chunks.dependent.push(ClipDependent {
                                layered: observer.in_layer(),
                                curved: curved_draw(draw),
                                bounds: clip.with_outset((1.0, 1.0)),
                                inside: Rect::new_empty(),
                            }),
                            None => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        let Some(clip) = observer.open_clip(canvas) else {
            // Fully clipped out: the draw changes no pixel.
            return;
        };
        let top = observer.top();
        let matrix = canvas.local_to_device_as_3x3();
        if let OwnedDraw::Picture(picture, picture_matrix, _) = draw {
            if let Some(chunks) = registered_picture(picture) {
                let matrix = match picture_matrix {
                    Some(picture_matrix) => Matrix::concat(&matrix, picture_matrix),
                    None => matrix,
                };
                observer
                    .chunks
                    .samples
                    .extend(chunks.samples.iter().filter_map(|s| s.mapped(&matrix)));
                for reach in &chunks.backdrops {
                    observer.note_backdrop(reach.mapped(&matrix, clip));
                }
            }
        }
        if let OwnedDraw::Picture(picture, picture_matrix, paint) = draw {
            if top.spread.is_none() && paint.as_ref().is_none_or(splices_through) {
                if let Some(chunks) = registered_picture(picture) {
                    observer.splice(&chunks, matrix, *picture_matrix, paint.as_ref(), clip);
                    return;
                }
            }
        }
        let bounds = match top.spread {
            Some(spread) => spread,
            None => match local_bounds(draw) {
                Some(local) if !matrix.has_perspective() => {
                    let mut mapped = matrix.map_rect(local).0;
                    // Anti-aliasing and hinting can touch one more pixel.
                    mapped = mapped.with_outset((1.0, 1.0));
                    if mapped.intersect(clip) {
                        mapped
                    } else {
                        return;
                    }
                }
                _ => clip,
            },
        };
        let mut h = DefaultHasher::new();
        top.state.hash(&mut h);
        hash_matrix(&matrix, &mut h);
        hash_rect(&clip, &mut h);
        hash_draw(observer, draw, &mut h);
        let fingerprint = h.finish();
        // A rounded or path clip leaves pixels inside its bounds untouched.
        let simple_clip = top.spread.is_none() && canvas.is_clip_rect();
        let uniform = simple_clip
            .then(|| uniform_cover(draw, &matrix, clip))
            .flatten();
        if observer.overlay {
            observer.overlay_ink.push(bounds);
        }
        let owner = observer.owner();
        match &mut observer.open {
            Some(chunk) if chunk.owner == owner => {
                chunk.bounds.join(bounds);
                chunk.moves = None;
                chunk.plain_cover = false;
                chunk.uniform = match (chunk.uniform, uniform) {
                    (Some(mut a), Some(b)) => a.intersect(b).then_some(a),
                    _ => None,
                };
                let mut fold = DefaultHasher::new();
                chunk.fingerprint.hash(&mut fold);
                fingerprint.hash(&mut fold);
                chunk.fingerprint = fold.finish();
            }
            _ => {
                observer.close();
                let moves = if simple_clip
                    && (uniform.is_some() || matches!(draw, OwnedDraw::TextBlob(..)))
                {
                    moving_draw(observer, top.scroll, draw, &matrix, clip)
                } else {
                    None
                };
                let occurrence = observer.occurrences.entry(owner).or_insert(0);
                observer.open = Some(PaintChunk {
                    owner,
                    occurrence: *occurrence,
                    bounds,
                    fingerprint,
                    moves,
                    plain_cover: top.state == 0
                        && uniform.is_some()
                        && is_identity_transform(&matrix),
                    uniform,
                });
                *occurrence += 1;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(node: NodeId, bounds: Rect, fingerprint: u64) -> PaintChunk {
        PaintChunk {
            owner: ChunkOwner {
                node: Some(node),
                contents: false,
                owns_element_box: true,
                overlay: false,
            },
            occurrence: 0,
            bounds,
            fingerprint,
            moves: None,
            uniform: None,
            plain_cover: false,
        }
    }

    fn chunks(list: Vec<PaintChunk>) -> PaintChunks {
        PaintChunks {
            chunks: list,
            complete: true,
            dithered: false,
            clip_sensitive: false,
            dependent: Vec::new(),
            samples: Vec::new(),
            backdrops: Vec::new(),
            _retained: Vec::new(),
        }
    }

    #[test]
    fn unchanged_chunks_damage_nothing_and_changes_damage_old_and_new() {
        let mut document = div_dom::Document::new();
        let one = document.create_node(div_dom::ElementTag::default());
        let two = document.create_node(div_dom::ElementTag::default());
        let a = Rect::from_xywh(0.0, 0.0, 10.0, 10.0);
        let b = Rect::from_xywh(20.0, 0.0, 10.0, 10.0);
        let c = Rect::from_xywh(40.0, 0.0, 10.0, 10.0);
        let old = chunks(vec![chunk(one, a, 1), chunk(two, b, 2)]);
        assert_eq!(old.damage_since(&old), Some(vec![]));
        let moved = chunks(vec![chunk(one, a, 1), chunk(two, c, 2)]);
        assert_eq!(moved.damage_since(&old), Some(vec![b, c]));
        let gone = chunks(vec![chunk(one, a, 1)]);
        assert_eq!(gone.damage_since(&old), Some(vec![b]));
        let swapped = chunks(vec![chunk(two, b, 2), chunk(one, a, 1)]);
        assert_eq!(swapped.damage_since(&old).map(|d| d.len()), Some(1));
        let mut incomplete = old.clone();
        incomplete.complete = false;
        assert_eq!(old.damage_since(&incomplete), None);
    }
}
