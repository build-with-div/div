//! A frame advances the document once, including on Vulkan fallback.

use super::{App, BackendPreference, Shown};
use div_compositor::SceneSnapshot;
use div_platform::SoftwareFrame;

impl App {
    pub(super) fn drawing_workload(&self) -> div_platform::WindowWorkload {
        // Observer delivery can request a turn without animating anything.
        div_platform::WindowWorkload {
            raster: self.window_raster_time,
            animation: self.document.is_animating().unwrap_or(false)
                || self.document.is_spinning()
                || self.document.has_animation_frame_callbacks()
                || self.document.image_frame_is_due()
                || self.document.has_new_video_frame(),
            scroll_generation: self.document.inner.selection_tasks.scroll_generation.get(),
        }
    }

    /// Advance the document and record it. `None` if the frame may be
    /// skipped and its callbacks left the last picture as it is.
    pub(super) fn prepare_scene(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
    ) -> Result<Option<SceneSnapshot>, String> {
        #[cfg(feature = "async")]
        self.document
            .set_background_image_decoding(true)
            .map_err(|error| error.to_string())?;
        self.document.note_frame_time(time_ms);
        self.document
            .begin_frame(time_ms)
            .map_err(|error| error.to_string())?;
        if allow_skip && self.unchanged_frame() {
            return Ok(None);
        }
        let scene = self
            .document
            .with_engine_mut(|engine| engine.scene())
            .map_err(|error| error.to_string())?;
        Ok(Some(scene))
    }

    fn finish_scene(&self, scene: &SceneSnapshot) -> Result<(), String> {
        #[cfg(feature = "async")]
        self.document
            .start_image_decodes()
            .map_err(|error| error.to_string())?;
        self.shown.set(Some(
            self.document
                .with_engine(|engine| Shown::now(engine, scene.generation()))
                .map_err(|error| error.to_string())?,
        ));
        Ok(())
    }

    pub(super) fn software_frame(
        &mut self,
        scene: &SceneSnapshot,
    ) -> Result<SoftwareFrame, String> {
        let mut compositor = self.software_compositor.borrow_mut();
        let start = std::time::Instant::now();
        let mut frame = compositor
            .render(scene)
            .map_err(|error| error.to_string())?;
        self.window_raster_time = start.elapsed();
        // What changed since the frame the last call returned (RFC 0006 A3).
        let mut damage: Option<Vec<div_platform::DamageRect>> =
            compositor.last_render_damage().map(|rects| {
                rects
                    .iter()
                    .map(|rect| div_platform::DamageRect {
                        x: rect.x,
                        y: rect.y,
                        width: rect.width,
                        height: rect.height,
                    })
                    .collect()
            });
        drop(compositor);
        let popups = self
            .document
            .overlay_popups(&mut crate::native_popup::Pixels {
                bytes: &mut frame.pixels,
                width: frame.width,
                height: frame.height,
                stride: frame.stride,
                scale: frame.viewport.device_scale_factor(),
            })
            .map_err(|error| error.to_string())?;
        let changed = self.document.note_drawn_popups(popups);
        if let Some(damage) = &mut damage {
            damage.extend(changed.into_iter().map(|(x, y, width, height)| {
                div_platform::DamageRect {
                    x,
                    y,
                    width,
                    height,
                }
            }));
        }
        self.finish_scene(scene)?;
        Ok(div_platform::SoftwareFrame {
            width: frame.width,
            height: frame.height,
            viewport: frame.viewport,
            stride: frame.stride,
            pixels: frame.pixels,
            damage,
        })
    }
}

impl App {
    pub(super) fn draw_window(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
        draw: &mut div_platform::DrawScene<'_>,
    ) -> Result<div_platform::WindowDrawing, String> {
        use div_platform::WindowDrawing;
        let Some(scene) = self.prepare_scene(time_ms, allow_skip)? else {
            return Ok(WindowDrawing::Unchanged);
        };
        let (popups, overlays) = self
            .document
            .window_overlays(scene.viewport().device_scale_factor())
            .map_err(|e| e.to_string())?;
        let Some(outcome) = draw(&scene, &overlays) else {
            // The same animation sample, canvas and video frame must survive
            // an error between recording and presentation.
            return self.software_frame(&scene).map(WindowDrawing::Software);
        };
        if outcome == div_compositor::WindowFrame::Presented {
            self.document.note_drawn_popups(popups);
            let software = self.software_compositor.get_mut();
            if software.last_presented().is_some() {
                *software = Default::default();
            }
            self.finish_scene(&scene)?;
        }
        Ok(WindowDrawing::Direct(outcome))
    }
}

pub(super) fn preference(backend: BackendPreference) -> div_platform::BackendPreference {
    let setting = std::env::var("DIV_RENDERER").ok();
    let chosen = select(backend, setting.as_deref());
    match chosen {
        div_platform::BackendPreference::Software => {
            crate::reported_error::write_stderr(&"drawing on the processor by request")
        }
        div_platform::BackendPreference::OpenGl => crate::reported_error::write_stderr(
            &"drawing on the processor with OpenGL presentation by request",
        ),
        _ => {}
    }
    chosen
}

fn select(app: BackendPreference, setting: Option<&str>) -> div_platform::BackendPreference {
    use div_platform::BackendPreference as Native;
    // macOS has no Vulkan. Metal is its way to the graphics card.
    let (card, fast_card) = if cfg!(target_os = "macos") {
        (Native::Metal, Native::Metal)
    } else {
        (Native::Vulkan, Native::VulkanHighPerformance)
    };
    match setting {
        Some("processor") => return Native::Software,
        Some("metal") if cfg!(target_os = "macos") => return Native::Metal,
        Some("vulkan") => return card,
        Some("vulkan-high-performance") => return fast_card,
        _ => {}
    }
    match app {
        BackendPreference::Auto => Native::Auto,
        BackendPreference::Vulkan => card,
        BackendPreference::VulkanHighPerformance => fast_card,
        BackendPreference::Software => Native::Software,
        BackendPreference::OpenGl => Native::OpenGl,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, WindowOptions};
    use div_compositor::WindowFrame;
    use div_platform::{BackendPreference as Native, PlatformApplication, WindowDrawing};

    #[test]
    fn environment_overrides_app_without_changing_default_processor_exports() {
        use BackendPreference::*;
        let (card, fast_card) = if cfg!(target_os = "macos") {
            (Native::Metal, Native::Metal)
        } else {
            (Native::Vulkan, Native::VulkanHighPerformance)
        };
        assert_eq!(select(Auto, None), Native::Auto);
        assert_eq!(select(Vulkan, None), card);
        assert_eq!(select(Software, None), Native::Software);
        assert_eq!(select(OpenGl, None), Native::OpenGl);
        assert_eq!(select(VulkanHighPerformance, None), fast_card);
        assert_eq!(select(Vulkan, Some("processor")), Native::Software);
        assert_eq!(select(Software, Some("vulkan")), card);
        assert_eq!(select(OpenGl, Some("vulkan-high-performance")), fast_card);
        let metal = if cfg!(target_os = "macos") {
            Native::Metal
        } else {
            Native::Software
        };
        assert_eq!(select(Software, Some("metal")), metal);
        assert_eq!(select(Software, Some("unknown")), Native::Software);
    }

    #[test]
    fn handoff_releases_cpu_pixels_and_loss_uses_the_same_recording() {
        let document = Document::new(120, 80).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        let first = app.render(0.0).unwrap();
        assert!(app.software_compositor.borrow().last_presented().is_some());
        let result = app
            .render_window(10.0, false, &mut |_, overlays| {
                assert!(overlays.is_empty());
                Some(WindowFrame::Presented)
            })
            .unwrap();
        assert!(matches!(
            result,
            WindowDrawing::Direct(WindowFrame::Presented)
        ));
        assert!(app.software_compositor.borrow().last_presented().is_none());
        assert!(!app.needs_redraw());
        let again = document.clone();
        document.request_animation_frame(move |_| {
            again.request_animation_frame(|_| panic!("fallback advanced the document twice"));
        });
        let mut generation = None;
        let result = app
            .render_window(20.0, false, &mut |scene, _| {
                generation = Some(scene.generation());
                None
            })
            .unwrap();
        let WindowDrawing::Software(frame) = result else {
            panic!("missing processor fallback")
        };
        assert_eq!(frame.pixels, first.pixels);
        assert_eq!(
            app.software_compositor.borrow().last_presented(),
            generation
        );
        assert!(app.is_animating());
    }

    #[test]
    fn a_callback_without_a_change_reaches_neither_renderer() {
        let document = Document::new(120, 80).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        app.render(0.0).unwrap();
        let tick = |app: &mut App, time| {
            app.render_window(time, true, &mut |_, _| Some(WindowFrame::Presented))
                .unwrap()
        };
        document.request_animation_frame(|_| {});
        assert!(app.has_frame_callbacks());
        assert!(matches!(tick(&mut app, 10.0), WindowDrawing::Unchanged));
        assert!(!app.has_frame_callbacks());
        document.request_animation_frame(|_| {});
        assert!(app.render_frame(20.0, true).unwrap().is_none());

        // A callback that changes the page is drawn, and so is a repaint
        // the system asks for.
        let body = document.body();
        document.request_animation_frame(move |_| {
            body.set_attribute("style", "background:red").unwrap();
        });
        assert!(matches!(
            tick(&mut app, 30.0),
            WindowDrawing::Direct(WindowFrame::Presented)
        ));
        assert!(matches!(
            app.render_window(40.0, false, &mut |_, _| Some(WindowFrame::Presented)),
            Ok(WindowDrawing::Direct(WindowFrame::Presented))
        ));
    }

    #[test]
    fn popup_state_advances_only_on_presentation() {
        let document = Document::new(400, 300).unwrap();
        let select = crate::Element::create(&document, "select").unwrap();
        let option = crate::Element::create(&document, "option").unwrap();
        option.set_text("One").unwrap();
        select.append_child(&option).unwrap();
        document.body().append_child(&select).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        select.focus().unwrap();
        app.render(0.0).unwrap();
        document
            .dispatch_key(
                crate::KeyEventType::Down,
                crate::Key::Enter,
                crate::Modifiers::NONE,
                false,
            )
            .unwrap();
        for outcome in [
            WindowFrame::Retry,
            WindowFrame::Suspended,
            WindowFrame::Presented,
        ] {
            app.render_window(10.0, false, &mut |_, overlays| {
                assert_eq!(overlays.len(), 1);
                Some(outcome)
            })
            .unwrap();
            assert_eq!(
                document.popups_need_redraw(),
                outcome != WindowFrame::Presented
            );
        }
    }
}
