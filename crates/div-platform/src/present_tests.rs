//! T2 for RFC 0006 A3: the real present code on real surfaces and contexts.
//!
//! Every case opens a window, so the test is ignored by default. Run it on
//! a desktop with
//! `cargo test --package div-platform --features <linux|windows> --lib
//! present_tests -- --ignored --nocapture`. winit allows one event loop per
//! process, so all cases run in one test, on the test's own thread
//! (`with_any_thread`). This is `cfg(test)` code calling private functions:
//! evidence about the present code, not about a shipped build.

use super::*;
use crate::{ActionRequest, BackendPreference, PlatformApplication, PlatformEvent, WindowOptions};
use div_geometry::ViewportMetrics;
use std::cell::RefCell;
use std::collections::VecDeque;
use winit::event_loop::EventLoop;

/// The application under test: renders the frames the test queues, in
/// order, and records the backends it is told about.
struct Script {
    frames: Rc<RefCell<VecDeque<SoftwareFrame>>>,
    backends: Rc<RefCell<Vec<BackendPreference>>>,
}

impl PlatformApplication for Script {
    fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
        if let PlatformEvent::BackendChanged(status) = event {
            self.backends.borrow_mut().push(status.active);
        }
        Ok(())
    }

    fn render(&mut self, _time_ms: f64) -> Result<SoftwareFrame, String> {
        self.frames
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| "no frame queued".to_string())
    }

    fn exit_requested(&self) -> bool {
        false
    }

    fn accessibility_update(&mut self) -> Result<accesskit::TreeUpdate, String> {
        Ok(empty_tree_update())
    }

    fn accessibility_action(&mut self, _request: ActionRequest) -> Result<(), String> {
        Ok(())
    }
}

/// A `width` by `height` frame whose pixels differ for every `seed`, with a
/// stride wider than a row.
fn test_frame(
    width: u32,
    height: u32,
    seed: u32,
    damage: Option<Vec<DamageRect>>,
) -> SoftwareFrame {
    let stride = width as usize * 4 + 12;
    let mut pixels = vec![0; stride * height as usize];
    for y in 0..height {
        for x in 0..width {
            let i = y as usize * stride + x as usize * 4;
            let v = x.wrapping_mul(7) ^ y.wrapping_mul(13) ^ seed.wrapping_mul(101);
            pixels[i] = v as u8;
            pixels[i + 1] = (v >> 3) as u8 ^ 0x5a;
            pixels[i + 2] = (v >> 5) as u8 ^ 0xa5;
            pixels[i + 3] = 255;
        }
    }
    SoftwareFrame {
        width,
        height,
        viewport: ViewportMetrics::from_physical_size(width, height, 1.0).unwrap(),
        stride,
        pixels,
        damage,
    }
}

/// `frame` in the software presenters' 0RGB layout, worked out here rather
/// than with `copy_frame_rects`.
fn expected_0rgb(frame: &SoftwareFrame) -> Vec<u32> {
    let mut out = Vec::with_capacity((frame.width * frame.height) as usize);
    for y in 0..frame.height as usize {
        for x in 0..frame.width as usize {
            let p = &frame.pixels[y * frame.stride + x * 4..];
            out.push(u32::from(p[2]) | (u32::from(p[1]) << 8) | (u32::from(p[0]) << 16));
        }
    }
    out
}

fn some_damage(width: u32, height: u32) -> Vec<DamageRect> {
    vec![DamageRect {
        x: width / 4,
        y: height / 4,
        width: width / 3,
        height: height / 3,
    }]
}

struct Cases {
    proxy: EventLoopProxy<UserEvent>,
    report: Vec<String>,
    failures: Vec<String>,
    done: bool,
}

impl Cases {
    fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
        backend: BackendPreference,
        frames: &Rc<RefCell<VecDeque<SoftwareFrame>>>,
        backends: &Rc<RefCell<Vec<BackendPreference>>>,
    ) -> Result<WindowState, PlatformError> {
        let options = WindowOptions {
            title: "Div present test (RFC 0006 A3 T2)".into(),
            width: 320.0,
            height: 200.0,
            backend,
            resizable: false,
            ..WindowOptions::default()
        };
        let script = Script {
            frames: frames.clone(),
            backends: backends.clone(),
        };
        let (state, status) = WindowState::open(
            event_loop,
            display,
            &self.proxy,
            crate::WindowId(1),
            options,
            Box::new(script),
        )?;
        backends.borrow_mut().push(status.active);
        Ok(state)
    }

    fn check(&mut self, name: String, ok: bool) {
        self.report
            .push(format!("{} {name}", if ok { "ok  " } else { "FAIL" }));
        if !ok {
            self.failures.push(name);
        }
    }

    /// Software: whatever the buffer held, after `present_software` it holds
    /// the whole frame; the present is partial only at age 1 with damage.
    fn software(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        let frames = Rc::default();
        let backends = Rc::default();
        let mut state = self.open(
            event_loop,
            display,
            BackendPreference::Software,
            &frames,
            &backends,
        )?;
        let size = state.window.inner_size();
        let (width, height) = (size.width, size.height);
        self.report.push(format!(
            "software: window {width}x{height}, {:?}",
            state.window.window_handle().map(|handle| handle.as_raw())
        ));
        let damages = [
            None,
            Some(some_damage(width, height)),
            Some(Vec::new()),
            Some(vec![DamageRect {
                x: width - 3,
                y: height - 3,
                width: 50,
                height: 50,
            }]),
            Some(some_damage(width, height)),
        ];
        for (n, damage) in damages.into_iter().enumerate() {
            let next = test_frame(width, height, n as u32 + 1, damage);
            let Some(Presenter::Software {
                surface,
                history,
                present_damage,
                ..
            }) = state.presenter.as_mut()
            else {
                return Err(PlatformError::Presentation(
                    "not a software presenter".into(),
                ));
            };
            let partial = *present_damage && history.region(&next, 1).is_some();
            // Fill the buffer with a value no frame has and drop it unpresented.
            surface
                .resize(
                    NonZeroU32::new(width).unwrap(),
                    NonZeroU32::new(height).unwrap(),
                )
                .map_err(|error| PlatformError::Presentation(error.to_string()))?;
            let age_before = {
                let mut buffer = surface
                    .buffer_mut()
                    .map_err(|error| PlatformError::Presentation(error.to_string()))?;
                buffer.fill(0xff00_dead);
                buffer.age()
            };
            frames.borrow_mut().push_back(next.clone());
            state.redraw(display, Instant::now())?;
            let Some(Presenter::Software { surface, .. }) = state.presenter.as_mut() else {
                return Err(PlatformError::Presentation("presenter changed".into()));
            };
            let buffer = surface
                .buffer_mut()
                .map_err(|error| PlatformError::Presentation(error.to_string()))?;
            let age = buffer.age();
            let line = format!(
                "software frame {n}: age {age_before} before, {age} after, {} present",
                if partial { "partial" } else { "full" }
            );
            if age == 1 {
                let equal = buffer[..] == expected_0rgb(&next)[..];
                self.check(format!("{line}: buffer equals the frame"), equal);
            } else {
                self.report.push(format!(
                    "MISSING {line}: the buffer is not the presented one, contents not checkable"
                ));
            }
            drop(buffer);
            let expect_partial =
                n > 0 && matches!(next.damage, Some(_)) && *present_damage_of(&state);
            self.check(
                format!("software frame {n}: partial={partial} as expected"),
                partial == expect_partial,
            );
        }
        Ok(())
    }

    /// OpenGL: after `draw`, before the swap, the back buffer holds the whole
    /// frame every time, whatever its damage.
    fn opengl(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        let frames = Rc::default();
        let backends = Rc::default();
        let mut state = match self.open(
            event_loop,
            display,
            BackendPreference::OpenGl,
            &frames,
            &backends,
        ) {
            Ok(state) => state,
            Err(error) => {
                self.report
                    .push(format!("MISSING opengl: no context ({error})"));
                return Ok(());
            }
        };
        let size = state.window.inner_size();
        let Some(Presenter::OpenGl(presenter)) = state.presenter.as_mut() else {
            return Err(PlatformError::Presentation(
                "not an OpenGL presenter".into(),
            ));
        };
        let (width, height) = (size.width, size.height);
        let damages = [
            None,
            Some(some_damage(width, height)),
            Some(Vec::new()),
            Some(some_damage(width, height)),
        ];
        for (n, damage) in damages.into_iter().enumerate() {
            let next = test_frame(width, height, 10 + n as u32, damage);
            presenter.draw(&next, size)?;
            let mut read = vec![0u8; (width * height * 4) as usize];
            // SAFETY: `draw` left this window's context current; `read` holds
            // width x height tightly packed RGBA pixels.
            let strings = unsafe {
                gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
                gl::ReadPixels(
                    0,
                    0,
                    width as i32,
                    height as i32,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    read.as_mut_ptr().cast(),
                );
                if n == 0 {
                    [gl::VENDOR, gl::RENDERER, gl::VERSION]
                        .map(|name| {
                            let s = gl::GetString(name);
                            if s.is_null() {
                                String::new()
                            } else {
                                std::ffi::CStr::from_ptr(s.cast())
                                    .to_string_lossy()
                                    .into_owned()
                            }
                        })
                        .join(" / ")
                } else {
                    String::new()
                }
            };
            if n == 0 {
                self.report
                    .push(format!("opengl: window {width}x{height}, {strings}"));
            }
            // ReadPixels starts at the bottom row; the quad shows frame row 0 at the top.
            let mut differing = 0;
            for y in 0..height as usize {
                let row = (height as usize - 1 - y) * width as usize * 4;
                for x in 0..width as usize {
                    let p = &next.pixels[y * next.stride + x * 4..];
                    let q = &read[row + x * 4..];
                    if p[..3] != q[..3] {
                        differing += 1;
                    }
                }
            }
            self.check(
                format!(
                    "opengl frame {n}: back buffer equals the frame ({differing} pixels differ)"
                ),
                differing == 0,
            );
            presenter
                .surface
                .swap_buffers(&presenter.context)
                .map_err(|error| PlatformError::Presentation(error.to_string()))?;
        }
        Ok(())
    }

    /// `Auto`: an OpenGL error falls back to software, and the first software
    /// frame after it is a full copy and a full present.
    fn auto_fallback(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        let frames: Rc<RefCell<VecDeque<SoftwareFrame>>> = Rc::default();
        let backends: Rc<RefCell<Vec<BackendPreference>>> = Rc::default();
        let mut state = self.open(
            event_loop,
            display,
            BackendPreference::Auto,
            &frames,
            &backends,
        )?;
        if !matches!(state.presenter, Some(Presenter::OpenGl(_))) {
            self.report
                .push("MISSING auto fallback: Auto did not start on OpenGL".into());
            return Ok(());
        }
        let size = state.window.inner_size();
        let (width, height) = (size.width, size.height);
        // A frame of the wrong size makes OpenGL's present fail after render.
        frames
            .borrow_mut()
            .push_back(test_frame(width + 1, height, 20, None));
        state.redraw(display, Instant::now())?;
        let fell_back = matches!(state.presenter, Some(Presenter::Software { .. }))
            && backends.borrow().last() == Some(&BackendPreference::Software);
        self.check(
            "auto: an OpenGL present error falls back to software".into(),
            fell_back,
        );
        if !fell_back {
            return Ok(());
        }
        let next = test_frame(width, height, 21, Some(some_damage(width, height)));
        let Some(Presenter::Software { history, .. }) = state.presenter.as_mut() else {
            unreachable!()
        };
        self.check(
            "auto: the first software frame after the fallback is presented in full".into(),
            history.region(&next, 1).is_none(),
        );
        frames.borrow_mut().push_back(next.clone());
        state.redraw(display, Instant::now())?;
        let Some(Presenter::Software { surface, .. }) = state.presenter.as_mut() else {
            unreachable!()
        };
        let buffer = surface
            .buffer_mut()
            .map_err(|error| PlatformError::Presentation(error.to_string()))?;
        if buffer.age() == 1 {
            let equal = buffer[..] == expected_0rgb(&next)[..];
            self.check(
                "auto: the first software buffer equals the frame".into(),
                equal,
            );
        } else {
            self.report.push(format!(
                "MISSING auto: buffer age {}, contents not checkable",
                buffer.age()
            ));
        }
        Ok(())
    }
}

fn present_damage_of(state: &WindowState) -> &bool {
    match state.presenter.as_ref() {
        Some(Presenter::Software { present_damage, .. }) => present_damage,
        _ => &false,
    }
}

impl ApplicationHandler<UserEvent> for Cases {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.done {
            return;
        }
        self.done = true;
        let display = event_loop.owned_display_handle();
        self.report.push(format!(
            "T2 RFC 0006 A3, {} {}, not a shipped package",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
        for (name, result) in [
            (
                "software",
                Cases::software
                    as fn(
                        &mut Cases,
                        &ActiveEventLoop,
                        &OwnedDisplayHandle,
                    ) -> Result<(), PlatformError>,
            ),
            ("opengl", Cases::opengl),
            ("auto", Cases::auto_fallback),
        ]
        .map(|(name, case)| (name, case(self, event_loop, &display)))
        {
            if let Err(error) = result {
                self.check(format!("{name}: {error}"), false);
            }
        }
        event_loop.exit();
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window: winit::window::WindowId,
        _event: WindowEvent,
    ) {
    }
}

#[test]
#[ignore = "opens windows: run with --ignored on a desktop (RFC 0006 A3 T2)"]
fn present_functions_on_real_surfaces() {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(target_os = "windows")]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    #[cfg(target_os = "linux")]
    winit::platform::x11::EventLoopBuilderExtX11::with_any_thread(&mut builder, true);
    let event_loop = builder.build().expect("an event loop on this desktop");
    let mut cases = Cases {
        proxy: event_loop.create_proxy(),
        report: Vec::new(),
        failures: Vec::new(),
        done: false,
    };
    event_loop.run_app(&mut cases).expect("the event loop ran");
    for line in &cases.report {
        eprintln!("{line}");
    }
    assert!(cases.done, "the cases never ran");
    assert!(cases.failures.is_empty(), "failed: {:?}", cases.failures);
}
