use super::*;
#[cfg(feature = "vulkan-comparison")]
use crate::picture_comparison::edges;
use crate::{frame_from_surface, SceneGeneration, SoftwareCompositor};
use div_dom::{Document, ElementTag};
use div_geometry::Length;
use div_style::{Color, Display, Overflow};
use skia_safe::surfaces;
use std::sync::Arc;

mod thumbs;

#[derive(Default)]
struct RasterDevice {
    frame: Option<Surface>,
    lost: bool,
    fail_present: bool,
    presentations: usize,
    resizes: usize,
}

impl Device for RasterDevice {
    fn name(&self) -> &str {
        "raster test"
    }
    fn lost(&mut self) -> bool {
        self.lost
    }
    fn document_surface(&mut self, target: Target) -> Result<Surface, String> {
        surfaces::raster(&target.info(), None, target.props().as_ref())
            .ok_or("allocation failed".into())
    }
    fn resize(&mut self, target: Target) -> Result<(), String> {
        self.frame = Some(self.document_surface(target)?);
        self.resizes += 1;
        Ok(())
    }
    fn begin_frame(&mut self) -> Result<&mut Surface, String> {
        let frame = self.frame.as_mut().unwrap();
        frame.canvas().clear(skia_safe::Color::MAGENTA);
        Ok(frame)
    }
    fn present(&mut self) -> Result<(), String> {
        if self.fail_present {
            return Err("presentation failed".into());
        }
        self.presentations += 1;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Sample {
    Box(Color),
    Controls,
    Rounded,
    Text,
}

pub(super) fn scene(sample: Sample, width: f64, height: f64, scale: f64) -> SceneSnapshot {
    let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
    let mut doc = Document::new();
    doc.set_raster_context(RasterConfiguration::chromium_linux_lcd(), scale);
    let root = doc.root();
    if matches!(sample, Sample::Controls) {
        doc.update_resolved_style(root, |s| {
            s.overflow_x = Overflow::Scroll;
            s.overflow_y = Overflow::Scroll;
        });
    }
    if matches!(sample, Sample::Text) {
        for size in [14.0, 24.0, 38.0] {
            let row = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(row, |s| {
                s.display = Display::Block;
                s.font_size = size;
            });
            doc.append_child(root, row);
            let text = doc.create_node(ElementTag::Text);
            doc.node_mut(text).text = Some("Div 0.1 Ag".into());
            doc.update_resolved_style(text, |s| {
                s.display = Display::Inline;
                s.font_size = size;
            });
            doc.append_child(row, text);
        }
    } else {
        let node = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(node, |s| {
            s.display = Display::Block;
            s.width = Length::px(80.0);
            s.height = Length::px(48.0);
            s.background_color = match sample {
                Sample::Box(color) => color,
                _ => Color::BLUE,
            };
            if matches!(sample, Sample::Rounded) {
                s.border_top_left_radius = (18.0, 18.0);
                s.border_bottom_right_radius = (18.0, 18.0);
            }
        });
        doc.append_child(root, node);
    }
    let (fragment, picture) = div_paint::record_document(&doc, viewport).unwrap();
    if matches!(sample, Sample::Controls) {
        assert!(picture.viewport_overlay_picture().is_some());
    }
    SceneSnapshot::new(SceneGeneration(1), picture, Arc::new(fragment), vec![])
}

pub(super) fn reference(scene: &SceneSnapshot) -> Vec<u8> {
    SoftwareCompositor::default()
        .render(scene)
        .unwrap()
        .pixels
        .into_vec()
}

fn check(compositor: &mut Compositor<RasterDevice>, scene: &SceneSnapshot) -> Option<IRect> {
    let painted = compositor.draw(scene).unwrap();
    let frame = compositor.device.frame.as_mut().unwrap();
    let pixels = frame_from_surface(scene, frame).unwrap().pixels;
    assert!(
        pixels == reference(scene),
        "different pixels for {:?}",
        scene.viewport()
    );
    painted
}

#[test]
fn replay_matches_cpu_including_controls_and_fractional_last_row() {
    let mut compositor = Compositor::new(RasterDevice::default());
    for scale in [1.0, 1.5] {
        for sample in [
            Sample::Box(Color::RED),
            Sample::Rounded,
            Sample::Controls,
            Sample::Text,
        ] {
            let frame = scene(sample, 260.0, 151.0, scale);
            check(&mut compositor, &frame);
            assert_eq!(check(&mut compositor, &frame), None);
        }
    }
    let tiled = scene(Sample::Box(Color::RED), 600.0, 151.0, 1.5);
    check(&mut compositor, &tiled);
    let pixels = reference(&tiled);
    assert_eq!(&pixels[pixels.len() - 900 * 4..][..4], &[255, 0, 0, 255]);
}

#[test]
fn fractional_scrollbar_strips_match_full_replay() {
    let mut compositor = Compositor::new(RasterDevice::default());
    for scale in [1.25, 1.5, 1.75] {
        let controls = scene(Sample::Controls, 600.0, 151.0, scale);
        check(&mut compositor, &controls);
        assert_eq!(check(&mut compositor, &controls), None);
    }
}

#[test]
fn local_damage_and_new_back_buffer_with_equal_generations() {
    let mut compositor = Compositor::new(RasterDevice::default());
    let red = scene(Sample::Box(Color::RED), 640.0, 480.0, 1.5);
    let blue = scene(Sample::Box(Color::BLUE), 640.0, 480.0, 1.5);
    assert_ne!(&reference(&red)[..4], &reference(&blue)[..4]);
    let full = IRect::from_wh(960, 720);
    assert_eq!(check(&mut compositor, &red), Some(full));
    let clip = check(&mut compositor, &blue).unwrap();
    assert!(clip.width() < full.width() && clip.height() < full.height());
    assert_eq!(check(&mut compositor, &blue), None);
    assert_eq!(compositor.device.resizes, 1);
    assert_eq!(compositor.device.presentations, 3);

    let scaled = scene(Sample::Box(Color::BLUE), 960.0, 720.0, 1.0);
    assert_eq!(check(&mut compositor, &scaled), Some(full));
    let presented = scaled
        .clone()
        .with_presentation(red.viewport(), red.raster_configuration());
    assert_eq!(check(&mut compositor, &presented), None);
    assert_eq!(compositor.device.resizes, 2);
}

#[test]
fn clipping_a_rounded_corner_expands_only_to_affected_ink() {
    let frame = scene(Sample::Rounded, 240.0, 160.0, 1.5);
    let mut compositor = Compositor::new(RasterDevice::default());
    check(&mut compositor, &frame);
    let surface = &mut compositor.content.as_mut().unwrap().surface;
    assert_eq!(
        surface.props().pixel_geometry(),
        skia_safe::PixelGeometry::RGBH
    );
    let corner = IRect::from_xywh(8, 8, 2, 2);
    let clip = frame
        .picture
        .replay_gpu_content(surface, &[corner])
        .unwrap()
        .unwrap();
    assert!(clip.width() >= 120 && clip.height() >= 72);
    assert!(clip.width() < surface.width() && clip.height() < surface.height());
    let outside = IRect::from_xywh(200, 100, 1, 1);
    assert_eq!(
        frame
            .picture
            .replay_gpu_content(surface, &[outside])
            .unwrap(),
        Some(outside)
    );
    assert_eq!(check(&mut compositor, &frame), None);
}

#[test]
fn failed_frames_do_not_seed_damage() {
    let mut compositor = Compositor::new(RasterDevice::default());
    let frame = scene(Sample::Box(Color::RED), 160.0, 120.0, 1.0);
    check(&mut compositor, &frame);
    compositor.device.fail_present = true;
    let changed = scene(Sample::Box(Color::BLUE), 160.0, 120.0, 1.0);
    assert!(compositor.draw(&changed).is_err());
    compositor.device.fail_present = false;
    assert_eq!(
        check(&mut compositor, &frame),
        Some(IRect::from_wh(160, 120))
    );
    compositor.device.frame = surfaces::raster_n32_premul((10, 10));
    assert!(compositor.draw(&frame).is_err());
    compositor.device.lost = true;
    assert!(compositor.draw(&frame).unwrap_err().contains("raster test"));
    assert_eq!(compositor.device.presentations, 2);
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Difference {
    pixels: usize,
    max_rgba: [u8; 4],
    absolute_sum: u64,
    first: Option<(usize, usize)>,
}

pub(super) fn compare(cpu: &[u8], actual: &[u8], width: usize) -> Difference {
    assert_eq!(cpu.len(), actual.len());
    assert_eq!(cpu.len() % (4 * width), 0);
    let mut delta = Difference::default();
    for (index, (a, b)) in cpu.chunks_exact(4).zip(actual.chunks_exact(4)).enumerate() {
        if a != b {
            delta.first.get_or_insert((index % width, index / width));
            delta.pixels += 1;
            for i in 0..4 {
                let d = a[i].abs_diff(b[i]);
                delta.max_rgba[i] = delta.max_rgba[i].max(d);
                delta.absolute_sum += u64::from(d);
            }
        }
    }
    delta
}

#[test]
fn comparison_counts_single_channel_and_alpha_changes() {
    let mut pixels = [0; 24];
    assert_eq!(compare(&pixels, &pixels, 3), Difference::default());
    pixels[16] = 1;
    pixels[22] = 19;
    pixels[23] = 2;
    assert_eq!(
        compare(&[0; 24], &pixels, 3),
        Difference {
            pixels: 2,
            max_rgba: [1, 0, 19, 2],
            absolute_sum: 22,
            first: Some((1, 1)),
        }
    );
}

// This explicit diagnostic requires a working Vulkan implementation, and
// must fail if no device matches. Ordinary tests need no driver.
#[cfg(feature = "vulkan-comparison")]
#[test]
fn vulkan_offscreen_pictures() {
    let filter = std::env::var("DIV_TEST_VULKAN_DEVICE").unwrap_or_default();
    let mut vulkan = VulkanOffscreen::new(&filter).unwrap();
    eprintln!("Vulkan adapter = {}", vulkan.device_name());
    let mut exact = 0;
    let mut total = 0;
    for scale in [1.0, 1.5] {
        for sample in [
            Sample::Box(Color::RED),
            Sample::Box(Color::BLUE),
            Sample::Rounded,
            Sample::Text,
            Sample::Controls,
        ] {
            let scene = scene(sample, 600.0, 151.0, scale);
            let width = scene.viewport().physical_width() as usize;
            let cpu = reference(&scene);
            let pixels = vulkan.render_rgba(&scene).unwrap();
            let delta = compare(&cpu, &pixels, width);
            total += 1;
            exact += usize::from(delta.pixels == 0);
            eprintln!(
                "{sample:?} scale={scale} of {} pixels: {delta:?}",
                cpu.len() / 4
            );
            if matches!(sample, Sample::Controls) {
                let direct = vulkan.direct_control_sample(&scene).unwrap();
                eprintln!("unadjusted controls {:?}", compare(&cpu, &direct, width));
                edges::report(&cpu, &direct, width);
            }
            if matches!(sample, Sample::Rounded | Sample::Controls) {
                edges::report(&cpu, &pixels, width);
            }
            assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
            assert!(pixels.chunks_exact(4).any(|p| p != [255; 4]));
            assert!(pixels.chunks_exact(4).any(|p| p == [255; 4]));
            // Integer-aligned opaque boxes exercise color, orientation,
            // partial replay, and the rounded-up final scanline exactly.
            // The viewport controls use aliased fills. Missing a single
            // edge row on the arrow should fail the comparison.
            if matches!(sample, Sample::Box(_) | Sample::Controls) {
                assert_eq!(delta, Difference::default());
            }
            let repeated = vulkan.render_rgba(&scene).unwrap();
            assert_eq!(compare(&pixels, &repeated, width), Difference::default());
        }
    }
    eprintln!("Vulkan versus CPU: {exact}/{total} pictures exactly equal");
}

#[test]
fn overlay_order_clipping_and_removal_do_not_dirty_the_document() {
    let scene = scene(Sample::Box(Color::RED), 120.0, 80.0, 1.0);
    let mut compositor = Compositor::new(RasterDevice::default());
    check(&mut compositor, &scene);
    let bottom = WindowOverlay::new((-1, 0), (3, 1), &[0, 0, 255, 255].repeat(3)).unwrap();
    let top = WindowOverlay::new((1, 0), (1, 1), &[0, 255, 0, 255]).unwrap();
    assert!(WindowOverlay::new((1, 0), (2, 1), &[0; 4]).is_err());
    assert_eq!(
        compositor
            .draw_with_overlays(&scene, &[bottom, top])
            .unwrap(),
        None
    );
    let visible = frame_from_surface(&scene, compositor.device.frame.as_mut().unwrap()).unwrap();
    assert_eq!(
        &visible.pixels[..12],
        &[0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255]
    );
    assert_eq!(check(&mut compositor, &scene), None);
}
