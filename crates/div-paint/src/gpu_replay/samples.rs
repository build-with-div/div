//! Resolve ambiguous sample positions using the processor's fill and texel
//! rules. Replay just the narrow bands that can disagree. No GPU readback.
use super::*;
use crate::{damage::samples::Samples, render::create_raster_surface};
use skia_safe::{FilterMode, Rect, RoundOut};

mod projected;

fn physical(r: Rect, scale: f32) -> Rect {
    Rect::from_ltrb(
        r.left * scale,
        r.top * scale,
        r.right * scale,
        r.bottom * scale,
    )
}

fn through_center(x: f32) -> bool {
    (x.rem_euclid(1.) - 0.5).abs() < 0.0001
}

fn bands(area: Samples, scale: f32, mut add: impl FnMut(IRect)) {
    let (r, grid) = match area {
        Samples::ProjectedText(_) => return,
        Samples::Join(bounds) => {
            add(physical(bounds, scale).round_out());
            return;
        }
        Samples::Pole(p) => {
            let (x, y) = (p.x * scale, p.y * scale);
            // A sweep's angle is ill-conditioned at the pole. Rounding in
            // the shader can put the same sample in another quadrant.
            if through_center(x) || through_center(y) {
                let (x, y) = (x.floor() as i32, y.floor() as i32);
                add(IRect::from_ltrb(
                    x.saturating_sub(1),
                    y.saturating_sub(1),
                    x.saturating_add(2),
                    y.saturating_add(2),
                ));
            }
            return;
        }
        Samples::Mask(bounds) => (physical(bounds, scale), None),
        Samples::Texels(bounds, w, h) => (physical(bounds, scale), Some((w, h))),
    };
    if !r.is_finite() || r.is_empty() {
        return;
    }
    let outer: IRect = r.round_out();
    let mut edge = |vertical: bool, at: f32| {
        let a = (at - 1.).floor() as i32;
        let b = (at + 1.).ceil() as i32;
        add(if vertical {
            IRect::from_ltrb(a, outer.top, b, outer.bottom)
        } else {
            IRect::from_ltrb(outer.left, a, outer.right, b)
        });
    };
    if let Some((w, h)) = grid {
        // Limit work to magnified pixel art with sparse ties. An integer
        // texel pitch and origin can never split a sample at its centre.
        for (vertical, start, len, count) in
            [(true, r.left, r.width(), w), (false, r.top, r.height(), h)]
        {
            if !(2..=256).contains(&count) || len < 2. * count as f32 {
                continue;
            }
            let pitch = len / count as f32;
            let mut ties = Vec::new();
            for i in 1..count {
                let position = start + i as f32 * pitch;
                if through_center(position) {
                    ties.push(position);
                }
            }
            if ties.len() <= 8 {
                for at in ties {
                    edge(vertical, at);
                }
            }
        }
    } else {
        // Exclusion combines two aliased clips. Each layer's rounding can
        // move the first or last covered row or column by one pixel.
        edge(true, r.left);
        edge(true, r.right);
        edge(false, r.top);
        edge(false, r.bottom);
    }
}

pub(super) fn resolve(
    recording: &RecordedPicture,
    target: &mut Surface,
    scale: f32,
    clip: IRect,
) -> Result<(), String> {
    let chunks = &recording.chunks;
    if chunks.samples.is_empty() || chunks.clip_sensitive || !chunks.backdrops.is_empty() {
        return Ok(());
    }
    let mut parts = Vec::new();
    let mut projected = projected::Runs::default();
    for &area in &chunks.samples {
        if let Samples::ProjectedText(bounds) = area {
            projected.add(physical(bounds, scale), target);
            continue;
        }
        bands(area, scale, |rect| {
            if let Some(part) = IRect::intersect(&rect, &clip) {
                parts.push(part);
            }
        });
    }
    for part in parts {
        // Align to Skia's dither grid. Use the whole recording under the
        // strip's clip so overlapping ink stays in the original order.
        let (left, top) = (part.left & !7, part.top & !7);
        let mut patch = create_raster_surface(
            part.right - left,
            part.bottom - top,
            recording.raster_configuration,
            recording.lcd_surface,
        )
        .ok_or("sample strip allocation failed")?;
        let canvas = patch.canvas();
        canvas.clear(Color::WHITE);
        canvas.translate((-(left as f32), -(top as f32)));
        canvas.scale((scale, scale));
        canvas.draw_picture(&recording.content_picture, None, None);
        let canvas = target.canvas();
        let saved = canvas.save();
        canvas.clip_irect(part, ClipOp::Intersect);
        patch.draw(canvas, (left as f32, top as f32), FilterMode::Nearest, None);
        canvas.restore_to_count(saved);
    }
    projected.resolve(recording, target, scale, clip)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integral_texels_need_no_work_and_fractional_ties_are_local() {
        let r = Rect::from_xywh(0., 0., 100., 70.);
        let mut parts = Vec::new();
        bands(Samples::Texels(r, 10, 7), 1., |p| parts.push(p));
        assert!(parts.is_empty());
        bands(Samples::Texels(r, 10, 6), 1.5, |p| parts.push(p));
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.height() == 3 && p.width() == 150));
        assert!(parts[1].top <= 52 && parts[1].bottom > 52);
        parts.clear();
        bands(Samples::Mask(r), 1.5, |p| parts.push(p));
        assert_eq!(parts.len(), 4);
        assert!(parts.iter().all(|p| p.height() <= 3 || p.width() <= 3));
    }
}
