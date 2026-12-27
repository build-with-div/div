//! A backdrop that a `backdrop-filter` blurs is all that is painted behind
//! the element (Filter Effects 2, `backdrop-filter`), however large the
//! window is. A window is rastered in tiles that step by 254 pixels, and none
//! of their edges may show in the blurred area.

// These tests draw with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{Length, ViewportMetrics};
use div_paint::{rasterize_picture, record_document, RecordedPicture, RetainedRaster};
use div_style::{Color, ComputedStyleFields, Display, FilterOperation, Position};
use skia_safe::{surfaces, Color as SkColor, IRect, ImageInfo, Surface};

const PERIOD: usize = 40;

/// The pixels of a raster, four bytes each.
struct Pixels {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
}

impl Pixels {
    fn of(surface: &mut Surface) -> Self {
        let (width, height) = (surface.width() as usize, surface.height() as usize);
        let mut bytes = vec![0; width * height * 4];
        let info = ImageInfo::new_n32_premul((width as i32, height as i32), None);
        assert!(surface.read_pixels(&info, &mut bytes, width * 4, (0, 0)));
        Self {
            width,
            height,
            bytes,
        }
    }

    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        self.bytes[at..at + 4].try_into().unwrap()
    }

    /// The pixels where `self` and `other` differ, inside or outside `areas`.
    fn differences(&self, other: &Self, areas: &[[usize; 4]], inside: bool) -> usize {
        assert_eq!((self.width, self.height), (other.width, other.height));
        (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let held = areas
                    .iter()
                    .any(|&[l, t, r, b]| (l..r).contains(&x) && (t..b).contains(&y));
                held == inside && self.at(x, y) != other.at(x, y)
            })
            .count()
    }
}

fn boxed(
    doc: &mut Document,
    parent: NodeId,
    [x, y, width, height]: [f32; 4],
    set: impl FnOnce(&mut ComputedStyleFields),
) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    let style = doc.node(node).style.derive(|style| {
        style.display = Display::Block;
        style.position = Position::Absolute;
        style.left = Length::px(x);
        style.top = Length::px(y);
        style.width = Length::px(width);
        style.height = Length::px(height);
        set(style);
    });
    doc.node_mut(node).style = style;
    doc.append_child(parent, node);
    node
}

/// A checkerboard of 20 pixel squares, which repeats every [`PERIOD`].
fn checkerboard(width: f32, height: f32) -> Document {
    let mut doc = Document::new();
    let root = doc.root();
    let half = PERIOD as f32 / 2.0;
    for row in 0..(height / half).ceil() as usize {
        for column in (row % 2..(width / half).ceil() as usize).step_by(2) {
            let (x, y) = (column as f32 * half, row as f32 * half);
            boxed(&mut doc, root, [x, y, half, half], |style| {
                style.background_color = Color::from_rgba8(20, 60, 200, 255);
            });
        }
    }
    doc
}

fn glass(radius: f32) -> impl FnOnce(&mut ComputedStyleFields) {
    move |style| {
        style.background_color = Color::from_rgba8(255, 255, 255, 64);
        style.backdrop_filter = vec![FilterOperation::Blur(radius)];
    }
}

fn record(doc: &Document, width: f64, height: f64, scale: f64) -> RecordedPicture {
    let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
    record_document(doc, viewport).unwrap().1
}

/// The raster an app's window shows, which must also be the headless one.
fn tiled(recording: &RecordedPicture) -> Pixels {
    let headless = Pixels::of(&mut rasterize_picture(recording).unwrap());
    let mut retained = RetainedRaster::new(recording).unwrap();
    assert!(Pixels::of(retained.surface()).bytes == headless.bytes);
    headless
}

/// The recording drawn on one canvas as large as the window.
fn whole(recording: &RecordedPicture) -> Pixels {
    let size = (
        recording.viewport.physical_width() as i32,
        recording.viewport.physical_height() as i32,
    );
    let scale = recording.viewport.device_scale_factor() as f32;
    let mut surface = surfaces::raster_n32_premul(size).unwrap();
    surface.canvas().clear(SkColor::WHITE).scale((scale, scale));
    surface
        .canvas()
        .draw_picture(&recording.picture, None, None);
    Pixels::of(&mut surface)
}

/// The backdrop repeats every [`PERIOD`] pixels, so what a blur makes of it
/// does too, wherever the box's own edges are out of the blur's reach.
fn assert_repeats(pixels: &Pixels, [left, top, right, bottom]: [usize; 4], reach: usize) {
    let mut wrong = Vec::new();
    for y in top + reach..bottom - reach {
        for x in left + reach..right - reach - PERIOD {
            let (here, next) = (pixels.at(x, y), pixels.at(x + PERIOD, y));
            if here.iter().zip(next).any(|(a, b)| a.abs_diff(b) > 1) {
                wrong.push((x, y, here, next));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} pixels break the pattern, first {:?}",
        wrong.len(),
        wrong[0]
    );
}

#[test]
fn a_blurred_header_has_no_seams_across_a_wide_window() {
    let mut doc = checkerboard(1100.0, 700.0);
    let plain = tiled(&record(&doc, 1100.0, 700.0, 1.0));
    let root = doc.root();
    boxed(&mut doc, root, [0.0, 0.0, 1100.0, 100.0], |style| {
        style.position = Position::Fixed;
        glass(12.0)(style);
    });
    let recording = record(&doc, 1100.0, 700.0, 1.0);
    let pixels = tiled(&recording);
    let area = [0, 0, 1100, 100];
    assert_repeats(&pixels, area, 38);
    assert_eq!(pixels.differences(&whole(&recording), &[area], true), 0);
    // The page around it is what it is without the header.
    assert_eq!(pixels.differences(&plain, &[area], false), 0);
}

#[test]
fn a_tall_panel_has_no_seams_in_a_scaled_window() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut doc = checkerboard(700.0, 700.0);
        let root = doc.root();
        boxed(&mut doc, root, [105.0, 33.0, 160.0, 600.0], glass(8.0));
        let recording = record(&doc, 700.0, 700.0, scale);
        let pixels = tiled(&recording);
        let device = |value: f64| (value * scale).round() as usize;
        let area = [device(105.0), device(33.0), device(265.0), device(633.0)];
        assert_eq!(
            pixels.differences(&whole(&recording), &[area], true),
            0,
            "scale {scale}"
        );
    }
}

/// Frames that follow each other: the page changes under the header, the
/// header goes and comes back.
#[test]
fn a_later_frame_is_what_a_first_one_would_be() {
    let page = |shade: u8, header: bool| {
        let mut doc = checkerboard(1100.0, 700.0);
        let root = doc.root();
        boxed(&mut doc, root, [240.0, 20.0, 50.0, 30.0], |style| {
            style.background_color = Color::from_rgba8(shade, 0, 0, 255);
        });
        if header {
            boxed(&mut doc, root, [0.0, 0.0, 1100.0, 60.0], glass(12.0));
        }
        record(&doc, 1100.0, 700.0, 1.0)
    };
    let changed = [IRect::from_xywh(240, 20, 50, 30)];
    let everything = [IRect::from_wh(1100, 700)];
    let mut retained = RetainedRaster::new(&page(0, true)).unwrap();
    for (shade, header, damage) in [
        (255, true, &changed),
        (255, false, &everything),
        (0, false, &changed),
        (0, true, &everything),
    ] {
        let recording = page(shade, header);
        retained.update(&recording, damage, None).unwrap();
        let first = Pixels::of(&mut rasterize_picture(&recording).unwrap());
        assert!(Pixels::of(retained.surface()).bytes == first.bytes);
    }
}

/// The second pane is inside one tile, but what is behind it is not.
#[test]
fn a_blurred_pane_over_a_blurred_header_reads_the_whole_header() {
    let mut doc = checkerboard(1100.0, 700.0);
    let root = doc.root();
    boxed(&mut doc, root, [0.0, 0.0, 1100.0, 60.0], glass(12.0));
    boxed(&mut doc, root, [180.0, 30.0, 70.0, 120.0], glass(6.0));
    let recording = record(&doc, 1100.0, 700.0, 1.0);
    let areas = [[0, 0, 1100, 60], [180, 30, 250, 150]];
    let differences = tiled(&recording).differences(&whole(&recording), &areas, true);
    assert_eq!(differences, 0);
}

/// A filter around the pane spreads what the pane shows.
#[test]
fn a_blurred_pane_inside_a_blurred_group_has_no_seams() {
    let mut doc = checkerboard(1100.0, 700.0);
    let root = doc.root();
    let group = boxed(&mut doc, root, [100.0, 100.0, 600.0, 200.0], |style| {
        style.filter = vec![FilterOperation::Blur(4.0)];
    });
    for column in 0..15 {
        let x = column as f32 * 40.0;
        boxed(&mut doc, group, [x, 0.0, 20.0, 200.0], |style| {
            style.background_color = Color::from_rgba8(200, 40, 20, 255);
        });
    }
    boxed(&mut doc, group, [20.0, 20.0, 560.0, 160.0], glass(12.0));
    let recording = record(&doc, 1100.0, 700.0, 1.0);
    // The pane, and the 12 pixels the group's blur spreads it by.
    let area = [108, 108, 692, 292];
    let differences = tiled(&recording).differences(&whole(&recording), &[area], true);
    assert_eq!(differences, 0);
}

/// A transform moves the pane over a tile's edge.
#[test]
fn a_moved_pane_has_no_seams() {
    let mut doc = checkerboard(1100.0, 700.0);
    let root = doc.root();
    boxed(&mut doc, root, [20.0, 40.0, 180.0, 180.0], |style| {
        style.transform = div_style::Transform2D {
            e: 150.0,
            f: 130.0,
            ..div_style::Transform2D::IDENTITY
        };
        glass(10.0)(style);
    });
    let recording = record(&doc, 1100.0, 700.0, 1.0);
    let area = [170, 170, 350, 350];
    let differences = tiled(&recording).differences(&whole(&recording), &[area], true);
    assert_eq!(differences, 0);
}

/// What an element's own `filter` blurs is drawn again in each tile, also
/// what lies outside it, so those have no seams either.
#[test]
fn an_elements_own_filters_have_no_seams() {
    let mut doc = checkerboard(1100.0, 700.0);
    let root = doc.root();
    let group = boxed(&mut doc, root, [60.0, 60.0, 600.0, 250.0], |style| {
        style.filter = vec![
            FilterOperation::Blur(9.0),
            FilterOperation::DropShadow {
                x: 12.0,
                y: 14.0,
                blur: 7.0,
                color: Color::from_rgba8(0, 0, 0, 255),
            },
        ];
    });
    for column in 0..15 {
        let x = column as f32 * 40.0;
        boxed(&mut doc, group, [x, 0.0, 20.0, 250.0], |style| {
            style.background_color = Color::from_rgba8(200, 40, 20, 255);
        });
    }
    let recording = record(&doc, 1100.0, 700.0, 1.0);
    let window = [0, 0, 1100, 700];
    let differences = tiled(&recording).differences(&whole(&recording), &[window], true);
    assert_eq!(differences, 0);
}
