use super::*;
fn old_quantized(
    image: &Image,
    source: Rect,
    destination: Rect,
    width: i32,
    height: i32,
    phase: ImagePatchPhase,
) -> Result<Image, String> {
    if width <= 0 || height <= 0 || source.width() <= 0.0 || source.height() <= 0.0 {
        return Err("invalid image patch dimensions".to_string());
    }
    let image_width = image.width();
    let image_height = image.height();
    // Nine-slice border patches follow the canvas-device conversion path.
    // Reading those pixels in the encoded profile applies the profile twice
    // when the patch is drawn back to the sRGB surface. Replaced/background
    // resources retain their source profile through their dedicated paths.
    let patch_color_space = if phase == ImagePatchPhase::Device {
        None
    } else {
        image.color_space()
    };
    let source_info =
        ImageInfo::new_n32_premul((image_width, image_height), patch_color_space.clone());
    let source_row_bytes = image_width as usize * 4;
    let mut source_pixels = vec![0_u8; source_row_bytes * image_height as usize];
    if !image.read_pixels(
        &source_info,
        &mut source_pixels,
        source_row_bytes,
        (0, 0),
        CachingHint::Allow,
    ) {
        return Err("failed to read image patch".to_string());
    }

    let min_x = source.left.floor().max(0.0) as i32;
    let max_x = (source.right.ceil() as i32 - 1).min(image_width - 1);
    let min_y = source.top.floor().max(0.0) as i32;
    let max_y = (source.bottom.ceil() as i32 - 1).min(image_height - 1);
    let target_info = ImageInfo::new_n32_premul((width, height), patch_color_space);
    let target_row_bytes = width as usize * 4;
    let mut target_pixels = vec![0_u8; target_row_bytes * height as usize];
    let forward_scale_y = destination.height() / source.height();
    let forward_scale_x = destination.width() / source.width();
    let inverse_scale_y = 1.0_f32 / forward_scale_y;
    let inverse_scale_x = 1.0_f32 / forward_scale_x;
    let inverse_translate_y = source.top - destination.top * inverse_scale_y;
    let inverse_translate_x = source.left - destination.left * inverse_scale_x;
    let direct_inverse_y = source.height() / destination.height();
    let direct_inverse_x = source.width() / destination.width();
    let device_bias_y = if inverse_scale_y.to_bits() == direct_inverse_y.to_bits() {
        0.0
    } else {
        1.0 / 65536.0
    };
    let device_bias_x = if inverse_scale_x.to_bits() == direct_inverse_x.to_bits() {
        0.0
    } else {
        1.0 / 65536.0
    };
    for target_y in 0..height {
        let endpoint_phase_y = if matches!(
            phase,
            ImagePatchPhase::Tile {
                close_downscale: true,
                ..
            }
        ) && source.height() > destination.height()
            && inverse_scale_y.to_bits() != direct_inverse_y.to_bits()
            && height > 1
        {
            (height - 1 - target_y) as f32 / (height - 1) as f32 / 16.0
        } else {
            0.0
        };
        let source_y = match phase {
            ImagePatchPhase::Tile { .. } => {
                source.top + (target_y as f32 + 0.5) * source.height() / height as f32 - 0.5
                    + endpoint_phase_y
            }
            ImagePatchPhase::Device => {
                let device_y = destination.top + target_y as f32 + 0.5 - device_bias_y;
                device_y * inverse_scale_y + inverse_translate_y - 0.5
            }
            ImagePatchPhase::Replaced => 0.0,
        };
        let replaced_fixed_y = (phase == ImagePatchPhase::Replaced).then(|| {
            replaced_sample_fixed(
                source.top,
                source.height(),
                destination.top,
                destination.height(),
                target_y,
                false,
            )
        });
        let raw_y0 = replaced_fixed_y
            .map(|fixed| (fixed >> 32) as i32)
            .unwrap_or_else(|| source_y.floor() as i32);
        let fy = replaced_fixed_y
            .map(|fixed| ((fixed >> 28) & 0xf) as f32 / 16.0)
            .unwrap_or_else(|| {
                let fraction_y = source_y - raw_y0 as f32;
                (fraction_y * 16.0).floor() / 16.0
            });
        let wrap_y = matches!(phase, ImagePatchPhase::Tile { wrap_y: true, .. });
        let y0 = if wrap_y {
            raw_y0.rem_euclid(image_height) as usize
        } else {
            raw_y0.clamp(min_y, max_y) as usize
        };
        let y1 = if wrap_y {
            (raw_y0 + 1).rem_euclid(image_height) as usize
        } else {
            (raw_y0 + 1).clamp(min_y, max_y) as usize
        };
        for target_x in 0..width {
            let endpoint_phase_x = if matches!(
                phase,
                ImagePatchPhase::Tile {
                    close_downscale: true,
                    ..
                }
            ) && source.width() > destination.width()
                && inverse_scale_x.to_bits() != direct_inverse_x.to_bits()
                && width > 1
            {
                (width - 1 - target_x) as f32 / (width - 1) as f32 / 16.0
            } else {
                0.0
            };
            let source_x = match phase {
                ImagePatchPhase::Tile { .. } => {
                    source.left + (target_x as f32 + 0.5) * source.width() / width as f32 - 0.5
                        + endpoint_phase_x
                }
                ImagePatchPhase::Device => {
                    let device_x = destination.left + target_x as f32 + 0.5 - device_bias_x;
                    device_x * inverse_scale_x + inverse_translate_x - 0.5
                }
                ImagePatchPhase::Replaced => 0.0,
            };
            let replaced_fixed_x = (phase == ImagePatchPhase::Replaced).then(|| {
                replaced_sample_fixed(
                    source.left,
                    source.width(),
                    destination.left,
                    destination.width(),
                    target_x,
                    true,
                )
            });
            let raw_x0 = replaced_fixed_x
                .map(|fixed| (fixed >> 32) as i32)
                .unwrap_or_else(|| source_x.floor() as i32);
            let fx = replaced_fixed_x
                .map(|fixed| ((fixed >> 28) & 0xf) as f32 / 16.0)
                .unwrap_or_else(|| {
                    let fraction_x = source_x - raw_x0 as f32;
                    (fraction_x * 16.0).floor() / 16.0
                });
            let wrap_x = matches!(phase, ImagePatchPhase::Tile { wrap_x: true, .. });
            let x0 = if wrap_x {
                raw_x0.rem_euclid(image_width) as usize
            } else {
                raw_x0.clamp(min_x, max_x) as usize
            };
            let x1 = if wrap_x {
                (raw_x0 + 1).rem_euclid(image_width) as usize
            } else {
                (raw_x0 + 1).clamp(min_x, max_x) as usize
            };
            for channel in 0..4 {
                let at = |x: usize, y: usize| {
                    source_pixels[y * source_row_bytes + x * 4 + channel] as f32
                };
                let value = if phase == ImagePatchPhase::Replaced {
                    let wx = (fx * 16.0) as u32;
                    let wy = (fy * 16.0) as u32;
                    let at_u32 = |x: usize, y: usize| at(x, y) as u32;
                    ((at_u32(x0, y0) * (16 - wx) * (16 - wy)
                        + at_u32(x1, y0) * wx * (16 - wy)
                        + at_u32(x0, y1) * (16 - wx) * wy
                        + at_u32(x1, y1) * wx * wy)
                        >> 8) as u8
                } else {
                    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                    (top * (1.0 - fy) + bottom * fy).round() as u8
                };
                target_pixels
                    [target_y as usize * target_row_bytes + target_x as usize * 4 + channel] =
                    value;
            }
        }
    }

    skia_safe::images::raster_from_data(
        &target_info,
        Data::new_copy(&target_pixels),
        target_row_bytes,
    )
    .ok_or_else(|| "failed to retain image patch pixels".to_string())
}

#[allow(clippy::too_many_arguments)]
fn old_physical(
    image: &Image,
    source: Rect,
    destination: Rect,
    device_scale: f32,
    wrap_x: bool,
    wrap_y: bool,
    rebase_repeat_x_across_raster_tiles: bool,
    rebase_repeat_y_across_raster_tiles: bool,
    coverage_repeats_x: bool,
    coverage_repeats_y: bool,
    repeat_origin: Option<(f32, f32)>,
    replaced: bool,
    _replaced_mip_decoded: bool,
    full_precision_sampling: bool,
    close_exact_phase_to_predecessor: bool,
    optimize_single_tile: bool,
    floor_color_coverage: bool,
    coverage_bounds: Option<Rect>,
    convert_before_coverage: bool,
) -> Result<(Image, Rect, Option<(Rect, Rect)>), String> {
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
        if optimize_single_tile && !replaced && !coverage_repeats_x && !coverage_repeats_y {
            coverage_bounds
                .and_then(|clip| blink_single_tile_subset(source, destination, clip))
                .map_or(
                    (source, destination, coverage_bounds, false),
                    |(subset, snapped)| (subset, snapped, Some(snapped), true),
                )
        } else {
            (source, destination, coverage_bounds, false)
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
    let physical_repeat_origin = repeat_origin.map(|(x, y)| (x * device_scale, y * device_scale));
    let (coverage_left, coverage_right) = physical_image_axis_coverage_bounds(
        physical_destination.left,
        physical_destination.right,
        physical_coverage_bounds.map(|bounds| (bounds.left, bounds.right)),
        coverage_repeats_x,
    );
    let (coverage_top, coverage_bottom) = physical_image_axis_coverage_bounds(
        physical_destination.top,
        physical_destination.bottom,
        physical_coverage_bounds.map(|bounds| (bounds.top, bounds.bottom)),
        coverage_repeats_y,
    );
    let repeats = coverage_repeats_x || coverage_repeats_y;
    let downscaled_x = physical_destination.width() + 1.0e-5 < source.width();
    let downscaled_y = physical_destination.height() + 1.0e-5 < source.height();
    let legacy_packed_coverage_x =
        (replaced && !full_precision_sampling) || coverage_repeats_x || downscaled_x;
    let legacy_packed_coverage_y =
        (replaced && !full_precision_sampling) || coverage_repeats_y || downscaled_y;
    let legacy_packed_coverage = legacy_packed_coverage_x || legacy_packed_coverage_y;
    let physical_left = physical_destination.left.floor() as i32;
    let physical_top = physical_destination.top.floor() as i32;
    let physical_right = physical_destination.right.ceil() as i32;
    let physical_bottom = physical_destination.bottom.ceil() as i32;
    let width = physical_right - physical_left;
    let height = physical_bottom - physical_top;
    if width <= 0 || height <= 0 {
        return Err("empty physical image patch".to_string());
    }

    let image_width = image.width();
    let image_height = image.height();
    // Physical patches are already-resolved destination texels. Convert
    // color-managed replaced resources to the destination sRGB space before
    // folding fractional edge coverage into their premultiplied channels.
    // Applying the ICC transform after premultiplication loses low non-zero
    // channels at half-covered edges, while opaque interior pixels happen to
    // survive and conceal the ordering error.
    let color_managed_replaced = replaced && image.color_space().is_some();
    let source_color_space = if color_managed_replaced && convert_before_coverage {
        Some(ColorSpace::new_srgb())
    } else if replaced {
        image.color_space()
    } else {
        None
    };
    let patch_color_space = source_color_space.clone();
    let source_info = ImageInfo::new_n32_premul((image_width, image_height), source_color_space);
    let source_row_bytes = image_width as usize * 4;
    let mut source_pixels = vec![0_u8; source_row_bytes * image_height as usize];
    if !image.read_pixels(
        &source_info,
        &mut source_pixels,
        source_row_bytes,
        (0, 0),
        CachingHint::Allow,
    ) {
        return Err("failed to read physical image patch".to_string());
    }

    // A clipped replaced image uses strict source-rectangle sampling. Without
    // shrinking the clamp domain together with the destination clip, the
    // bilinear footprint can read the first texel outside the visible part of
    // the object (most visibly where a clipped JPEG color quadrant begins).
    // Work in physical destination space so the source domain and the packed
    // coverage below consume the identical resolved clip.
    let strict_source_domain = (replaced && physical_coverage_bounds.is_some()).then(|| {
        let bounds = physical_coverage_bounds.expect("checked above");
        let visible_left = bounds.left.max(physical_destination.left);
        let visible_top = bounds.top.max(physical_destination.top);
        let visible_right = bounds.right.min(physical_destination.right);
        let visible_bottom = bounds.bottom.min(physical_destination.bottom);
        Rect::from_ltrb(
            sampling_source.left
                + (visible_left - physical_destination.left) / physical_destination.width()
                    * sampling_source.width(),
            sampling_source.top
                + (visible_top - physical_destination.top) / physical_destination.height()
                    * sampling_source.height(),
            sampling_source.left
                + (visible_right - physical_destination.left) / physical_destination.width()
                    * sampling_source.width(),
            sampling_source.top
                + (visible_bottom - physical_destination.top) / physical_destination.height()
                    * sampling_source.height(),
        )
    });
    // Blink draws a single background tile with DrawImage and its default
    // kClampToSourceRect, so sampling stays inside the visible subset.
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
    let target_info = ImageInfo::new_n32_premul((width, height), patch_color_space.clone());
    let target_row_bytes = width as usize * 4;
    let mut target_pixels = vec![0_u8; target_row_bytes * height as usize];
    // Derive the mathematical sample phase in f64 before reducing it to
    // Ganesh's four fractional bits. Common exact ratios such as 60/53 can
    // fall just below a half in f32, changing a packed weight from 8 to 7.
    let inverse_scale_x =
        f64::from(sampling_source.width()) / f64::from(physical_destination.width());
    let inverse_scale_y =
        f64::from(sampling_source.height()) / f64::from(physical_destination.height());
    // An integral one-to-one image mapping is a texel copy. The predecessor
    // closure used by translated nine-slice/filter paths must not turn exact
    // source coordinates into a 15/16 bilinear blend in this case.
    let bit_preserving_x = !wrap_x
        && (physical_destination.width() - sampling_source.width()).abs() <= 1.0e-5
        && physical_destination.left.rem_euclid(1.0).abs() <= 1.0e-5
        && sampling_source.left.rem_euclid(1.0).abs() <= 1.0e-5;
    let bit_preserving_y = !wrap_y
        && (physical_destination.height() - sampling_source.height()).abs() <= 1.0e-5
        && physical_destination.top.rem_euclid(1.0).abs() <= 1.0e-5
        && sampling_source.top.rem_euclid(1.0).abs() <= 1.0e-5;
    let single_axis_background_repeat = !replaced && (coverage_repeats_x ^ coverage_repeats_y);
    // The caller draws this patch as an antialiased rect at the fractional
    // destination, so Skia applies the edge coverage. See
    // `replaced_image_patch_draws_as_skia_rect_fill`.
    let skia_rect_edges = replaced
        && replaced_image_patch_draws_as_skia_rect_fill(
            full_precision_sampling,
            sampling_coverage_bounds,
        );
    for target_y in 0..height {
        let device_y = f64::from(physical_top + target_y) + 0.5;
        let source_y = if full_precision_sampling && single_axis_background_repeat {
            full_precision_repeated_source_coordinate(
                sampling_source.top,
                sampling_source.height(),
                physical_repeat_origin.map_or(physical_destination.top, |(_, y)| y),
                physical_destination.height(),
                physical_top + target_y,
            )
        } else {
            f64::from(sampling_source.top)
                + (device_y - f64::from(physical_destination.top)) * inverse_scale_y
                - 0.5
        };
        let replaced_fixed_y = (replaced && !full_precision_sampling).then(|| {
            replaced_sample_fixed_at(
                sampling_source.top,
                sampling_source.height(),
                sampling_destination.top,
                sampling_destination.height(),
                device_scale,
                physical_top + target_y,
                false,
                false,
            )
        });
        // Skia blits a partly covered top or bottom row in shorter runs, so
        // the horizontal scanline restarts more often there.
        let replaced_partial_row = anti_fill_rect_partial_row(
            sampling_destination.top * device_scale,
            sampling_destination.bottom * device_scale,
            physical_top + target_y,
        );
        let fill_partial_row =
            anti_fill_rect_partial_row(coverage_top, coverage_bottom, physical_top + target_y);
        let repeated_fixed_y = wrap_y.then(|| {
            repeated_subrect_sample_fixed_at(
                min_y,
                max_y - min_y + 1,
                physical_repeat_origin.map_or(physical_destination.top, |(_, y)| y),
                physical_destination.height(),
                physical_top + target_y,
                rebase_repeat_y_across_raster_tiles,
                None,
            )
        });
        let closes_y_to_predecessor = close_exact_phase_to_predecessor
            && !bit_preserving_y
            && !replaced
            && !wrap_y
            && sampling_source.top.abs() <= f32::EPSILON
            && (source_y - source_y.round()).abs() <= 1.0e-9;
        let raw_y0 = if full_precision_sampling {
            source_y.floor() as i32
        } else {
            replaced_fixed_y
                .map(|fixed| (fixed >> 32) as i32)
                .or_else(|| repeated_fixed_y.map(|(low, _, _)| low))
                .unwrap_or_else(|| source_y.floor() as i32 - i32::from(closes_y_to_predecessor))
        };
        let wy = replaced_fixed_y
            .map(|fixed| ((fixed >> 28) & 0xf) as u32)
            .or_else(|| repeated_fixed_y.map(|(_, _, weight)| weight))
            .unwrap_or_else(|| {
                if closes_y_to_predecessor {
                    15
                } else {
                    ((source_y - f64::from(raw_y0)) * 16.0)
                        .floor()
                        .clamp(0.0, 15.0) as u32
                }
            });
        let y0 = if full_precision_sampling && wrap_y {
            raw_y0.rem_euclid(image_height) as usize
        } else if full_precision_sampling {
            raw_y0.clamp(min_y, max_y) as usize
        } else if let Some((low, _, _)) = repeated_fixed_y {
            low as usize
        } else if wrap_y {
            raw_y0.rem_euclid(image_height) as usize
        } else {
            raw_y0.clamp(min_y, max_y) as usize
        };
        let y1 = if full_precision_sampling && wrap_y {
            (raw_y0 + 1).rem_euclid(image_height) as usize
        } else if full_precision_sampling {
            (raw_y0 + 1).clamp(min_y, max_y) as usize
        } else if let Some((_, high, _)) = repeated_fixed_y {
            high as usize
        } else if wrap_y {
            (raw_y0 + 1).rem_euclid(image_height) as usize
        } else {
            (raw_y0 + 1).clamp(min_y, max_y) as usize
        };

        for target_x in 0..width {
            let destination_x = physical_left + target_x;
            let destination_y = physical_top + target_y;
            let geometric_coverage = if single_tile_subset {
                // Blink keeps the sampled single-tile image opaque and lets
                // DrawImage's analytic destination edge apply coverage after
                // the shader. The caller replays this policy with the clip
                // returned below; baking coverage here changes integer
                // interpolation order at the leading and trailing pixels.
                255
            } else if skia_rect_edges {
                // Keep the full sample wherever Skia's rect fill touches.
                if skia_rect_axis_touches(destination_x, coverage_left, coverage_right)
                    && skia_rect_axis_touches(destination_y, coverage_top, coverage_bottom)
                {
                    255
                } else {
                    0
                }
            } else {
                combine_physical_axis_coverage(
                    physical_axis_coverage(
                        destination_x,
                        coverage_left,
                        coverage_right,
                        legacy_packed_coverage_x,
                    ),
                    physical_axis_coverage(
                        destination_y,
                        coverage_top,
                        coverage_bottom,
                        legacy_packed_coverage_y,
                    ),
                )
            };
            let device_x = f64::from(physical_left + target_x) + 0.5;
            let source_x = if full_precision_sampling && single_axis_background_repeat {
                full_precision_repeated_source_coordinate(
                    sampling_source.left,
                    sampling_source.width(),
                    physical_repeat_origin.map_or(physical_destination.left, |(x, _)| x),
                    physical_destination.width(),
                    physical_left + target_x,
                )
            } else {
                f64::from(sampling_source.left)
                    + (device_x - f64::from(physical_destination.left)) * inverse_scale_x
                    - 0.5
            };
            let replaced_fixed_x = (replaced && !full_precision_sampling).then(|| {
                replaced_sample_fixed_at(
                    sampling_source.left,
                    sampling_source.width(),
                    sampling_destination.left,
                    sampling_destination.width(),
                    device_scale,
                    physical_left + target_x,
                    true,
                    replaced_partial_row,
                )
            });
            let repeated_fixed_x = wrap_x.then(|| {
                // A clipped repeat fill advances each scanline from its span
                // start, which decides a half-texel tie by the rounding of
                // Skia's f32 inverse matrix.
                let scanline = (close_exact_phase_to_predecessor && coverage_bounds.is_some())
                    .then_some(LegacyRepeatScanline {
                        tile_start: repeat_origin.map_or(sampling_destination.left, |(x, _)| x),
                        tile_extent: sampling_destination.width(),
                        device_scale,
                        fill_start: coverage_left,
                        fill_end: coverage_right,
                        partial_row: fill_partial_row,
                    });
                repeated_subrect_sample_fixed_at(
                    min_x,
                    max_x - min_x + 1,
                    physical_repeat_origin.map_or(physical_destination.left, |(x, _)| x),
                    physical_destination.width(),
                    physical_left + target_x,
                    rebase_repeat_x_across_raster_tiles,
                    scanline,
                )
            });
            let closes_x_to_predecessor = close_exact_phase_to_predecessor
                && !bit_preserving_x
                && !replaced
                && !wrap_x
                && (source_x - source_x.round()).abs() <= 1.0e-9;
            let raw_x0 = if full_precision_sampling {
                source_x.floor() as i32
            } else {
                replaced_fixed_x
                    .map(|fixed| (fixed >> 32) as i32)
                    .or_else(|| repeated_fixed_x.map(|(low, _, _)| low))
                    .unwrap_or_else(|| source_x.floor() as i32 - i32::from(closes_x_to_predecessor))
            };
            let wx = replaced_fixed_x
                .map(|fixed| ((fixed >> 28) & 0xf) as u32)
                .or_else(|| repeated_fixed_x.map(|(_, _, weight)| weight))
                .unwrap_or_else(|| {
                    if closes_x_to_predecessor {
                        15
                    } else {
                        ((source_x - f64::from(raw_x0)) * 16.0)
                            .floor()
                            .clamp(0.0, 15.0) as u32
                    }
                });
            let x0 = if full_precision_sampling && wrap_x {
                raw_x0.rem_euclid(image_width) as usize
            } else if full_precision_sampling {
                raw_x0.clamp(min_x, max_x) as usize
            } else if let Some((low, _, _)) = repeated_fixed_x {
                low as usize
            } else if wrap_x {
                raw_x0.rem_euclid(image_width) as usize
            } else {
                raw_x0.clamp(min_x, max_x) as usize
            };
            let x1 = if full_precision_sampling && wrap_x {
                (raw_x0 + 1).rem_euclid(image_width) as usize
            } else if full_precision_sampling {
                (raw_x0 + 1).clamp(min_x, max_x) as usize
            } else if let Some((_, high, _)) = repeated_fixed_x {
                high as usize
            } else if wrap_x {
                (raw_x0 + 1).rem_euclid(image_width) as usize
            } else {
                (raw_x0 + 1).clamp(min_x, max_x) as usize
            };

            for channel in 0..4 {
                let at = |x: usize, y: usize| {
                    source_pixels[y * source_row_bytes + x * 4 + channel] as u32
                };
                let value = if full_precision_sampling {
                    // Eligible decoded-image paths retain the complete
                    // inverse-matrix phase through bilinear sampling. This is
                    // distinct from the four-bit phase used by packed palette,
                    // mip-backed, and adjusted-repeat draws.
                    let fx = (source_x - f64::from(raw_x0)).clamp(0.0, 1.0);
                    let fy = (source_y - f64::from(raw_y0)).clamp(0.0, 1.0);
                    let top = f64::from(at(x0, y0)) * (1.0 - fx) + f64::from(at(x1, y0)) * fx;
                    let bottom = f64::from(at(x0, y1)) * (1.0 - fx) + f64::from(at(x1, y1)) * fx;
                    let interpolated = top * (1.0 - fy) + bottom * fy;
                    let first_repeat_y = physical_repeat_origin.is_some_and(|(_, origin_y)| {
                        (f64::from(physical_destination.top) - f64::from(origin_y)).abs() <= 1.0e-9
                    });
                    let vertical_half_tie = !replaced
                        && !single_axis_background_repeat
                        && wrap_y
                        && first_repeat_y
                        && (interpolated.fract() - 0.5).abs() <= 1.0e-9
                        && (top - bottom).abs() > 1.0e-9;
                    if vertical_half_tie {
                        interpolated.floor() as u32
                    } else if replaced {
                        interpolated.round() as u32
                    } else {
                        let stable_interpolated = if (interpolated.fract() - 0.5).abs() <= 1.0e-9 {
                            interpolated.floor() + 0.5
                        } else {
                            interpolated
                        };
                        stable_interpolated.round_ties_even() as u32
                    }
                } else {
                    (at(x0, y0) * (16 - wx) * (16 - wy)
                        + at(x1, y0) * wx * (16 - wy)
                        + at(x0, y1) * (16 - wx) * wy
                        + at(x1, y1) * wx * wy)
                        >> 8
                };
                // Replaced images carry their outer analytic coverage in the
                // physical patch itself. Chromium's packed pipeline stores
                // color channels with nearest premultiplication while alpha
                // closes a non-empty fractional span upward. Replaying these
                // pixels without another AA contour avoids double coverage.
                let value = if skia_rect_edges {
                    if geometric_coverage == 0 {
                        0
                    } else {
                        value
                    }
                } else if (replaced || coverage_bounds.is_some()) && geometric_coverage < 255 {
                    if channel == 3 {
                        ((value * geometric_coverage + 255) >> 8).min(255)
                    } else if !replaced
                        && coverage_bounds.is_some()
                        && (physical_destination.width() - physical_destination.width().round())
                            .abs()
                            > 1.0e-5
                        && raw_x0 == 0
                        && wx >= 8
                    {
                        (value * geometric_coverage + 127) / 255
                    } else {
                        let rounding_bias = if floor_color_coverage {
                            // Transparent native resources are premultiplied
                            // into the analytic edge mask with truncation.
                            // Their alpha still closes a non-empty span above,
                            // so composition over the canvas reconstructs the
                            // browser's one-step-darker resource contour.
                            0
                        } else if full_precision_sampling {
                            // Full-phase sampling premultiplies after color
                            // interpolation and closes every non-empty
                            // eight-bit product upward. The packed path uses
                            // geometric coverage itself as the product bias.
                            255
                        } else if close_exact_phase_to_predecessor && repeats && (wrap_x || wrap_y)
                        {
                            // Opaque-border bleed avoidance carries repeated
                            // bitmap color through the legacy packed clip
                            // ramp. Its low half retains one extra half-span
                            // closure; its high half uses the packed coverage
                            // itself as the product bias.
                            opaque_border_repeated_color_coverage_bias(geometric_coverage)
                        } else {
                            physical_color_coverage_rounding_bias(
                                coverage_bounds.is_some(),
                                legacy_packed_coverage,
                                repeats && (wrap_x || wrap_y),
                                replaced,
                                geometric_coverage,
                                target_x,
                                target_y,
                                raw_x0,
                                (physical_destination.width()
                                    - physical_destination.width().round())
                                .abs()
                                    > 1.0e-5,
                            )
                        };
                        (value * geometric_coverage + rounding_bias) >> 8
                    }
                } else {
                    value
                };
                target_pixels
                    [target_y as usize * target_row_bytes + target_x as usize * 4 + channel] =
                    value as u8;
            }
        }
    }

    if color_managed_replaced && !skia_rect_edges {
        // Chromium converts a color-managed replaced image before applying a
        // one-axis edge mask, but converts the already-premultiplied sample at
        // the intersection of two analytic edges. Keep those two color-space
        // operations in separate image draws so neither pass is interpreted
        // in the other's color space.
        for target_y in 0..height {
            let vertical_coverage = physical_axis_coverage(
                physical_top + target_y,
                coverage_top,
                coverage_bottom,
                legacy_packed_coverage_y,
            );
            for target_x in 0..width {
                let horizontal_coverage = physical_axis_coverage(
                    physical_left + target_x,
                    coverage_left,
                    coverage_right,
                    legacy_packed_coverage_x,
                );
                let is_corner = horizontal_coverage != 0
                    && horizontal_coverage != 255
                    && vertical_coverage != 0
                    && vertical_coverage != 255;
                if is_corner != convert_before_coverage {
                    continue;
                }
                let pixel = target_y as usize * target_row_bytes + target_x as usize * 4;
                target_pixels[pixel..pixel + 4].fill(0);
            }
        }
    }

    let patch = skia_safe::images::raster_from_data(
        &target_info,
        Data::new_copy(&target_pixels),
        target_row_bytes,
    )
    .ok_or_else(|| "failed to retain physical image patch pixels".to_string())?;
    let aligned_destination = Rect::from_ltrb(
        physical_left as f32 / device_scale,
        physical_top as f32 / device_scale,
        physical_right as f32 / device_scale,
        physical_bottom as f32 / device_scale,
    );
    Ok((
        patch,
        aligned_destination,
        single_tile_subset.then_some((sampling_source, sampling_destination)),
    ))
}


fn bytes(image:&Image)->Vec<u8>{ let i=ImageInfo::new_n32_premul((image.width(),image.height()),image.color_space()); let mut p=vec![0u8;(image.width()*image.height()*4) as usize]; assert!(image.read_pixels(&i,&mut p,image.width() as usize*4,(0,0),CachingHint::Allow)); p}
#[test]
fn old_and_new_patches_agree(){
  let mut st=12345u64; let mut r=move |n:u64|{st^=st<<13;st^=st>>7;st^=st<<17;st%n};
  let mut some=0;
  for round in 0..60000 {
    let (iw,ih)=(1+r(20) as i32,1+r(20) as i32);
    let px:Vec<u8>=(0..iw*ih).flat_map(|_|{let a=if r(2)==0{255}else{r(256)}; [r(a+1) as u8,r(a+1) as u8,r(a+1) as u8,a as u8]}).collect();
    let cs= match r(3){0=>Some(ColorSpace::new_srgb()),1=>Some(ColorSpace::new_srgb_linear()),_=>None};
    let im=skia_safe::images::raster_from_data(&ImageInfo::new_n32_premul((iw,ih),cs),Data::new_copy(&px),iw as usize*4).unwrap();
    let scale=[1.0f32,1.25,1.5,2.0,1.1][r(5) as usize];
    let q=|v:u64,k:u64| (v as f32)/[1.0,2.0,4.0,10.0,64.0][k as usize];
    let k=r(5);
    let src=if r(3)==0{Rect::from_xywh(q(r(iw as u64),0),q(r(ih as u64),0),1.0+r(3) as f32*0.5,1.0+r(3) as f32*0.5)}else{Rect::from_wh(iw as f32,ih as f32)};
    let base=[0.0f32,0.0,260.0,1000.0][r(4) as usize];
    let dst=Rect::from_xywh(base+q(r(80),k),base+q(r(80),k),q(1+r(90),k),q(1+r(90),k));
    let b=|r:&mut dyn FnMut(u64)->u64| r(2)==0;
    let rep=r(4)==0; let replaced=r(3)==0;
    let (wx,wy)=if replaced{(false,false)}else{(b(&mut r),b(&mut r))};
    let _=rep;
    let cov=if r(2)==0{None}else{Some(Rect::from_xywh(base+q(r(80),k),base+q(r(80),k),q(1+r(90),k),q(1+r(90),k)))};
    let rules=PatchRules{device_scale:scale,wrap_x:wx,wrap_y:wy,rebase_repeat_x_across_raster_tiles:b(&mut r),rebase_repeat_y_across_raster_tiles:b(&mut r),coverage_repeats_x:!replaced&&(wx||b(&mut r)),coverage_repeats_y:!replaced&&(wy||b(&mut r)),repeat_origin:if r(2)==0{None}else{Some((dst.left-dst.width()*r(3) as f32,dst.top-dst.height()*r(3) as f32))},replaced,full_precision_sampling:b(&mut r),close_exact_phase_to_predecessor:b(&mut r),optimize_single_tile:b(&mut r),floor_color_coverage:r(5)==0,coverage_bounds:cov,convert_before_coverage:r(4)!=0};
    let old=std::panic::catch_unwind(||old_physical(&im,src,dst,scale,rules.wrap_x,rules.wrap_y,rules.rebase_repeat_x_across_raster_tiles,rules.rebase_repeat_y_across_raster_tiles,rules.coverage_repeats_x,rules.coverage_repeats_y,rules.repeat_origin,rules.replaced,false,rules.full_precision_sampling,rules.close_exact_phase_to_predecessor,rules.optimize_single_tile,rules.floor_color_coverage,rules.coverage_bounds,rules.convert_before_coverage));
    let new=patch::whole_physical_patch(&im,src,dst,&rules);
    match (old,new){
      (Ok(Ok(o)),Ok(n))=>{some+=1; assert_eq!((o.1,o.2),(n.1,n.2)); assert_eq!((o.0.width(),o.0.height()),(n.0.width(),n.0.height())); assert_eq!(o.0.color_space().is_some(),n.0.color_space().is_some()); assert!(bytes(&o.0)==bytes(&n.0),"round {round} {rules:?} {src:?} {dst:?}");}
      (Ok(Ok(_)),Err(e))=>panic!("new fails {e} round {round} {rules:?} {src:?} {dst:?}"),
      (Ok(Err(_)),Ok(_))=>panic!("only old fails"),
      _=>{}
    }
    let phase=match r(4){0=>ImagePatchPhase::Device,1=>ImagePatchPhase::Tile{close_downscale:b(&mut r),wrap_x:b(&mut r),wrap_y:b(&mut r)},_=>ImagePatchPhase::Replaced};
    let (w,h)=((dst.width().round() as i32).max(1),(dst.height().round() as i32).max(1));
    let old=std::panic::catch_unwind(||old_quantized(&im,src,dst,w,h,phase));
    match (old,quantized_image_patch(&im,src,dst,w,h,phase)){
      (Ok(Ok(o)),Ok(n))=>{some+=1; assert!(bytes(&o)==bytes(&n),"q round {round} {phase:?} {src:?} {dst:?}")}
      (Ok(Ok(_)),Err(e))=>panic!("q new fails {e} {phase:?} {src:?} {dst:?} {iw} {ih}"),
      _=>{}
    }
  }
  println!("compared {some}"); assert!(some>80000);
}
