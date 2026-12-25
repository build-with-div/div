//! How far a rect clip changes Skia's anti-aliased pixels inside it. Partial
//! raster and scroll shifts copy or redraw pixels under clips that a full
//! raster doesn't have, so they are exact only where a clip changes nothing.

use skia_safe::{
    surfaces, BlurStyle, Color, ColorSpace, IRect, ImageInfo, MaskFilter, Paint, RRect, Rect,
};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn float(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * (self.below(10_000) as f32 / 10_000.0)
    }
}

fn raster(clip: Option<IRect>, draw: &dyn Fn(&skia_safe::Canvas)) -> Vec<u8> {
    let info = ImageInfo::new_n32_premul((300, 300), Some(ColorSpace::new_srgb()));
    let mut surface = surfaces::raster(&info, None, None).unwrap();
    let canvas = surface.canvas();
    canvas.clear(Color::WHITE);
    if let Some(clip) = clip {
        canvas.clip_irect(clip, skia_safe::ClipOp::Intersect);
    }
    draw(canvas);
    let mut pixels = vec![0u8; 300 * 300 * 4];
    assert!(surface.read_pixels(&info, &mut pixels, 300 * 4, (0, 0)));
    pixels
}

#[test]
fn where_a_rect_clip_changes_anti_aliased_pixels() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let (mut cut, mut cut_differ, mut contained_differ, mut cases) = (0, 0, 0, 0);
    let mut rows = std::collections::BTreeMap::<i64, usize>::new();
    let mut solid_changed = 0;
    let (mut interior_cases, mut interior_differ) = (0, 0);
    let mut kinds = std::collections::BTreeMap::<(u64, bool), (usize, usize)>::new();
    for _ in 0..3000 {
        let integral = random.below(2) == 0;
        let mut at = |low: f32, high: f32| {
            let value = random.float(low, high);
            if integral {
                value.round()
            } else {
                value
            }
        };
        let (left, top) = (at(10.0, 150.0), at(10.0, 150.0));
        let (width, height) = (at(8.0, 140.0), at(8.0, 140.0));
        let rect = Rect::from_xywh(left, top, width, height);
        let radius = random.float(0.0, width.min(height) / 2.0);
        let kind = random.below(8);
        let color = Color::from_argb(255, random.below(200) as u8, 40, 90);
        let sigma = random.float(0.5, 4.0);
        let random_width = random.float(0.0, 3.0);
        let draw = move |canvas: &skia_safe::Canvas| {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_color(color);
            let outer = RRect::new_rect_xy(rect, radius, radius);
            match kind {
                0 => {
                    canvas.draw_rrect(outer, &paint);
                }
                1 => {
                    let inner = RRect::new_rect_xy(
                        rect.with_inset((1.0, 1.0)),
                        (radius - 1.0).max(0.0),
                        (radius - 1.0).max(0.0),
                    );
                    canvas.draw_drrect(outer, inner, &paint);
                }
                2 => {
                    canvas.draw_oval(rect, &paint);
                }
                4 => {
                    canvas.draw_rect(rect, &paint);
                }
                5 => {
                    paint.set_stroke_width(random_width);
                    canvas.draw_line((rect.left, rect.top), (rect.right, rect.bottom), &paint);
                }
                6 => {
                    paint.set_style(skia_safe::PaintStyle::Stroke);
                    paint.set_stroke_width(random_width);
                    canvas.draw_rect(rect, &paint);
                }
                7 => {
                    paint.set_anti_alias(false);
                    canvas.draw_rrect(outer, &paint);
                }
                _ => {
                    paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, sigma, false));
                    canvas.draw_rrect(outer, &paint);
                }
            }
        };
        let whole = raster(None, &draw);
        // Where nothing but the shape's solid inside, or its hole, lies.
        let inside = match kind {
            0 | 7 => Some(rect.with_inset((radius + 2.0, radius + 2.0))),
            1 => Some(rect.with_inset((radius + 2.0, radius + 2.0))),
            _ => None,
        }
        .filter(|inside| inside.width() >= 2.0 && inside.height() >= 2.0)
        .map(|inside| {
            IRect::from_ltrb(
                inside.left.ceil() as i32,
                inside.top.ceil() as i32,
                inside.right.floor() as i32,
                inside.bottom.floor() as i32,
            )
        })
        .filter(|inside| inside.width() >= 1 && inside.height() >= 1);
        for attempt in 0..6 {
            let x = random.below(280) as i32;
            let y = random.below(280) as i32;
            let mut clip = IRect::from_xywh(
                x,
                y,
                1 + random.below((300 - x) as u64) as i32,
                1 + random.below((300 - y) as u64) as i32,
            );
            let interior = attempt >= 4;
            if interior {
                let Some(inside) = inside else { continue };
                let x = inside.left + random.below(inside.width() as u64) as i32;
                let y = inside.top + random.below(inside.height() as u64) as i32;
                clip = IRect::from_ltrb(
                    x,
                    y,
                    x + 1 + random.below((inside.right - x) as u64) as i32,
                    y + 1 + random.below((inside.bottom - y) as u64) as i32,
                );
                interior_cases += 1;
            }
            let clipped = raster(Some(clip), &draw);
            let mut differ = false;
            for row in clip.top..clip.bottom {
                for column in clip.left..clip.right {
                    let at = (row * 300 + column) as usize * 4;
                    if whole[at..at + 4] != clipped[at..at + 4] {
                        differ = true;
                        let solid = |pixel: &[u8]| {
                            pixel == [255, 255, 255, 255]
                                || pixel[..3] == [color.b(), color.g(), color.r()]
                        };
                        if solid(&whole[at..at + 4]) || solid(&clipped[at..at + 4]) {
                            solid_changed += 1;
                        }
                        // Rows from the clip's nearest horizontal edge.
                        let distance = (row - clip.top).min(clip.bottom - 1 - row) as i64;
                        *rows.entry(distance.min(20)).or_default() += 1;
                    }
                }
            }
            cases += 1;
            if interior {
                interior_differ += usize::from(differ);
                continue;
            }
            let reach = if kind == 3 { 3.0 * sigma + 1.0 } else { 1.0 };
            let outset = rect.with_outset((reach, reach));
            let bounds = IRect::from_ltrb(
                outset.left.floor() as i32,
                outset.top.floor() as i32,
                outset.right.ceil() as i32,
                outset.bottom.ceil() as i32,
            );
            let contains = clip.left <= bounds.left
                && clip.top <= bounds.top
                && bounds.right <= clip.right
                && bounds.bottom <= clip.bottom;
            if contains {
                contained_differ += usize::from(differ);
            } else {
                cut += 1;
                cut_differ += usize::from(differ);
                let entry = kinds.entry((kind, integral)).or_default();
                entry.0 += 1;
                entry.1 += usize::from(differ);
            }
        }
    }
    eprintln!(
        "{cases} cases: {cut} clips cut the shape, {cut_differ} of them changed pixels; {contained_differ} containing clips changed pixels; differing pixels by rows from the clip's horizontal edge: {rows:?}"
    );
    eprintln!("cut / changed by (kind, integral): {kinds:?}; changed pixels that one raster left solid: {solid_changed}");
    eprintln!(
        "{interior_cases} clips inside a solid inside or a hole, {interior_differ} changed pixels"
    );
    assert_eq!(contained_differ, 0);
    assert_eq!(interior_differ, 0);
}
