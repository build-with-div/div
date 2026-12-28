//! The drop-down arrow of a `<select>` that renders as a drop-down box with
//! its native appearance.
//!
//! HTML §15.5.16 ("The select element") renders a `select` whose `multiple`
//! attribute is absent and whose display size is 1 as a drop-down box, and
//! gives a drop-down box a "drop-down button". HTML §15.5.1 ("Native
//! appearance") and CSS UI 4 §7.2 (`appearance`) leave that native look to the
//! user agent; CSS UI 4 §7.2.2 lets it keep such decorative parts while the
//! element has its native appearance. The specifications fix no geometry, so
//! every measure below comes from the pinned Chromium 147 recordings in
//! `tests/fidelity/fixtures/select-arrow-v1` (`chromium-linux.json` and
//! `chromium-windows.json`, 69 closed drop-down selects at device scales 1,
//! 1.25, 1.5 and 2).
//!
//! What those recordings show, on both platforms:
//!
//! - The arrow is an open chevron pointing down: a polyline from its top-left
//!   point to its apex and on to its top-right point, 8 by 4 CSS pixels, so
//!   its size follows the device scale.
//! - It is stroked 2 device pixels wide at every recorded scale, with butt
//!   ends and a mitred apex, anti-aliased.
//! - Its top-left point sits on whole device pixels: 11.5 CSS pixels left of
//!   the inside of the right border, floored, measured from the border box's
//!   right edge snapped to the device pixel grid.
//! - Vertically it is centred on the snapped border box: its top is the
//!   snapped top plus half the snapped height (floored) minus half the
//!   chevron's height (floored).
//! - It does not move with the box's fractional left edge or width beyond
//!   that snapping.

use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalSize};
use skia_safe::{paint, Canvas, Color4f, ColorSpace, Paint, PaintStyle, PathBuilder, Point};

/// The chevron's width in CSS pixels (select-arrow-v1: 8, 10, 12 and 16
/// device pixels at scales 1, 1.25, 1.5 and 2).
const CHEVRON_WIDTH: f64 = 8.0;

/// The chevron's height in CSS pixels, from its top points to its apex
/// (select-arrow-v1: 4, 5, 6 and 8 device pixels at the four scales).
const CHEVRON_HEIGHT: f64 = 4.0;

/// How far the chevron's top-right point is from the inside of the right
/// border, in CSS pixels, before the chevron's left edge is floored to a
/// device pixel (select-arrow-v1: the top-left point is 12, 15, 18 and 23
/// device pixels left of the inside of the right border at the four scales;
/// the cases `brw0-*`, `brw1-*`, `brw2.5-*` and `brw3-*` move it with the
/// border).
const END_GAP: f64 = 3.5;

/// The stroke width in device pixels. It does not scale: every recorded scale
/// up to 2 strokes the chevron 2 device pixels wide (select-arrow-v1).
const STROKE_WIDTH: f32 = 2.0;

/// The arrow's geometry in paint coordinates (device pixels): an open chevron
/// from `(left, top)` down to `(left + width / 2, top + height)` and up to
/// `(left + width, top)`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Chevron {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Chevron {
    /// The three points of the open polyline, left to right.
    fn points(self) -> [Point; 3] {
        let (left, top) = (self.left as f32, self.top as f32);
        let (width, height) = (self.width as f32, self.height as f32);
        [
            Point::new(left, top),
            Point::new(left + width / 2.0, top + height),
            Point::new(left + width, top),
        ]
    }
}

/// Where the arrow of a drop-down box goes, or `None` when the box cannot
/// hold it.
///
/// The border box edges are snapped to whole device pixels the way Blink
/// snaps a `LayoutUnit` (`LayoutUnit::round_i32`); the chevron is placed from
/// those (see the module documentation and the constants for the
/// measurements).
///
/// `None` when the zoom is not a positive finite number, when the box is
/// empty, or when the whole chevron (its top-left point, its right end and
/// its apex) does not fit inside the snapped border box. Chromium paints a
/// reshaped arrow in boxes that narrow (select-arrow-v1 `w10`, `w10-h19`,
/// `w10-x0.5`); that shape is not reproduced from this function's inputs.
/// In 4 CSS pixel wide boxes (`w4`) no arrow shows at all.
fn chevron(
    offset: PhysicalOffset,
    size: PhysicalSize,
    border_right: LayoutUnit,
    zoom: f64,
) -> Option<Chevron> {
    if !zoom.is_finite() || zoom <= 0.0 || size.is_empty() {
        return None;
    }
    // Saturating sums; the snapped edges are whole device pixels.
    let left_edge = f64::from(offset.left.round_i32());
    let right_edge = f64::from((offset.left + size.width).round_i32());
    let top_edge = i64::from(offset.top.round_i32());
    let bottom_edge = i64::from((offset.top + size.height).round_i32());

    let width = CHEVRON_WIDTH * zoom;
    let height = CHEVRON_HEIGHT * zoom;
    let inside_right = right_edge - border_right.to_f64();
    let left = (inside_right - (END_GAP + CHEVRON_WIDTH) * zoom).floor();

    let snapped_height = bottom_edge - top_edge;
    let top = top_edge as f64 + snapped_height.div_euclid(2) as f64 - (height / 2.0).floor();

    let fits = left >= left_edge
        && left + width <= right_edge
        && top >= top_edge as f64
        && top + height <= bottom_edge as f64;
    if !fits || !left.is_finite() || !top.is_finite() {
        return None;
    }
    Some(Chevron {
        left,
        top,
        width,
        height,
    })
}

/// Paint the drop-down arrow of a `<select>` shown as a drop-down box with
/// its native appearance (HTML §15.5.16, §15.5.1; CSS UI 4 §7.2).
///
/// `border_box_offset` and `border_box_size` are the select's border box in
/// paint coordinates (device pixels, not snapped), `border_right` the used
/// width of its right border, `zoom` the device pixels per CSS pixel and
/// `opacity` the opacity multiplier the painter applies to the control.
///
/// The chevron is black, the select's initial colour in a light colour
/// scheme. `opacity` is applied as the paint's alpha; Chromium composites an
/// opacity as a layer instead (select-arrow-v1 `opacity-*`: every value `v`
/// on the white field becomes `255 - (255 - v) * 129 / 255`), which differs
/// from a paint alpha by about one level. Paints nothing when the whole
/// chevron does not fit inside the border box, or when `opacity` is not
/// positive.
///
/// The recordings also show that the arrow takes the select's `color`
/// (`red-*`), turns light in `color-scheme: dark` (`dark-*`) and moves to the
/// left in `direction: rtl` (`rtl-*`). This signature carries none of those,
/// so those cases are not reproduced from this function's inputs.
pub(super) fn paint_select_arrow(
    canvas: &skia_safe::Canvas,
    border_box_offset: div_geometry::PhysicalOffset,
    border_box_size: div_geometry::PhysicalSize,
    border_right: div_geometry::LayoutUnit,
    zoom: f64,
    opacity: f32,
) {
    // `opacity > 0.0` is false for NaN as well.
    if !(opacity > 0.0) {
        return;
    }
    let Some(chevron) = chevron(border_box_offset, border_box_size, border_right, zoom) else {
        return;
    };
    draw(canvas, chevron, opacity.min(1.0));
}

/// Stroke `chevron` in black at `alpha`.
fn draw(canvas: &Canvas, chevron: Chevron, alpha: f32) {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_color4f(Color4f::new(0.0, 0.0, 0.0, alpha), None::<&ColorSpace>);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(STROKE_WIDTH);
    paint.set_stroke_cap(paint::Cap::Butt);
    paint.set_stroke_join(paint::Join::Miter);

    let [start, apex, end] = chevron.points();
    let mut path = PathBuilder::new();
    path.move_to(start);
    path.line_to(apex);
    path.line_to(end);
    canvas.draw_path(&path.detach(), &paint);
}

#[cfg(test)]
mod tests {
    //! Tests from the Chromium 147 recordings in
    //! `tests/fidelity/fixtures/select-arrow-v1`. The pixel test paints each
    //! recorded box on a white canvas the size of the recorded frame and
    //! compares the inside of the box, pixel for pixel, with the frame.

    use super::*;
    use skia_safe::{surfaces, AlphaType, Color, ColorType, ImageInfo};
    use std::path::{Path, PathBuf};

    fn fixture_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/select-arrow-v1")
    }

    // ── A small JSON reader for the fixture records ──────────────────────

    #[derive(Debug, Clone, PartialEq)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(entries) => entries
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no key {key}")),
                _ => panic!("not an object when looking up {key}"),
            }
        }
        fn number(&self) -> f64 {
            match self {
                Json::Number(value) => *value,
                other => panic!("not a number: {other:?}"),
            }
        }
        fn text(&self) -> &str {
            match self {
                Json::Text(value) => value,
                other => panic!("not a string: {other:?}"),
            }
        }
        fn list(&self) -> &[Json] {
            match self {
                Json::List(items) => items,
                other => panic!("not a list: {other:?}"),
            }
        }
        fn entries(&self) -> &[(String, Json)] {
            match self {
                Json::Object(entries) => entries,
                other => panic!("not an object: {other:?}"),
            }
        }
    }

    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn skip_space(&mut self) {
            while self
                .bytes
                .get(self.at)
                .is_some_and(|b| b.is_ascii_whitespace())
            {
                self.at += 1;
            }
        }
        fn expect(&mut self, byte: u8) -> Result<(), String> {
            self.skip_space();
            if self.bytes.get(self.at) == Some(&byte) {
                self.at += 1;
                Ok(())
            } else {
                Err(format!("expected '{}' at {}", byte as char, self.at))
            }
        }
        fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
            if self.bytes[self.at..].starts_with(word.as_bytes()) {
                self.at += word.len();
                Ok(value)
            } else {
                Err(format!("bad literal at {}", self.at))
            }
        }
        fn value(&mut self) -> Result<Json, String> {
            self.skip_space();
            match self.bytes.get(self.at) {
                Some(b'{') => {
                    self.at += 1;
                    let mut entries = Vec::new();
                    self.skip_space();
                    if self.bytes.get(self.at) == Some(&b'}') {
                        self.at += 1;
                        return Ok(Json::Object(entries));
                    }
                    loop {
                        self.skip_space();
                        let key = self.string()?;
                        self.expect(b':')?;
                        entries.push((key, self.value()?));
                        self.skip_space();
                        match self.bytes.get(self.at) {
                            Some(b',') => self.at += 1,
                            Some(b'}') => {
                                self.at += 1;
                                return Ok(Json::Object(entries));
                            }
                            _ => return Err(format!("bad object at {}", self.at)),
                        }
                    }
                }
                Some(b'[') => {
                    self.at += 1;
                    let mut items = Vec::new();
                    self.skip_space();
                    if self.bytes.get(self.at) == Some(&b']') {
                        self.at += 1;
                        return Ok(Json::List(items));
                    }
                    loop {
                        items.push(self.value()?);
                        self.skip_space();
                        match self.bytes.get(self.at) {
                            Some(b',') => self.at += 1,
                            Some(b']') => {
                                self.at += 1;
                                return Ok(Json::List(items));
                            }
                            _ => return Err(format!("bad list at {}", self.at)),
                        }
                    }
                }
                Some(b'"') => Ok(Json::Text(self.string()?)),
                Some(b't') => self.literal("true", Json::Bool(true)),
                Some(b'f') => self.literal("false", Json::Bool(false)),
                Some(b'n') => self.literal("null", Json::Null),
                Some(_) => self.number(),
                None => Err("unexpected end".into()),
            }
        }
        fn number(&mut self) -> Result<Json, String> {
            let start = self.at;
            while self
                .bytes
                .get(self.at)
                .is_some_and(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
            {
                self.at += 1;
            }
            std::str::from_utf8(&self.bytes[start..self.at])
                .ok()
                .and_then(|text| text.parse().ok())
                .map(Json::Number)
                .ok_or_else(|| format!("bad number at {start}"))
        }
        fn string(&mut self) -> Result<String, String> {
            if self.bytes.get(self.at) != Some(&b'"') {
                return Err(format!("expected a string at {}", self.at));
            }
            self.at += 1;
            let mut out = Vec::new();
            loop {
                match self.bytes.get(self.at) {
                    Some(b'"') => {
                        self.at += 1;
                        return String::from_utf8(out).map_err(|e| e.to_string());
                    }
                    Some(b'\\') => {
                        let escaped = *self.bytes.get(self.at + 1).ok_or("bad escape")?;
                        self.at += 2;
                        let decoded = match escaped {
                            b'n' => '\n',
                            b't' => '\t',
                            b'r' => '\r',
                            b'b' => '\u{8}',
                            b'f' => '\u{c}',
                            b'u' => {
                                let hex = self
                                    .bytes
                                    .get(self.at..self.at + 4)
                                    .and_then(|h| std::str::from_utf8(h).ok())
                                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                                    .ok_or("bad \\u escape")?;
                                self.at += 4;
                                char::from_u32(hex).unwrap_or('\u{fffd}')
                            }
                            other => other as char,
                        };
                        let mut buffer = [0; 4];
                        out.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                    }
                    Some(&byte) => {
                        out.push(byte);
                        self.at += 1;
                    }
                    None => return Err("unterminated string".into()),
                }
            }
        }
    }

    fn parse_json(text: &str) -> Json {
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value().expect("fixture JSON parses");
        reader.skip_space();
        assert_eq!(reader.at, text.len(), "trailing data after the JSON value");
        value
    }

    fn record(platform: &str) -> Json {
        let path = fixture_dir().join(format!("chromium-{platform}.json"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        parse_json(&text)
    }

    /// The RGB pixels of a recorded frame: (width, height, 3 bytes a pixel).
    fn frame_rgb(platform: &str, file: &str) -> (usize, usize, Vec<u8>) {
        let path = fixture_dir()
            .join(format!("chromium-{platform}"))
            .join(file);
        let decoder = png::Decoder::new(std::fs::File::open(&path).expect("open frame"));
        let mut reader = decoder.read_info().expect("read PNG header");
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).expect("decode PNG");
        assert_eq!(info.bit_depth, png::BitDepth::Eight, "{}", path.display());
        buf.truncate(info.buffer_size());
        let rgb = match info.color_type {
            png::ColorType::Rgb => buf,
            png::ColorType::Rgba => buf
                .chunks_exact(4)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
            other => panic!("{}: unexpected colour type {other:?}", path.display()),
        };
        (info.width as usize, info.height as usize, rgb)
    }

    /// `declarations` of a case as (property, value) pairs.
    fn declarations(text: &str) -> Vec<(String, String)> {
        text.split(';')
            .filter_map(|part| part.split_once(':'))
            .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
            .collect()
    }

    fn css_px(value: &str) -> f64 {
        value
            .split_whitespace()
            .next()
            .and_then(|v| v.strip_suffix("px"))
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("not a px length: {value}"))
    }

    /// A border side's used width in device pixels: the case's declaration
    /// or the select's default of 1 CSS pixel, snapped as CSS Values 4 snaps
    /// a border width (below one device pixel becomes one, any other floors).
    fn border_px(decls: &[(String, String)], longhand: &str, scale: f64) -> i32 {
        let find = |name: &str| decls.iter().find(|(n, _)| n == name).map(|(_, v)| v);
        let css = find(longhand)
            .or_else(|| find("border"))
            .map_or(1.0, |v| css_px(v));
        let device = css * scale;
        if device <= 0.0 {
            0
        } else if device < 1.0 {
            1
        } else {
            device.floor() as i32
        }
    }

    /// Paint the arrow for a box on a white `width` x `height` canvas and
    /// return its RGB pixels.
    fn paint_rgb(
        width: usize,
        height: usize,
        offset: PhysicalOffset,
        size: PhysicalSize,
        border_right: LayoutUnit,
        zoom: f64,
        opacity: f32,
    ) -> Vec<u8> {
        let mut surface =
            surfaces::raster_n32_premul((width as i32, height as i32)).expect("raster surface");
        surface.canvas().clear(Color::WHITE);
        paint_select_arrow(surface.canvas(), offset, size, border_right, zoom, opacity);
        let info = ImageInfo::new(
            (width as i32, height as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            None,
        );
        let mut rgba = vec![0; width * height * 4];
        assert!(surface.read_pixels(&info, &mut rgba, width * 4, (0, 0)));
        rgba.chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect()
    }

    /// select-arrow-v1 cases not reproduced from this function's inputs:
    /// the box is narrower than the arrow and Chromium reshapes it.
    const NARROW_GAPS: [&str; 3] = ["w10", "w10-h19", "w10-x0.5"];

    /// The tile size Chromium rasterised the recordings in, less its
    /// one-pixel border: frames whose arrow crosses a multiple of it differ
    /// in anti-aliasing from an untiled raster, so they are not compared.
    const TILE_STEP: i64 = 254;

    #[derive(Default, Debug)]
    struct Tally {
        compared: usize,
        with_arrow: usize,
        empty: usize,
    }

    /// Compare every recorded frame whose inputs this signature carries.
    fn compare_platform(platform: &str) -> Tally {
        let record = record(platform);
        let mut tally = Tally::default();
        for case in record.get("cases").list() {
            let name = case.get("name").text();
            let decls = declarations(case.get("declarations").text());
            // Colour, colour scheme and direction are not inputs of
            // `paint_select_arrow`. Opacity is, but it is applied as a paint
            // alpha while Chromium composites the `opacity-*` cases as a
            // layer, about one level apart, so those frames are not compared.
            if decls.iter().any(|(n, _)| {
                matches!(
                    n.as_str(),
                    "color" | "opacity" | "color-scheme" | "direction"
                )
            }) || NARROW_GAPS.contains(&name)
            {
                continue;
            }
            for (scale_text, frame) in case.get("frames").entries() {
                let scale: f64 = scale_text.parse().expect("scale");
                let rect: Vec<f64> = frame.get("rect").list().iter().map(Json::number).collect();
                let crop: Vec<f64> = frame.get("crop").list().iter().map(Json::number).collect();
                let device =
                    |css: f64, origin: f64| LayoutUnit::from_f64_round(css * scale - origin);
                let offset =
                    PhysicalOffset::new(device(rect[0], crop[0]), device(rect[1], crop[1]));
                let size = PhysicalSize::new(device(rect[2], 0.0), device(rect[3], 0.0));
                let border_right = border_px(&decls, "border-right-width", scale);
                let border_left = border_px(&decls, "border-left-width", scale);

                let (width, height, oracle) = frame_rgb(platform, frame.get("file").text());
                let left = offset.left.round_i32();
                let right = (offset.left + size.width).round_i32();
                let top = offset.top.round_i32();
                let bottom = (offset.top + size.height).round_i32();
                // The inside of the box, away from the rounded corners of
                // the frame Chromium draws.
                let margin = (3.0 * scale).ceil() as i32;
                let xs = (left + border_left).max(0)..(right - border_right).min(width as i32);
                let ys = (top + margin).max(0)..(bottom - margin).min(height as i32);
                if xs.is_empty() || ys.is_empty() {
                    continue;
                }
                let at = |x: i32, y: i32| (y as usize * width + x as usize) * 3;
                // Only white fields: Chromium's compositor blends the arrow's
                // edges into other backgrounds with different rounding.
                let corner = at(xs.start, ys.start);
                if oracle[corner..corner + 3] != [255, 255, 255] {
                    continue;
                }
                let mut ink: Option<(i32, i32, i32, i32)> = None;
                for y in ys.clone() {
                    for x in xs.clone() {
                        let i = at(x, y);
                        if oracle[i..i + 3] != [255, 255, 255] {
                            let (x0, y0, x1, y1) = ink.unwrap_or((x, y, x, y));
                            ink = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
                        }
                    }
                }
                if let Some((x0, y0, x1, y1)) = ink {
                    let crosses = |low: i32, high: i32, origin: f64| {
                        let (low, high) = (
                            i64::from(low) + origin as i64,
                            i64::from(high) + origin as i64,
                        );
                        (low.div_euclid(TILE_STEP)) != (high.div_euclid(TILE_STEP))
                    };
                    if crosses(x0, x1, crop[0]) || crosses(y0, y1, crop[1]) {
                        continue;
                    }
                }

                let painted = paint_rgb(
                    width,
                    height,
                    offset,
                    size,
                    LayoutUnit::from_i32(border_right),
                    scale,
                    1.0,
                );
                for y in ys.clone() {
                    for x in xs.clone() {
                        let i = at(x, y);
                        assert_eq!(
                            painted[i..i + 3],
                            oracle[i..i + 3],
                            "{platform} {name} at scale {scale_text}: pixel ({x}, {y})"
                        );
                    }
                }
                tally.compared += 1;
                if ink.is_some() {
                    tally.with_arrow += 1;
                } else {
                    tally.empty += 1;
                }
            }
        }
        tally
    }

    #[test]
    fn matches_every_comparable_linux_frame() {
        let tally = compare_platform("linux");
        // 69 cases x 4 scales, less the colour, opacity, scheme, direction
        // and narrow cases, the author-styled frames on a grey field (Linux)
        // and the frames cut by a raster tile. The empty ones are `w4`.
        assert_eq!(
            (tally.compared, tally.with_arrow, tally.empty),
            (110, 98, 12),
            "{tally:?}"
        );
    }

    #[test]
    fn matches_every_comparable_windows_frame() {
        let tally = compare_platform("windows");
        assert_eq!(
            (tally.compared, tally.with_arrow, tally.empty),
            (172, 160, 12),
            "{tally:?}"
        );
    }

    fn unit(px: f64) -> LayoutUnit {
        LayoutUnit::from_f64_round(px)
    }

    fn chevron_for(
        left: f64,
        top: f64,
        width: f64,
        height: f64,
        border: f64,
        zoom: f64,
    ) -> Option<Chevron> {
        chevron(
            PhysicalOffset::new(unit(left), unit(top)),
            PhysicalSize::new(unit(width), unit(height)),
            unit(border),
            zoom,
        )
    }

    /// select-arrow-v1 `w100-x0` on Linux: the 100 by 19 CSS pixel box at
    /// (8, 12) puts the chevron's top-left point at (95, 19), (119, 24),
    /// (143, 29) and (191, 39) in the viewport at the four scales.
    #[test]
    fn places_the_recorded_default_box() {
        let expected = [
            (1.0, 19.0, 95.0, 19.0),
            (1.25, 18.4, 119.0, 24.0),
            (1.5, 18.666_667_938_232_422, 143.0, 29.0),
            (2.0, 19.5, 191.0, 39.0),
        ];
        for (zoom, css_height, left, top) in expected {
            let border = if zoom < 2.0 { 1.0 } else { 2.0 };
            let chevron = chevron_for(
                8.0 * zoom,
                12.0 * zoom,
                100.0 * zoom,
                css_height * zoom,
                border,
                zoom,
            )
            .expect("the arrow fits");
            assert_eq!((chevron.left, chevron.top), (left, top), "scale {zoom}");
            assert_eq!((chevron.width, chevron.height), (8.0 * zoom, 4.0 * zoom));
        }
    }

    /// select-arrow-v1 `w100-x0.3` and `w100.7-x0`: a fractional right edge
    /// moves the arrow only by the snapped edge (1.5x: 402.4375 snaps to 402,
    /// 2x: 217.390625 snaps to 217).
    #[test]
    fn follows_the_snapped_right_edge() {
        let at_1_5 = chevron_for(252.4375, 18.0, 150.0, 28.0, 1.0, 1.5).expect("fits");
        assert_eq!(at_1_5.left, 383.0);
        let at_2 = chevron_for(16.0, 24.0, 201.390_625, 39.0, 2.0, 2.0).expect("fits");
        assert_eq!(at_2.left, 192.0);
    }

    /// select-arrow-v1 `brw2.5-*` and `brw3-*` on Windows: the arrow keeps
    /// its distance from the inside of the right border.
    #[test]
    fn keeps_its_distance_from_the_right_border() {
        // 2.5 CSS px at 1.25 is a 3 device pixel border: 135 - 3 - 14.375.
        let thick = chevron_for(10.0, 15.0, 125.0, 23.0, 3.0, 1.25).expect("fits");
        assert_eq!(thick.left, 117.0);
        let none = chevron_for(10.0, 15.0, 125.0, 23.0, 0.0, 1.25).expect("fits");
        assert_eq!(none.left, 120.0);
    }

    /// select-arrow-v1 `h19-*`, `h20-*`, `h24-*` and `h25-*`: the chevron's
    /// top is the snapped top plus half the snapped height, floored, less
    /// half its own height, floored.
    #[test]
    fn centres_on_the_snapped_height() {
        let cases = [
            (1.0, 20.0, 8.0),
            (1.0, 25.0, 10.0),
            (1.25, 23.75, 10.0),
            (1.25, 31.25, 13.0),
            (1.5, 37.5, 16.0),
            (2.0, 50.0, 21.0),
        ];
        for (zoom, height, offset) in cases {
            let chevron = chevron_for(0.0, 100.0, 200.0, height, 1.0, zoom).expect("fits");
            assert_eq!(chevron.top - 100.0, offset, "scale {zoom}, height {height}");
        }
    }

    /// select-arrow-v1 `w4`: no arrow in a box too narrow to hold it.
    #[test]
    fn paints_nothing_in_a_box_too_small() {
        for zoom in [1.0, 1.25, 1.5, 2.0] {
            assert_eq!(chevron_for(8.0, 8.0, 4.0 * zoom, 19.0, 1.0, zoom), None);
        }
        // Too short for the chevron.
        assert_eq!(chevron_for(0.0, 0.0, 100.0, 3.0, 1.0, 1.0), None);
    }

    #[test]
    fn ignores_inputs_without_a_meaning() {
        let size = PhysicalSize::new(unit(100.0), unit(19.0));
        let offset = PhysicalOffset::new(unit(8.0), unit(8.0));
        for zoom in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(chevron(offset, size, unit(1.0), zoom), None, "zoom {zoom}");
        }
        assert_eq!(chevron(offset, PhysicalSize::zero(), unit(1.0), 1.0), None);
        // Saturated layout units do not overflow.
        let huge = PhysicalOffset::new(LayoutUnit::max(), LayoutUnit::max());
        let _ = chevron(
            huge,
            PhysicalSize::new(LayoutUnit::max(), LayoutUnit::max()),
            unit(1.0),
            1.0,
        );
        let tiny = PhysicalOffset::new(LayoutUnit::min(), LayoutUnit::min());
        let _ = chevron(tiny, size, LayoutUnit::max(), 1.0);
    }

    /// The opacity multiplier scales the arrow's alpha: none at 0 (and for a
    /// NaN multiplier), the full black core at 1, and the core of the arrow
    /// half covered at 0.5.
    #[test]
    fn applies_the_opacity_multiplier() {
        let offset = PhysicalOffset::new(unit(8.0), unit(8.0));
        let size = PhysicalSize::new(unit(100.0), unit(19.0));
        // (98, 18) is fully inside the stroke near the apex (`w100-x0`).
        let core = (18 * 116 + 98) * 3;
        let opaque = paint_rgb(116, 35, offset, size, unit(1.0), 1.0, 1.0);
        assert_eq!(opaque[core..core + 3], [0, 0, 0]);
        let half = paint_rgb(116, 35, offset, size, unit(1.0), 1.0, 0.5);
        let grey = half[core];
        assert!(grey > 0 && grey < 255, "{grey}");
        assert_eq!(half[core..core + 3], [grey, grey, grey]);
        for opacity in [0.0, -1.0, f32::NAN] {
            let none = paint_rgb(116, 35, offset, size, unit(1.0), 1.0, opacity);
            assert!(none.iter().all(|&c| c == 255), "opacity {opacity}");
        }
        let over = paint_rgb(116, 35, offset, size, unit(1.0), 1.0, 7.0);
        assert_eq!(over, opaque);
    }

    #[test]
    fn json_reader_reads_escapes() {
        let value = parse_json(r#"{"a": [1, -2.5e1, true, null], "b": "x\"y\\z\u00e9"}"#);
        let items = value.get("a").list();
        assert_eq!(items.len(), 4);
        assert_eq!((items[0].number(), items[1].number()), (1.0, -25.0));
        let Json::Bool(flag) = items[2] else {
            panic!("not a boolean: {:?}", items[2]);
        };
        assert!(flag);
        assert_eq!(items[3], Json::Null);
        assert_eq!(value.get("b").text(), "x\"y\\z\u{e9}");
    }
}
