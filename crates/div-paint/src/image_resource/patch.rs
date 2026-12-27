//! Pictures resampled on the device's pixels.
//!
//! Every pixel of such a patch depends only on its own row and column, so a
//! part of a patch has the same pixels as the whole one. A picture drawn far
//! larger than the window is therefore made only where it shows, and the
//! patches are kept for the next paints within a budget.

use std::cell::RefCell;

use super::*;

/// The bytes of patches one thread keeps. Past it, patches that no recent
/// paint used go first, and a patch that finds no room is not kept.
const PATCH_BUDGET: usize = 128 * 1024 * 1024;

/// What a kept patch takes besides its pixels, rounded up: its key, which is
/// held twice, the entries of the cache and Skia's image. Without it the cache
/// would hold hundreds of thousands of patches of a few pixels.
const PATCH_OVERHEAD: usize = 1024;

/// The most pixels in one patch, 512 MB of them. Only a picture whose visible
/// part is not known, inside a blur or in perspective, gets that large.
pub(crate) const PATCH_PIXELS: i64 = 1 << 27;

thread_local! {
    static PATCHES: RefCell<ByteLru<PatchKey, Image>> =
        RefCell::new(ByteLru::new(PATCH_BUDGET));
}

/// The picture a patch was made from and everything its pixels depend on.
#[derive(Clone, PartialEq, Eq, Hash)]
struct PatchKey {
    kind: PatchKind,
    /// `Image::unique_id`, which is never given to another image.
    image: u32,
    words: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PatchKind {
    Physical,
    Replaced,
    Tiles,
    Texels,
}

/// Tell the kept patches that this thread starts another paint.
pub(super) fn begin_paint() {
    PATCHES.with(|patches| patches.borrow_mut().begin_paint());
}

/// The bytes of patches this thread keeps.
#[cfg(test)]
pub(crate) fn kept_patch_bytes() -> usize {
    PATCHES.with(|patches| patches.borrow().bytes())
}

fn kept_patch(
    key: PatchKey,
    make: impl FnOnce() -> Result<Image, String>,
) -> Result<Image, String> {
    if let Some(patch) = PATCHES.with(|patches| patches.borrow_mut().reuse(&key)) {
        return Ok(patch);
    }
    let patch = make()?;
    let bytes = patch
        .image_info()
        .compute_min_byte_size()
        .saturating_add(PATCH_OVERHEAD);
    PATCHES.with(|patches| {
        patches
            .borrow_mut()
            .insert_within_budget(key, patch.clone(), bytes);
    });
    Ok(patch)
}

fn rect_words(rect: Rect) -> [u32; 4] {
    [rect.left, rect.top, rect.right, rect.bottom].map(f32::to_bits)
}

fn window_words(window: IRect) -> [u32; 4] {
    [window.left, window.top, window.right, window.bottom].map(|edge| edge as u32)
}

/// Fails for a patch that is empty or larger than [`PATCH_PIXELS`].
fn check_size(width: i32, height: i32) -> Result<(), String> {
    if width <= 0 || height <= 0 {
        return Err("empty image patch".to_string());
    }
    if i64::from(width) * i64::from(height) > PATCH_PIXELS {
        return Err("the image patch is too large".to_string());
    }
    Ok(())
}

/// How [`physical_quantized_image_patch`] samples a picture and covers its
/// edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PatchRules {
    pub(crate) device_scale: f32,
    pub(crate) wrap_x: bool,
    pub(crate) wrap_y: bool,
    pub(crate) rebase_repeat_x_across_raster_tiles: bool,
    pub(crate) rebase_repeat_y_across_raster_tiles: bool,
    pub(crate) coverage_repeats_x: bool,
    pub(crate) coverage_repeats_y: bool,
    pub(crate) repeat_origin: Option<(f32, f32)>,
    pub(crate) replaced: bool,
    pub(crate) full_precision_sampling: bool,
    pub(crate) close_exact_phase_to_predecessor: bool,
    pub(crate) optimize_single_tile: bool,
    pub(crate) floor_color_coverage: bool,
    pub(crate) coverage_bounds: Option<Rect>,
    /// Off for the two-axis corners of a colour-managed replaced image, which
    /// are converted after their coverage.
    pub(crate) convert_before_coverage: bool,
}

impl PatchRules {
    /// The rules for a replaced image.
    pub(crate) fn replaced(
        device_scale: f32,
        full_precision_sampling: bool,
        coverage_bounds: Option<Rect>,
    ) -> Self {
        Self {
            device_scale,
            wrap_x: false,
            wrap_y: false,
            rebase_repeat_x_across_raster_tiles: false,
            rebase_repeat_y_across_raster_tiles: false,
            coverage_repeats_x: false,
            coverage_repeats_y: false,
            repeat_origin: None,
            replaced: true,
            full_precision_sampling,
            close_exact_phase_to_predecessor: false,
            optimize_single_tile: false,
            floor_color_coverage: false,
            coverage_bounds,
            convert_before_coverage: true,
        }
    }

    fn words(&self) -> Vec<u32> {
        let flags = [
            self.wrap_x,
            self.wrap_y,
            self.rebase_repeat_x_across_raster_tiles,
            self.rebase_repeat_y_across_raster_tiles,
            self.coverage_repeats_x,
            self.coverage_repeats_y,
            self.repeat_origin.is_some(),
            self.replaced,
            self.full_precision_sampling,
            self.close_exact_phase_to_predecessor,
            self.optimize_single_tile,
            self.floor_color_coverage,
            self.coverage_bounds.is_some(),
            self.convert_before_coverage,
        ];
        let flags = flags
            .iter()
            .fold(0_u32, |bits, flag| bits << 1 | u32::from(*flag));
        let (origin_x, origin_y) = self.repeat_origin.unwrap_or_default();
        let mut words = vec![
            flags,
            self.device_scale.to_bits(),
            origin_x.to_bits(),
            origin_y.to_bits(),
        ];
        words.extend(rect_words(self.coverage_bounds.unwrap_or_default()));
        words
    }
}

/// A patch, or the part of one that shows, and where it goes.
pub(crate) struct PlacedPatch {
    pub(crate) image: Image,
    /// Where `image` goes, in the units of the picture's destination.
    pub(crate) destination: Rect,
    /// Where the whole patch goes. The same as `destination` for a whole one.
    pub(crate) whole: Rect,
    /// The first column and row of the whole patch that `image` holds.
    pub(crate) origin: (i32, i32),
    /// The size of the whole patch.
    pub(crate) size: (i32, i32),
    pub(crate) analytic_clip: Option<(Rect, Rect)>,
}

/// The patch of [`physical_quantized_image_patch`], kept for later paints.
///
/// `window` gets the device pixels the whole patch covers and answers with
/// those that are needed, or none. Nothing is made for none.
pub(crate) fn visible_physical_patch(
    image: &Image,
    source: Rect,
    destination: Rect,
    rules: &PatchRules,
    window: impl FnOnce(IRect) -> Option<IRect>,
) -> Result<Option<PlacedPatch>, String> {
    let geometry = PatchGeometry::new(image, source, destination, rules)?;
    let whole = geometry.device_rect();
    let Some(window) = window(whole) else {
        return Ok(None);
    };
    check_size(window.width(), window.height())?;
    let mut words = rules.words();
    words.extend(rect_words(source));
    words.extend(rect_words(destination));
    words.extend(window_words(window));
    let key = PatchKey {
        kind: PatchKind::Physical,
        image: image.unique_id(),
        words,
    };
    let patch = kept_patch(key, || geometry.make(image, window))?;
    Ok(Some(PlacedPatch {
        image: patch,
        destination: logical_rect(window, rules.device_scale),
        whole: logical_rect(whole, rules.device_scale),
        origin: (window.left - whole.left, window.top - whole.top),
        size: (whole.width(), whole.height()),
        analytic_clip: geometry.analytic_clip(),
    }))
}

/// The whole patch, made anew.
pub(super) fn whole_physical_patch(
    image: &Image,
    source: Rect,
    destination: Rect,
    rules: &PatchRules,
) -> Result<(Image, Rect, Option<(Rect, Rect)>), String> {
    let geometry = PatchGeometry::new(image, source, destination, rules)?;
    let whole = geometry.device_rect();
    check_size(whole.width(), whole.height())?;
    let patch = geometry.make(image, whole)?;
    Ok((
        patch,
        logical_rect(whole, rules.device_scale),
        geometry.analytic_clip(),
    ))
}

fn logical_rect(device: IRect, device_scale: f32) -> Rect {
    Rect::from_ltrb(
        device.left as f32 / device_scale,
        device.top as f32 / device_scale,
        device.right as f32 / device_scale,
        device.bottom as f32 / device_scale,
    )
}

/// The tiles of a repeated picture: where their columns and rows start, and
/// the size of each.
pub(crate) struct TileGrid<'a> {
    pub(crate) lefts: &'a [f32],
    pub(crate) tops: &'a [f32],
    pub(crate) tile: (f32, f32),
}

/// All tiles of a repeated picture that show in `window`, in device pixels,
/// as one image.
///
/// A tile drawn on its own is a patch behind a hard clip to the tile, whose
/// edges Skia rounds to whole device pixels, so each pixel shows exactly one
/// tile. This takes each pixel from that tile's patch.
pub(crate) fn tiled_patch(
    image: &Image,
    grid: &TileGrid,
    rules: &PatchRules,
    window: IRect,
) -> Result<Image, String> {
    check_size(window.width(), window.height())?;
    let first = |starts: &[f32]| starts.first().copied().unwrap_or(0.0);
    let last = |starts: &[f32]| starts.last().copied().unwrap_or(0.0);
    let mut words = rules.words();
    // All starts follow from the first, the last and their number.
    words.extend([
        first(grid.lefts).to_bits(),
        last(grid.lefts).to_bits(),
        grid.lefts.len() as u32,
        first(grid.tops).to_bits(),
        last(grid.tops).to_bits(),
        grid.tops.len() as u32,
        grid.tile.0.to_bits(),
        grid.tile.1.to_bits(),
    ]);
    words.extend(window_words(window));
    let key = PatchKey {
        kind: PatchKind::Tiles,
        image: image.unique_id(),
        words,
    };
    kept_patch(key, || make_tiled_patch(image, grid, rules, window))
}

fn make_tiled_patch(
    image: &Image,
    grid: &TileGrid,
    rules: &PatchRules,
    window: IRect,
) -> Result<Image, String> {
    let source = Rect::from_wh(image.width() as f32, image.height() as f32);
    let first_left = grid.lefts.first().copied().unwrap_or(0.0);
    let first_top = grid.tops.first().copied().unwrap_or(0.0);
    let tile_at = |left: f32, top: f32| Rect::from_xywh(left, top, grid.tile.0, grid.tile.1);

    let mut rows = vec![None; window.height() as usize];
    let edges = rules
        .coverage_bounds
        .map(|bounds| (bounds.top, bounds.bottom));
    for (index, top) in grid.tops.iter().enumerate() {
        let span = tile_pixels(grid.tops, index, grid.tile.1, edges, rules.device_scale);
        let (start, end) = (span.0.max(window.top), span.1.min(window.bottom));
        if start >= end {
            continue;
        }
        let geometry = PatchGeometry::new(image, source, tile_at(first_left, *top), rules)?;
        for pixel in start.max(geometry.top)..end.min(geometry.top + geometry.height) {
            rows[(pixel - window.top) as usize] = Some(geometry.row(pixel - geometry.top));
        }
    }
    let partial_rows = rows.iter().flatten().any(|row| row.partial_row);
    // Tiles too thin to show on any row leave the window transparent.
    let whole_rows = !partial_rows || rows.iter().flatten().any(|row| !row.partial_row);
    let partial = [whole_rows, partial_rows];

    let mut columns = [Vec::new(), Vec::new()];
    for (partial_row, columns) in [false, true].into_iter().zip(&mut columns) {
        if partial[usize::from(partial_row)] {
            columns.resize(window.width() as usize, None);
        }
    }
    let edges = rules
        .coverage_bounds
        .map(|bounds| (bounds.left, bounds.right));
    for (index, left) in grid.lefts.iter().enumerate() {
        let span = tile_pixels(grid.lefts, index, grid.tile.0, edges, rules.device_scale);
        let (start, end) = (span.0.max(window.left), span.1.min(window.right));
        if start >= end {
            continue;
        }
        let geometry = PatchGeometry::new(image, source, tile_at(*left, first_top), rules)?;
        for (partial_row, columns) in [false, true].into_iter().zip(&mut columns) {
            if columns.is_empty() {
                continue;
            }
            for pixel in start.max(geometry.left)..end.min(geometry.left + geometry.width) {
                columns[(pixel - window.left) as usize] =
                    Some(geometry.column(pixel - geometry.left, partial_row));
            }
        }
    }
    let geometry = PatchGeometry::new(image, source, tile_at(first_left, first_top), rules)?;
    geometry.fill(image, &rows, &columns)
}

/// The pixels in `window` of a picture repeated from `(left, top)` in both
/// directions with one texel to each device pixel. They are copies of the
/// picture's own texels in its own format, so that drawing them does the same
/// as drawing each repeat of the picture.
pub(crate) fn repeated_texels(
    image: &Image,
    (left, top): (i32, i32),
    window: IRect,
) -> Result<Image, String> {
    check_size(window.width(), window.height())?;
    let (width, height) = (image.width(), image.height());
    let first_x = (window.left - left).rem_euclid(width);
    let first_y = (window.top - top).rem_euclid(height);
    let mut words = vec![first_x as u32, first_y as u32];
    words.extend([window.width() as u32, window.height() as u32]);
    let key = PatchKey {
        kind: PatchKind::Texels,
        image: image.unique_id(),
        words,
    };
    kept_patch(key, || {
        let info = image.image_info();
        let texel_bytes = info.bytes_per_pixel();
        let row_bytes = width as usize * texel_bytes;
        let mut texels = zeroed(row_bytes * height as usize)?;
        if !image.read_pixels(info, &mut texels, row_bytes, (0, 0), CachingHint::Allow) {
            return Err("failed to read the pixels of a repeated image".to_string());
        }
        let target_row = window.width() as usize * texel_bytes;
        let mut target = zeroed(target_row * window.height() as usize)?;
        for (row, y) in target.chunks_exact_mut(target_row).zip(first_y as usize..) {
            let start = y % height as usize * row_bytes;
            let repeat = &texels[start..start + row_bytes];
            let mut x = first_x as usize * texel_bytes;
            let mut rest = row;
            while !rest.is_empty() {
                let count = rest.len().min(row_bytes - x);
                let (run, after) = rest.split_at_mut(count);
                run.copy_from_slice(&repeat[x..x + count]);
                (rest, x) = (after, 0);
            }
        }
        skia_safe::images::raster_from_data(
            &info.with_dimensions((window.width(), window.height())),
            Data::new_copy(&target),
            target_row,
        )
        .ok_or_else(|| "failed to retain the pixels of a repeated image".to_string())
    })
}

/// The device pixels, first and past the last, that show one tile of an axis.
/// Its outer edges close over a partly covered pixel at the pattern's `edges`.
fn tile_pixels(
    starts: &[f32],
    index: usize,
    size: f32,
    edges: Option<(f32, f32)>,
    device_scale: f32,
) -> (i32, i32) {
    const EDGE: f32 = 1.0e-4;
    let pixel = |edge: f32| (edge * device_scale + 0.5).floor() as i32;
    let start = starts[index];
    let end = start + size;
    let at_start = edges.is_some_and(|(edge, _)| (start - edge).abs() <= EDGE);
    let at_end = edges.is_some_and(|(_, edge)| (end - edge).abs() <= EDGE);
    (
        if at_start {
            (start * device_scale).floor() as i32
        } else {
            pixel(start)
        },
        if at_end {
            (end * device_scale).ceil() as i32
        } else {
            pixel(starts.get(index + 1).copied().unwrap_or(end))
        },
    )
}

/// Where one pixel of an axis reads the picture, and how much of the pixel
/// the picture covers.
#[derive(Clone, Copy)]
struct Sample {
    /// The pixel's place in its patch.
    target: i32,
    /// The texel before the sample point, before wrapping or clamping.
    raw: i32,
    low: usize,
    high: usize,
    /// The packed interpolation weight of `high`, in sixteenths.
    weight: u32,
    /// The same weight in full precision.
    fraction: f64,
    coverage: u32,
    /// Whether Skia's antialiased rect fill reaches the pixel.
    touched: bool,
    /// Whether the axis covers its edges as the packed path does.
    packed_coverage: bool,
    /// Rows: whether a rect fill blits the row as one partly covered line.
    partial_row: bool,
    /// Rows: whether the row belongs to the first tile of a repeat.
    first_repeat: bool,
    /// Columns: whether the destination's width is not a whole number.
    fractional_extent: bool,
}

/// One picture on one destination: where the pixels of its patch are and what
/// each row and column of them samples.
struct PatchGeometry<'a> {
    rules: &'a PatchRules,
    image_width: i32,
    image_height: i32,
    /// The image has a colour space of its own and is a replaced one.
    color_managed_replaced: bool,
    sampling_source: Rect,
    sampling_destination: Rect,
    single_tile_subset: bool,
    physical_destination: Rect,
    physical_repeat_origin: Option<(f32, f32)>,
    coverage_x: (f32, f32),
    coverage_y: (f32, f32),
    packed_coverage_x: bool,
    packed_coverage_y: bool,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    texels_x: (i32, i32),
    texels_y: (i32, i32),
    inverse_scale_x: f64,
    inverse_scale_y: f64,
    bit_preserving_x: bool,
    bit_preserving_y: bool,
    single_axis_background_repeat: bool,
    skia_rect_edges: bool,
}

impl<'a> PatchGeometry<'a> {
    fn new(
        image: &Image,
        source: Rect,
        destination: Rect,
        rules: &'a PatchRules,
    ) -> Result<Self, String> {
        let device_scale = rules.device_scale;
        if !device_scale.is_finite()
            || device_scale <= 0.0
            || source.width() <= 0.0
            || source.height() <= 0.0
            || destination.width() <= 0.0
            || destination.height() <= 0.0
        {
            return Err("invalid physical image patch dimensions".to_string());
        }

        let (sampling_source, sampling_destination, sampling_coverage_bounds, single_tile_subset) =
            if rules.optimize_single_tile
                && !rules.replaced
                && !rules.coverage_repeats_x
                && !rules.coverage_repeats_y
            {
                rules
                    .coverage_bounds
                    .and_then(|clip| blink_single_tile_subset(source, destination, clip))
                    .map_or(
                        (source, destination, rules.coverage_bounds, false),
                        |(subset, snapped)| (subset, snapped, Some(snapped), true),
                    )
            } else {
                (source, destination, rules.coverage_bounds, false)
            };

        let physical_destination = Rect::from_ltrb(
            sampling_destination.left * device_scale,
            sampling_destination.top * device_scale,
            sampling_destination.right * device_scale,
            sampling_destination.bottom * device_scale,
        );
        let physical_coverage_bounds = sampling_coverage_bounds.map(|bounds| {
            Rect::from_ltrb(
                bounds.left * device_scale,
                bounds.top * device_scale,
                bounds.right * device_scale,
                bounds.bottom * device_scale,
            )
        });
        let physical_repeat_origin = rules
            .repeat_origin
            .map(|(x, y)| (x * device_scale, y * device_scale));
        let coverage_x = physical_image_axis_coverage_bounds(
            physical_destination.left,
            physical_destination.right,
            physical_coverage_bounds.map(|bounds| (bounds.left, bounds.right)),
            rules.coverage_repeats_x,
        );
        let coverage_y = physical_image_axis_coverage_bounds(
            physical_destination.top,
            physical_destination.bottom,
            physical_coverage_bounds.map(|bounds| (bounds.top, bounds.bottom)),
            rules.coverage_repeats_y,
        );
        let downscaled_x = physical_destination.width() + 1.0e-5 < source.width();
        let downscaled_y = physical_destination.height() + 1.0e-5 < source.height();
        let packed_replaced = rules.replaced && !rules.full_precision_sampling;
        let left = physical_destination.left.floor() as i32;
        let top = physical_destination.top.floor() as i32;
        let width = (physical_destination.right.ceil() as i32).saturating_sub(left);
        let height = (physical_destination.bottom.ceil() as i32).saturating_sub(top);
        if width <= 0 || height <= 0 {
            return Err("empty physical image patch".to_string());
        }

        let image_width = image.width();
        let image_height = image.height();
        // A clipped replaced image uses strict source-rectangle sampling.
        // Without shrinking the clamp domain together with the destination
        // clip, the bilinear footprint can read the first texel outside the
        // visible part of the object (most visibly where a clipped JPEG color
        // quadrant begins). Work in physical destination space so the source
        // domain and the packed coverage below consume the identical resolved
        // clip.
        let strict_source_domain =
            physical_coverage_bounds
                .filter(|_| rules.replaced)
                .map(|bounds| {
                    let visible_left = bounds.left.max(physical_destination.left);
                    let visible_top = bounds.top.max(physical_destination.top);
                    let visible_right = bounds.right.min(physical_destination.right);
                    let visible_bottom = bounds.bottom.min(physical_destination.bottom);
                    Rect::from_ltrb(
                        sampling_source.left
                            + (visible_left - physical_destination.left)
                                / physical_destination.width()
                                * sampling_source.width(),
                        sampling_source.top
                            + (visible_top - physical_destination.top)
                                / physical_destination.height()
                                * sampling_source.height(),
                        sampling_source.left
                            + (visible_right - physical_destination.left)
                                / physical_destination.width()
                                * sampling_source.width(),
                        sampling_source.top
                            + (visible_bottom - physical_destination.top)
                                / physical_destination.height()
                                * sampling_source.height(),
                    )
                });
        // A single background tile is drawn as an image, not as a pattern, so
        // sampling stays inside the visible subset.
        let strict_source_domain =
            strict_source_domain.or(single_tile_subset.then_some(sampling_source));
        let min_x = strict_source_domain
            .map_or(source.left, |domain| domain.left)
            .floor()
            .max(source.left.floor())
            .max(0.0) as i32;
        let max_x = (strict_source_domain
            .map_or(source.right, |domain| domain.right)
            .ceil() as i32
            - 1)
        .min(source.right.ceil() as i32 - 1)
        .min(image_width - 1);
        let min_y = strict_source_domain
            .map_or(source.top, |domain| domain.top)
            .floor()
            .max(source.top.floor())
            .max(0.0) as i32;
        let max_y = (strict_source_domain
            .map_or(source.bottom, |domain| domain.bottom)
            .ceil() as i32
            - 1)
        .min(source.bottom.ceil() as i32 - 1)
        .min(image_height - 1);
        if min_x > max_x || min_y > max_y {
            return Err("the image patch shows no texel".to_string());
        }
        // An integral one-to-one image mapping is a texel copy. The
        // predecessor closure used by translated nine-slice/filter paths must
        // not turn exact source coordinates into a 15/16 bilinear blend in
        // this case.
        let bit_preserving_x = !rules.wrap_x
            && (physical_destination.width() - sampling_source.width()).abs() <= 1.0e-5
            && physical_destination.left.rem_euclid(1.0).abs() <= 1.0e-5
            && sampling_source.left.rem_euclid(1.0).abs() <= 1.0e-5;
        let bit_preserving_y = !rules.wrap_y
            && (physical_destination.height() - sampling_source.height()).abs() <= 1.0e-5
            && physical_destination.top.rem_euclid(1.0).abs() <= 1.0e-5
            && sampling_source.top.rem_euclid(1.0).abs() <= 1.0e-5;
        Ok(Self {
            rules,
            image_width,
            image_height,
            color_managed_replaced: rules.replaced && image.color_space().is_some(),
            sampling_source,
            sampling_destination,
            single_tile_subset,
            physical_destination,
            physical_repeat_origin,
            coverage_x,
            coverage_y,
            packed_coverage_x: packed_replaced || rules.coverage_repeats_x || downscaled_x,
            packed_coverage_y: packed_replaced || rules.coverage_repeats_y || downscaled_y,
            left,
            top,
            width,
            height,
            texels_x: (min_x, max_x),
            texels_y: (min_y, max_y),
            // Derive the mathematical sample phase in f64 before reducing it
            // to Ganesh's four fractional bits. Common exact ratios such as
            // 60/53 can fall just below a half in f32, changing a packed
            // weight from 8 to 7.
            inverse_scale_x: f64::from(sampling_source.width())
                / f64::from(physical_destination.width()),
            inverse_scale_y: f64::from(sampling_source.height())
                / f64::from(physical_destination.height()),
            bit_preserving_x,
            bit_preserving_y,
            single_axis_background_repeat: !rules.replaced
                && (rules.coverage_repeats_x ^ rules.coverage_repeats_y),
            // The caller draws this patch as an antialiased rect at the
            // fractional destination, so Skia applies the edge coverage. See
            // `replaced_image_patch_draws_as_skia_rect_fill`.
            skia_rect_edges: rules.replaced
                && replaced_image_patch_draws_as_skia_rect_fill(
                    rules.full_precision_sampling,
                    sampling_coverage_bounds,
                ),
        })
    }

    /// The device pixels of the whole patch.
    fn device_rect(&self) -> IRect {
        IRect::from_xywh(self.left, self.top, self.width, self.height)
    }

    fn analytic_clip(&self) -> Option<(Rect, Rect)> {
        self.single_tile_subset
            .then_some((self.sampling_source, self.sampling_destination))
    }

    /// What row `target_y` of the patch samples.
    fn row(&self, target_y: i32) -> Sample {
        let rules = self.rules;
        let device_scale = rules.device_scale;
        let (min_y, max_y) = self.texels_y;
        let (sampling_source, physical_destination) =
            (self.sampling_source, self.physical_destination);
        let destination_y = self.top + target_y;
        let device_y = f64::from(destination_y) + 0.5;
        let source_y = if rules.full_precision_sampling && self.single_axis_background_repeat {
            full_precision_repeated_source_coordinate(
                sampling_source.top,
                sampling_source.height(),
                self.physical_repeat_origin
                    .map_or(physical_destination.top, |(_, y)| y),
                physical_destination.height(),
                destination_y,
            )
        } else {
            f64::from(sampling_source.top)
                + (device_y - f64::from(physical_destination.top)) * self.inverse_scale_y
                - 0.5
        };
        let replaced_fixed_y = (rules.replaced && !rules.full_precision_sampling).then(|| {
            replaced_sample_fixed_at(
                sampling_source.top,
                sampling_source.height(),
                self.sampling_destination.top,
                self.sampling_destination.height(),
                device_scale,
                destination_y,
                false,
                false,
            )
        });
        // Skia blits a partly covered top or bottom row in shorter runs, so
        // the horizontal scanline restarts more often there.
        let partial_row = if rules.replaced {
            anti_fill_rect_partial_row(
                self.sampling_destination.top * device_scale,
                self.sampling_destination.bottom * device_scale,
                destination_y,
            )
        } else {
            anti_fill_rect_partial_row(self.coverage_y.0, self.coverage_y.1, destination_y)
        };
        let repeated_fixed_y = rules.wrap_y.then(|| {
            repeated_subrect_sample_fixed_at(
                min_y,
                max_y - min_y + 1,
                self.physical_repeat_origin
                    .map_or(physical_destination.top, |(_, y)| y),
                physical_destination.height(),
                destination_y,
                rules.rebase_repeat_y_across_raster_tiles,
                None,
            )
        });
        let closes_to_predecessor = rules.close_exact_phase_to_predecessor
            && !self.bit_preserving_y
            && !rules.replaced
            && !rules.wrap_y
            && sampling_source.top.abs() <= f32::EPSILON
            && (source_y - source_y.round()).abs() <= 1.0e-9;
        let sample = self.sample(
            target_y,
            source_y,
            replaced_fixed_y,
            repeated_fixed_y,
            closes_to_predecessor,
            rules.wrap_y,
            self.texels_y,
            self.image_height,
        );
        Sample {
            coverage: physical_axis_coverage(
                destination_y,
                self.coverage_y.0,
                self.coverage_y.1,
                self.packed_coverage_y,
            ),
            touched: self.skia_rect_edges
                && skia_rect_axis_touches(destination_y, self.coverage_y.0, self.coverage_y.1),
            packed_coverage: self.packed_coverage_y,
            partial_row,
            first_repeat: self.physical_repeat_origin.is_some_and(|(_, origin_y)| {
                (f64::from(physical_destination.top) - f64::from(origin_y)).abs() <= 1.0e-9
            }),
            ..sample
        }
    }

    /// What column `target_x` of the patch samples in rows of one kind.
    fn column(&self, target_x: i32, partial_row: bool) -> Sample {
        let rules = self.rules;
        let device_scale = rules.device_scale;
        let (min_x, max_x) = self.texels_x;
        let (sampling_source, physical_destination) =
            (self.sampling_source, self.physical_destination);
        let destination_x = self.left + target_x;
        let device_x = f64::from(destination_x) + 0.5;
        let source_x = if rules.full_precision_sampling && self.single_axis_background_repeat {
            full_precision_repeated_source_coordinate(
                sampling_source.left,
                sampling_source.width(),
                self.physical_repeat_origin
                    .map_or(physical_destination.left, |(x, _)| x),
                physical_destination.width(),
                destination_x,
            )
        } else {
            f64::from(sampling_source.left)
                + (device_x - f64::from(physical_destination.left)) * self.inverse_scale_x
                - 0.5
        };
        let replaced_fixed_x = (rules.replaced && !rules.full_precision_sampling).then(|| {
            replaced_sample_fixed_at(
                sampling_source.left,
                sampling_source.width(),
                self.sampling_destination.left,
                self.sampling_destination.width(),
                device_scale,
                destination_x,
                true,
                partial_row,
            )
        });
        let repeated_fixed_x = rules.wrap_x.then(|| {
            // A clipped repeat fill advances each scanline from its span
            // start, which decides a half-texel tie by the rounding of
            // Skia's f32 inverse matrix.
            let scanline = (rules.close_exact_phase_to_predecessor
                && rules.coverage_bounds.is_some())
            .then_some(LegacyRepeatScanline {
                tile_start: rules
                    .repeat_origin
                    .map_or(self.sampling_destination.left, |(x, _)| x),
                tile_extent: self.sampling_destination.width(),
                device_scale,
                fill_start: self.coverage_x.0,
                fill_end: self.coverage_x.1,
                partial_row,
            });
            repeated_subrect_sample_fixed_at(
                min_x,
                max_x - min_x + 1,
                self.physical_repeat_origin
                    .map_or(physical_destination.left, |(x, _)| x),
                physical_destination.width(),
                destination_x,
                rules.rebase_repeat_x_across_raster_tiles,
                scanline,
            )
        });
        let closes_to_predecessor = rules.close_exact_phase_to_predecessor
            && !self.bit_preserving_x
            && !rules.replaced
            && !rules.wrap_x
            && (source_x - source_x.round()).abs() <= 1.0e-9;
        let sample = self.sample(
            target_x,
            source_x,
            replaced_fixed_x,
            repeated_fixed_x,
            closes_to_predecessor,
            rules.wrap_x,
            self.texels_x,
            self.image_width,
        );
        Sample {
            coverage: physical_axis_coverage(
                destination_x,
                self.coverage_x.0,
                self.coverage_x.1,
                self.packed_coverage_x,
            ),
            touched: self.skia_rect_edges
                && skia_rect_axis_touches(destination_x, self.coverage_x.0, self.coverage_x.1),
            packed_coverage: self.packed_coverage_x,
            fractional_extent: (physical_destination.width()
                - physical_destination.width().round())
            .abs()
                > 1.0e-5,
            ..sample
        }
    }

    /// The texels and weights of one pixel of an axis; its coverage is left
    /// to the caller.
    #[allow(clippy::too_many_arguments)]
    fn sample(
        &self,
        target: i32,
        source: f64,
        replaced_fixed: Option<i64>,
        repeated_fixed: Option<(i32, i32, u32)>,
        closes_to_predecessor: bool,
        wraps: bool,
        (first, last): (i32, i32),
        extent: i32,
    ) -> Sample {
        let full_precision = self.rules.full_precision_sampling;
        let raw = if full_precision {
            source.floor() as i32
        } else {
            replaced_fixed
                .map(|fixed| (fixed >> 32) as i32)
                .or_else(|| repeated_fixed.map(|(low, _, _)| low))
                .unwrap_or_else(|| source.floor() as i32 - i32::from(closes_to_predecessor))
        };
        let weight = replaced_fixed
            .map(|fixed| ((fixed >> 28) & 0xf) as u32)
            .or_else(|| repeated_fixed.map(|(_, _, weight)| weight))
            .unwrap_or_else(|| {
                if closes_to_predecessor {
                    15
                } else {
                    ((source - f64::from(raw)) * 16.0).floor().clamp(0.0, 15.0) as u32
                }
            });
        let texel = |raw: i32| {
            if wraps {
                raw.rem_euclid(extent) as usize
            } else {
                raw.clamp(first, last) as usize
            }
        };
        let (low, high) = match repeated_fixed {
            Some((low, high, _)) if !full_precision => (low as usize, high as usize),
            _ => (texel(raw), texel(raw.saturating_add(1))),
        };
        Sample {
            target,
            raw,
            low,
            high,
            weight,
            fraction: (source - f64::from(raw)).clamp(0.0, 1.0),
            coverage: 0,
            touched: false,
            packed_coverage: false,
            partial_row: false,
            first_repeat: false,
            fractional_extent: false,
        }
    }

    /// The part of the patch in `window`, given in device pixels.
    fn make(&self, image: &Image, window: IRect) -> Result<Image, String> {
        let rows: Vec<_> = (window.top..window.bottom)
            .map(|pixel| Some(self.row(pixel - self.top)))
            .collect();
        let columns = [false, true].map(|partial_row| {
            if rows
                .iter()
                .flatten()
                .any(|row| row.partial_row == partial_row)
            {
                (window.left..window.right)
                    .map(|pixel| Some(self.column(pixel - self.left, partial_row)))
                    .collect()
            } else {
                Vec::new()
            }
        });
        self.fill(image, &rows, &columns)
    }

    /// The picture sampled by `rows` and `columns`; the second list of
    /// columns is for partly covered rows. A pixel without a row or a column
    /// is transparent.
    fn fill(
        &self,
        image: &Image,
        rows: &[Option<Sample>],
        columns: &[Vec<Option<Sample>>; 2],
    ) -> Result<Image, String> {
        let width = columns[0].len().max(columns[1].len());
        // Physical patches are already-resolved destination texels. Convert
        // color-managed replaced resources to the destination sRGB space
        // before folding fractional edge coverage into their premultiplied
        // channels. Applying the ICC transform after premultiplication loses
        // low non-zero channels at half-covered edges, while opaque interior
        // pixels happen to survive and conceal the ordering error.
        let color_space = if self.color_managed_replaced && self.rules.convert_before_coverage {
            Some(ColorSpace::new_srgb())
        } else if self.rules.replaced {
            image.color_space()
        } else {
            None
        };
        let texels = Texels::read(
            image,
            color_space.clone(),
            columns.iter().flatten().flatten(),
            rows.iter().flatten(),
        )?;
        let mut target = PatchPixels::new(width, rows.len())?;
        for (row, pixels) in rows.iter().zip(target.rows()) {
            let Some(row) = row else {
                continue;
            };
            let columns = &columns[usize::from(row.partial_row)];
            for (column, pixel) in columns.iter().zip(pixels.chunks_exact_mut(4)) {
                if let Some(column) = column {
                    pixel.copy_from_slice(&self.pixel(&texels, column, row));
                }
            }
        }
        target.into_image(color_space)
    }

    fn pixel(&self, texels: &Texels, x: &Sample, y: &Sample) -> [u8; 4] {
        let rules = self.rules;
        let geometric_coverage = if self.single_tile_subset {
            // A single tile's samples stay opaque; its edge coverage applies
            // after the shader, by the clip that the caller gets with the
            // patch. Coverage here would change the order of the integer
            // interpolation at the first and the last pixels.
            255
        } else if self.skia_rect_edges {
            // Keep the full sample wherever Skia's rect fill touches.
            if !x.touched || !y.touched {
                return [0; 4];
            }
            255
        } else {
            combine_physical_axis_coverage(x.coverage, y.coverage)
        };
        if self.color_managed_replaced && !self.skia_rect_edges {
            // Chromium converts a color-managed replaced image before
            // applying a one-axis edge mask, but converts the
            // already-premultiplied sample at the intersection of two
            // analytic edges. Keep those two color-space operations in
            // separate image draws so neither pass is interpreted in the
            // other's color space.
            let partial = |coverage: u32| coverage != 0 && coverage != 255;
            let is_corner = partial(x.coverage) && partial(y.coverage);
            if is_corner == rules.convert_before_coverage {
                return [0; 4];
            }
        }
        let corners = [
            texels.at(x.low, y.low),
            texels.at(x.high, y.low),
            texels.at(x.low, y.high),
            texels.at(x.high, y.high),
        ];
        let repeats = rules.coverage_repeats_x || rules.coverage_repeats_y;
        let wraps = rules.wrap_x || rules.wrap_y;
        let mut pixel = [0_u8; 4];
        for (channel, target) in pixel.iter_mut().enumerate() {
            let value = if rules.full_precision_sampling {
                self.full_precision_value(corners.map(|texel| texel[channel]), x, y)
            } else {
                let [top_low, top_high, bottom_low, bottom_high] =
                    corners.map(|texel| u32::from(texel[channel]));
                let (wx, wy) = (x.weight, y.weight);
                (top_low * (16 - wx) * (16 - wy)
                    + top_high * wx * (16 - wy)
                    + bottom_low * (16 - wx) * wy
                    + bottom_high * wx * wy)
                    >> 8
            };
            // Replaced images carry their outer analytic coverage in the
            // physical patch itself. Chromium's packed pipeline stores color
            // channels with nearest premultiplication while alpha closes a
            // non-empty fractional span upward. Replaying these pixels
            // without another AA contour avoids double coverage.
            let value = if (rules.replaced || rules.coverage_bounds.is_some())
                && geometric_coverage < 255
            {
                if channel == 3 {
                    ((value * geometric_coverage + 255) >> 8).min(255)
                } else if !rules.replaced
                    && rules.coverage_bounds.is_some()
                    && x.fractional_extent
                    && x.raw == 0
                    && x.weight >= 8
                {
                    (value * geometric_coverage + 127) / 255
                } else {
                    let rounding_bias = if rules.floor_color_coverage {
                        // Transparent native resources are premultiplied into
                        // the analytic edge mask with truncation. Their alpha
                        // still closes a non-empty span above, so composition
                        // over the canvas reconstructs the browser's
                        // one-step-darker resource contour.
                        0
                    } else if rules.full_precision_sampling {
                        // Full-phase sampling premultiplies after color
                        // interpolation and closes every non-empty eight-bit
                        // product upward. The packed path uses geometric
                        // coverage itself as the product bias.
                        255
                    } else if rules.close_exact_phase_to_predecessor && repeats && wraps {
                        // Opaque-border bleed avoidance carries repeated
                        // bitmap color through the legacy packed clip ramp.
                        // Its low half retains one extra half-span closure;
                        // its high half uses the packed coverage itself as
                        // the product bias.
                        opaque_border_repeated_color_coverage_bias(geometric_coverage)
                    } else {
                        physical_color_coverage_rounding_bias(
                            rules.coverage_bounds.is_some(),
                            x.packed_coverage || y.packed_coverage,
                            repeats && wraps,
                            rules.replaced,
                            geometric_coverage,
                            x.target,
                            y.target,
                            x.raw,
                            x.fractional_extent,
                        )
                    };
                    (value * geometric_coverage + rounding_bias) >> 8
                }
            } else {
                value
            };
            *target = value as u8;
        }
        pixel
    }

    /// Eligible decoded-image paths retain the complete inverse-matrix phase
    /// through bilinear sampling. This is distinct from the four-bit phase
    /// used by packed palette, mip-backed, and adjusted-repeat draws.
    fn full_precision_value(&self, corners: [u8; 4], x: &Sample, y: &Sample) -> u32 {
        let [top_low, top_high, bottom_low, bottom_high] = corners.map(f64::from);
        let (fx, fy) = (x.fraction, y.fraction);
        let top = top_low * (1.0 - fx) + top_high * fx;
        let bottom = bottom_low * (1.0 - fx) + bottom_high * fx;
        let interpolated = top * (1.0 - fy) + bottom * fy;
        let half_tie = (interpolated.fract() - 0.5).abs() <= 1.0e-9;
        let vertical_half_tie = !self.rules.replaced
            && !self.single_axis_background_repeat
            && self.rules.wrap_y
            && y.first_repeat
            && half_tie
            && (top - bottom).abs() > 1.0e-9;
        if vertical_half_tie {
            interpolated.floor() as u32
        } else if self.rules.replaced {
            interpolated.round() as u32
        } else {
            let stable_interpolated = if half_tie {
                interpolated.floor() + 0.5
            } else {
                interpolated
            };
            stable_interpolated.round_ties_even() as u32
        }
    }
}

/// The texels of a picture that a patch reads.
struct Texels {
    pixels: Vec<u8>,
    left: usize,
    top: usize,
    row_bytes: usize,
}

impl Texels {
    fn read<'s>(
        image: &Image,
        color_space: Option<ColorSpace>,
        columns: impl Iterator<Item = &'s Sample>,
        rows: impl Iterator<Item = &'s Sample>,
    ) -> Result<Self, String> {
        let span = |samples: &mut dyn Iterator<Item = &'s Sample>| {
            samples.fold(None, |span: Option<(usize, usize)>, sample| {
                let (low, high) = (sample.low.min(sample.high), sample.low.max(sample.high));
                Some(span.map_or((low, high), |(first, last)| {
                    (first.min(low), last.max(high))
                }))
            })
        };
        let columns = span(&mut { columns }).unwrap_or((0, 0));
        let rows = span(&mut { rows }).unwrap_or((0, 0));
        Self::read_part(image, color_space, columns, rows)
    }

    /// The texels from the first to the last column and row, both included.
    fn read_part(
        image: &Image,
        color_space: Option<ColorSpace>,
        (left, right): (usize, usize),
        (top, bottom): (usize, usize),
    ) -> Result<Self, String> {
        let (width, height) = (right - left + 1, bottom - top + 1);
        let row_bytes = width * 4;
        let mut pixels = zeroed(row_bytes * height)?;
        let info = ImageInfo::new_n32_premul((width as i32, height as i32), color_space);
        if !image.read_pixels(
            &info,
            &mut pixels,
            row_bytes,
            (left as i32, top as i32),
            CachingHint::Allow,
        ) {
            return Err("failed to read the pixels of an image patch".to_string());
        }
        Ok(Self {
            pixels,
            left,
            top,
            row_bytes,
        })
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let start = (y - self.top) * self.row_bytes + (x - self.left) * 4;
        let texel = &self.pixels[start..start + 4];
        [texel[0], texel[1], texel[2], texel[3]]
    }
}

/// The pixels of a patch that is being made.
struct PatchPixels {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

impl PatchPixels {
    fn new(width: usize, height: usize) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("empty image patch".to_string());
        }
        Ok(Self {
            pixels: zeroed(width * height * 4)?,
            width,
            height,
        })
    }

    fn rows(&mut self) -> std::slice::ChunksExactMut<'_, u8> {
        self.pixels.chunks_exact_mut(self.width * 4)
    }

    fn into_image(self, color_space: Option<ColorSpace>) -> Result<Image, String> {
        let info = ImageInfo::new_n32_premul((self.width as i32, self.height as i32), color_space);
        skia_safe::images::raster_from_data(&info, Data::new_copy(&self.pixels), self.width * 4)
            .ok_or_else(|| "failed to retain image patch pixels".to_string())
    }
}

/// `bytes` zeros, or an error where there is no memory for them.
fn zeroed(bytes: usize) -> Result<Vec<u8>, String> {
    let mut zeros = Vec::new();
    zeros
        .try_reserve_exact(bytes)
        .map_err(|_| "no memory for an image patch".to_string())?;
    zeros.resize(bytes, 0);
    Ok(zeros)
}

/// The part in `window` of the patch that [`quantized_image_patch`] makes for
/// a replaced image of `width` by `height` pixels, kept for later paints.
/// `window` counts from the patch's own corner.
pub(crate) fn visible_replaced_patch(
    image: &Image,
    source: Rect,
    destination: Rect,
    (width, height): (i32, i32),
    window: IRect,
) -> Result<Image, String> {
    let mut words = vec![width as u32, height as u32];
    words.extend(rect_words(source));
    words.extend(rect_words(destination));
    words.extend(window_words(window));
    let key = PatchKey {
        kind: PatchKind::Replaced,
        image: image.unique_id(),
        words,
    };
    kept_patch(key, || {
        quantized_patch_part(
            image,
            source,
            destination,
            (width, height),
            ImagePatchPhase::Replaced,
            window,
        )
    })
}

/// Where one pixel of an axis of a [`quantized_patch_part`] reads the picture.
struct QuantizedSample {
    low: usize,
    high: usize,
    /// The weight of `high`, a multiple of 1/16.
    fraction: f32,
}

/// One axis of a [`quantized_patch_part`].
struct QuantizedAxis {
    phase: ImagePatchPhase,
    source_start: f32,
    source_end: f32,
    source_extent: f32,
    destination_start: f32,
    destination_extent: f32,
    /// The number of pixels of the whole patch and of texels of the image.
    extent: i32,
    image_extent: i32,
    /// The columns, whose shader accumulates along a scanline.
    horizontal: bool,
}

impl QuantizedAxis {
    /// The first and the last texel of the source.
    fn texels(&self) -> (i32, i32) {
        (
            self.source_start.floor().max(0.0) as i32,
            (self.source_end.ceil() as i32 - 1).min(self.image_extent - 1),
        )
    }

    fn sample(&self, target: i32) -> QuantizedSample {
        let Self {
            phase,
            source_start,
            source_extent,
            destination_start,
            destination_extent,
            extent,
            image_extent,
            horizontal,
            ..
        } = *self;
        let (wraps, close_downscale) = match phase {
            ImagePatchPhase::Tile {
                close_downscale,
                wrap_x,
                wrap_y,
            } => (if horizontal { wrap_x } else { wrap_y }, close_downscale),
            _ => (false, false),
        };
        let (first, last) = self.texels();
        let forward_scale = destination_extent / source_extent;
        let inverse_scale = 1.0_f32 / forward_scale;
        let inverse_translate = source_start - destination_start * inverse_scale;
        let reciprocal_is_direct =
            inverse_scale.to_bits() == (source_extent / destination_extent).to_bits();
        let (raw, fraction) = match phase {
            ImagePatchPhase::Replaced => {
                let fixed = replaced_sample_fixed(
                    source_start,
                    source_extent,
                    destination_start,
                    destination_extent,
                    target,
                    horizontal,
                );
                ((fixed >> 32) as i32, ((fixed >> 28) & 0xf) as f32 / 16.0)
            }
            ImagePatchPhase::Tile { .. } | ImagePatchPhase::Device => {
                let source = if phase == ImagePatchPhase::Device {
                    let device_bias = if reciprocal_is_direct {
                        0.0
                    } else {
                        1.0 / 65536.0
                    };
                    let device = destination_start + target as f32 + 0.5 - device_bias;
                    device * inverse_scale + inverse_translate - 0.5
                } else {
                    let endpoint_phase = if close_downscale
                        && source_extent > destination_extent
                        && !reciprocal_is_direct
                        && extent > 1
                    {
                        (extent - 1 - target) as f32 / (extent - 1) as f32 / 16.0
                    } else {
                        0.0
                    };
                    source_start + (target as f32 + 0.5) * source_extent / extent as f32 - 0.5
                        + endpoint_phase
                };
                let raw = source.floor() as i32;
                (raw, ((source - raw as f32) * 16.0).floor() / 16.0)
            }
        };
        let texel = |raw: i32| {
            if wraps {
                raw.rem_euclid(image_extent) as usize
            } else {
                raw.clamp(first, last) as usize
            }
        };
        QuantizedSample {
            low: texel(raw),
            high: texel(raw.saturating_add(1)),
            fraction,
        }
    }
}

/// The part in `window` of a strict source patch resized with Chromium's
/// four-bit bilinear phase. `window` counts from the patch's own corner.
pub(super) fn quantized_patch_part(
    image: &Image,
    source: Rect,
    destination: Rect,
    (width, height): (i32, i32),
    phase: ImagePatchPhase,
    window: IRect,
) -> Result<Image, String> {
    if width <= 0 || height <= 0 || source.width() <= 0.0 || source.height() <= 0.0 {
        return Err("invalid image patch dimensions".to_string());
    }
    check_size(window.width(), window.height())?;
    // Nine-slice border patches follow the canvas-device conversion path.
    // Reading those pixels in the encoded profile applies the profile twice
    // when the patch is drawn back to the sRGB surface. Replaced/background
    // resources retain their source profile through their dedicated paths.
    let color_space = if phase == ImagePatchPhase::Device {
        None
    } else {
        image.color_space()
    };
    let horizontal = QuantizedAxis {
        phase,
        source_start: source.left,
        source_end: source.right,
        source_extent: source.width(),
        destination_start: destination.left,
        destination_extent: destination.width(),
        extent: width,
        image_extent: image.width(),
        horizontal: true,
    };
    let vertical = QuantizedAxis {
        phase,
        source_start: source.top,
        source_end: source.bottom,
        source_extent: source.height(),
        destination_start: destination.top,
        destination_extent: destination.height(),
        extent: height,
        image_extent: image.height(),
        horizontal: false,
    };
    if [&horizontal, &vertical].iter().any(|axis| {
        let (first, last) = axis.texels();
        first > last
    }) {
        return Err("the image patch shows no texel".to_string());
    }
    let columns: Vec<_> = (window.left..window.right)
        .map(|x| horizontal.sample(x))
        .collect();
    let rows: Vec<_> = (window.top..window.bottom)
        .map(|y| vertical.sample(y))
        .collect();
    let span = |samples: &[QuantizedSample]| {
        let texels = || samples.iter().flat_map(|sample| [sample.low, sample.high]);
        (
            texels().min().unwrap_or_default(),
            texels().max().unwrap_or_default(),
        )
    };
    let texels = Texels::read_part(image, color_space.clone(), span(&columns), span(&rows))?;
    let mut target = PatchPixels::new(columns.len(), rows.len())?;
    for (y, pixels) in rows.iter().zip(target.rows()) {
        for (x, pixel) in columns.iter().zip(pixels.chunks_exact_mut(4)) {
            let corners = [
                texels.at(x.low, y.low),
                texels.at(x.high, y.low),
                texels.at(x.low, y.high),
                texels.at(x.high, y.high),
            ];
            for (channel, target) in pixel.iter_mut().enumerate() {
                *target = if phase == ImagePatchPhase::Replaced {
                    let [top_low, top_high, bottom_low, bottom_high] =
                        corners.map(|texel| u32::from(texel[channel]));
                    let wx = (x.fraction * 16.0) as u32;
                    let wy = (y.fraction * 16.0) as u32;
                    ((top_low * (16 - wx) * (16 - wy)
                        + top_high * wx * (16 - wy)
                        + bottom_low * (16 - wx) * wy
                        + bottom_high * wx * wy)
                        >> 8) as u8
                } else {
                    let [top_low, top_high, bottom_low, bottom_high] =
                        corners.map(|texel| f32::from(texel[channel]));
                    let top = top_low * (1.0 - x.fraction) + top_high * x.fraction;
                    let bottom = bottom_low * (1.0 - x.fraction) + bottom_high * x.fraction;
                    (top * (1.0 - y.fraction) + bottom * y.fraction).round() as u8
                };
            }
        }
    }
    target.into_image(color_space)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: i32, height: i32) -> Image {
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|at| [at as u8, (at / 7) as u8, (at * 3) as u8, 255])
            .collect();
        skia_safe::images::raster_from_data(
            &ImageInfo::new_n32_premul((width, height), None),
            Data::new_copy(&pixels),
            width as usize * 4,
        )
        .expect("image")
    }

    fn bytes(image: &Image) -> Vec<u8> {
        image
            .peek_pixels()
            .and_then(|pixels| pixels.bytes().map(<[u8]>::to_vec))
            .expect("pixels")
    }

    #[test]
    fn a_part_of_a_patch_has_the_pixels_of_the_whole_one() {
        let image = gradient(23, 17);
        let source = Rect::from_wh(23.0, 17.0);
        for scale in [1.0, 1.25, 1.5] {
            let destination = Rect::from_xywh(3.0, 5.4, 300.0, 281.0);
            for (full_precision, clip) in [
                (false, None),
                (true, None),
                (false, Some(Rect::new(10.3, 11.0, 290.6, 270.0))),
            ] {
                let rules = PatchRules::replaced(scale, full_precision, clip);
                let (whole, _, _) =
                    whole_physical_patch(&image, source, destination, &rules).expect("whole");
                let part = IRect::from_ltrb(101, 90, 164, 133);
                let mut device = IRect::default();
                let placed =
                    visible_physical_patch(&image, source, destination, &rules, |covered| {
                        device = covered;
                        Some(part.with_offset((covered.left, covered.top)))
                    })
                    .expect("part")
                    .expect("visible part");
                assert_eq!(placed.origin, (part.left, part.top));
                assert_eq!(placed.size, (whole.width(), whole.height()));
                assert_eq!(device.width(), whole.width());
                let whole = bytes(&whole);
                let row = device.width() as usize * 4;
                let expected: Vec<u8> = (part.top..part.bottom)
                    .flat_map(|y| {
                        let start = y as usize * row + part.left as usize * 4;
                        whole[start..start + part.width() as usize * 4].to_vec()
                    })
                    .collect();
                assert!(bytes(&placed.image) == expected, "{scale} {full_precision}");
            }
        }
    }

    #[test]
    fn a_patch_is_made_once_and_the_kept_ones_stay_within_their_budget() {
        let image = gradient(4, 4);
        let source = Rect::from_wh(4.0, 4.0);
        let rules = PatchRules::replaced(1.5, false, None);
        // 1,536 by 1,536 pixels, 9 MB each.
        let make = |left: i32| {
            let destination = Rect::from_xywh(left as f32 * 2.0, 0.0, 1_024.0, 1_024.0);
            visible_physical_patch(&image, source, destination, &rules, Some)
                .expect("patch")
                .expect("visible")
                .image
                .unique_id()
        };
        let first = make(0);
        assert_eq!(first, make(0));
        for left in 1..40 {
            begin_paint();
            make(left);
            assert!(kept_patch_bytes() <= PATCH_BUDGET);
        }
        assert!(kept_patch_bytes() > PATCH_BUDGET / 2);
        assert_ne!(first, make(0));
    }

    #[test]
    fn a_patch_of_one_pixel_counts_with_what_holds_it() {
        let image = gradient(4, 4);
        let rules = PatchRules::replaced(1.0, false, None);
        for left in 0..100 {
            let place = Rect::from_xywh(left as f32, 0.0, 1.0, 1.0);
            visible_physical_patch(&image, Rect::from_wh(4.0, 4.0), place, &rules, Some)
                .expect("patch");
        }
        assert_eq!(kept_patch_bytes(), 100 * (PATCH_OVERHEAD + 4));
    }

    #[test]
    fn a_patch_has_a_largest_size() {
        let side = 1 << 13;
        assert_eq!(i64::from(side) * i64::from(2 * side), PATCH_PIXELS);
        assert!(check_size(side, 2 * side).is_ok());
        assert!(check_size(side, 2 * side + 1).is_err());
        assert!(check_size(i32::MAX, i32::MAX).is_err());
        assert!(check_size(0, 1).is_err());
    }
}
