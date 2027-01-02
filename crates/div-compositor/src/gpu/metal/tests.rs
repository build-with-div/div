//! Metal is part of macOS, so unlike the Vulkan diagnostic this needs no
//! driver of its own. It draws off the screen and opens no window.

use super::*;
use crate::gpu::tests::{compare, reference, scene, Difference, Sample};
use div_style::Color;

struct Offscreen {
    frame: Option<Surface>,
    context: Context,
}

impl Device for Offscreen {
    fn name(&self) -> &str {
        &self.context.name
    }
    fn lost(&mut self) -> bool {
        self.context.lost()
    }
    fn resize(&mut self, target: Target) -> Result<(), String> {
        self.frame = Some(self.context.surface(target)?);
        Ok(())
    }
    fn document_surface(&mut self, target: Target) -> Result<Surface, String> {
        self.context.surface(target)
    }
    fn begin_frame(&mut self) -> Result<&mut Surface, String> {
        self.frame.as_mut().ok_or("no target".into())
    }
    fn present(&mut self) -> Result<(), String> {
        let skia = &mut self.context.skia;
        skia.flush(None);
        if !skia.submit(gpu::SyncCpu::No) || skia.oomed() || self.lost() {
            return Err("submission failed".into());
        }
        Ok(())
    }
}

fn draw(compositor: &mut Compositor<Offscreen>, scene: &SceneSnapshot) -> Vec<u8> {
    compositor.draw(scene).unwrap();
    let surface = compositor.device.frame.as_mut().unwrap();
    let info = surface.image_info().with_color_type(ColorType::RGBA8888);
    let stride = surface.width() as usize * 4;
    let mut pixels = vec![0; stride * surface.height() as usize];
    assert!(surface.read_pixels(&info, &mut pixels, stride, (0, 0)));
    pixels
}

/// The pictures of `vulkan_offscreen_pictures`, with the same conditions.
#[test]
fn metal_offscreen_pictures() {
    let mut context = Context::new().unwrap();
    // What the worker draws ahead of a window must not change its frames.
    context
        .prime(&scene(Sample::Text, 600.0, 151.0, 1.5))
        .unwrap();
    let mut metal = Compositor::new(Offscreen {
        frame: None,
        context,
    });
    eprintln!("Metal device = {}", metal.device.name());
    for scale in [1.0, 1.5, 2.0] {
        for sample in [
            Sample::Box(Color::RED),
            Sample::Box(Color::BLUE),
            Sample::Rounded,
            Sample::Text,
            Sample::Controls,
        ] {
            let scene = scene(sample, 600.0, 151.0, scale);
            let width = scene.viewport().physical_width() as usize;
            let pixels = draw(&mut metal, &scene);
            let delta = compare(&reference(&scene), &pixels, width);
            eprintln!("{sample:?} scale={scale}: {delta:?}");
            assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
            assert!(pixels.chunks_exact(4).any(|p| p != [255; 4]));
            assert!(pixels.chunks_exact(4).any(|p| p == [255; 4]));
            // Opaque boxes on whole pixels and the aliased controls have no
            // edge that the card could shade differently.
            if matches!(sample, Sample::Box(_) | Sample::Controls) {
                assert_eq!(delta, Difference::default());
            }
            assert_eq!(draw(&mut metal, &scene), pixels, "{sample:?} again");
        }
    }
}

#[test]
fn a_virtual_card_is_named() {
    assert!(is_virtual("Apple Paravirtual device"));
    assert!(!is_virtual("Apple M1"));
}
