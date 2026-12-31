//! T2 for RFC 0006 A3: the real present code on real surfaces and contexts.
//!
//! Every case opens a window, so the test is ignored by default. Run it on
//! a desktop with
//! `cargo test --package div-platform --features <linux|windows> --lib
//! present_tests -- --ignored --nocapture`. winit allows one event loop per
//! process, so all cases run in one test, on the test's own thread
//! (`with_any_thread`). This is `cfg(test)` code calling private functions:
//! evidence about the present code, not about a shipped build.
//!
//! Auto always opens on software. The runtime recovery test explicitly
//! creates an OpenGL presenter, then puts it under automatic recovery
//! before injecting a present error. DIV_T2_EXPECT requires the named
//! cases. The alias auto accepts either Auto case.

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
    scale: f64,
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
        viewport: ViewportMetrics::from_physical_size(width, height, scale).unwrap(),
        stride,
        pixels: pixels.into(),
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
    covered: Vec<&'static str>,
    done: bool,
}

/// Every case this test knows.
const CASES: [&str; 4] = ["software", "opengl", "auto-runtime", "auto-creation"];

impl Cases {
    fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
        backend: BackendPreference,
        frames: &Rc<RefCell<VecDeque<SoftwareFrame>>>,
        backends: &Rc<RefCell<Vec<BackendPreference>>>,
    ) -> Result<(WindowState, BackendStatus), PlatformError> {
        self.open_sized(event_loop, display, backend, frames, backends, (320., 200.))
    }

    fn open_sized(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
        backend: BackendPreference,
        frames: &Rc<RefCell<VecDeque<SoftwareFrame>>>,
        backends: &Rc<RefCell<Vec<BackendPreference>>>,
        (width, height): (f64, f64),
    ) -> Result<(WindowState, BackendStatus), PlatformError> {
        let options = WindowOptions {
            title: "Div present test (RFC 0006 A3 T2)".into(),
            width,
            height,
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
        Ok((state, status))
    }

    fn missing(&mut self, case: &str, reason: String) {
        self.report.push(format!("MISSING {case}: {reason}"));
    }

    fn covered(&mut self, case: &'static str) {
        self.report.push(format!("covered {case}"));
        self.covered.push(case);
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
    /// After each present the next buffer is read back at its age: by
    /// softbuffer's contract it holds the frame presented that many presents
    /// ago (1 with one buffer, as on Win32 and X11; more with a pool). Where any buffer comes back at age 1, every frame must be
    /// read back.
    fn software(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        let frames = Rc::default();
        let backends = Rc::default();
        let (mut state, _) = self.open(
            event_loop,
            display,
            BackendPreference::Software,
            &frames,
            &backends,
        )?;
        // Exercise the fallback surface even on a display large
        // enough for direct Win32 bands. Test those separately.
        #[cfg(target_os = "windows")]
        if let Some(Presenter::Software { bands, .. }) = state.presenter.as_mut() {
            *bands = None;
        }
        let mut checked = 0;
        let mut presented: Vec<SoftwareFrame> = Vec::new();
        let mut ages = Vec::new();
        let size = state.window.inner_size();
        let (width, height) = (size.width, size.height);
        self.report.push(format!(
            "software: window {width}x{height} at scale {}, {:?}",
            state.scale_factor,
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
            let next = test_frame(width, height, state.scale_factor, n as u32 + 1, damage);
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
            presented.push(next.clone());
            let Some(Presenter::Software { surface, .. }) = state.presenter.as_mut() else {
                return Err(PlatformError::Presentation("presenter changed".into()));
            };
            let buffer = surface
                .buffer_mut()
                .map_err(|error| PlatformError::Presentation(error.to_string()))?;
            let age = buffer.age();
            ages.push(age);
            let line = format!(
                "software frame {n}: age {age_before} before, {age} after, {} present",
                if partial { "partial" } else { "full" }
            );
            let ago = usize::from(age);
            if (1..=presented.len()).contains(&ago) {
                // The frame presented `age` presents ago.
                let shown = &presented[presented.len() - ago];
                let equal = buffer[..] == expected_0rgb(shown)[..];
                self.check(
                    format!("{line}: buffer equals the frame presented {age} presents ago"),
                    equal,
                );
                checked += 1;
            } else if age == 0 {
                self.report.push(format!(
                    "     {line}: the buffer's contents are unknown (age 0), not checked"
                ));
            } else {
                self.check(
                    format!("{line}: age within the {} presents", presented.len()),
                    false,
                );
            }
            drop(buffer);
            let expect_partial =
                n > 0 && matches!(next.damage, Some(_)) && *present_damage_of(&state);
            self.check(
                format!("software frame {n}: partial={partial} as expected"),
                partial == expect_partial,
            );
        }
        let frames_run = ages.len();
        self.report.push(format!(
            "software: {checked} of {frames_run} buffers read back after a present, ages {ages:?}"
        ));
        if ages.contains(&1) {
            self.check(
                format!("software: every frame read back ({checked} of {frames_run})"),
                checked == frames_run,
            );
        }
        if checked == 0 {
            self.missing("software", "no presented buffer could be read back".into());
        } else {
            self.covered("software");
        }
        #[cfg(target_os = "windows")]
        {
            drop(state);
            self.win32_updates(event_loop, display)?;
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn win32_updates(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        let frames = Rc::default();
        let backends = Rc::default();
        let (mut state, _) = self.open_sized(
            event_loop,
            display,
            BackendPreference::Software,
            &frames,
            &backends,
            (720., 480.),
        )?;
        let size = state.window.inner_size();
        let (w, h) = (size.width, size.height);
        let corner = DamageRect {
            x: w - 3,
            y: h - 4,
            width: 99,
            height: 99,
        };
        let center = DamageRect {
            x: w / 2,
            y: h / 2,
            width: 15,
            height: 9,
        };
        let whole = DamageRect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        for (i, damage) in [
            Some(vec![corner]),
            Some(vec![center, corner]),
            Some(vec![]),
            None,
            Some(vec![whole]),
            Some(vec![whole]),
            Some(vec![center]),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 5 {
                // A failed transfer may have updated only part of the
                // window. The full fallback must cover all of it now.
                if let Some(Presenter::Software {
                    bands: Some(bands), ..
                }) = state.presenter.as_mut()
                {
                    bands.fail_after_band = true;
                }
            }
            let frame = test_frame(w, h, state.scale_factor, 21 + i as u32, damage);
            frames.borrow_mut().push_back(frame.clone());
            state.redraw(display, Instant::now())?;
            let Some(Presenter::Software { surface, bands, .. }) = state.presenter.as_mut() else {
                return Err(PlatformError::Presentation(
                    "software presenter lost".into(),
                ));
            };
            if i < 5 {
                self.check(
                    format!("Win32 frame {i}: used bounded bands"),
                    bands.as_ref().is_some_and(|b| b.wrote_in_bands(w, h)),
                );
            } else {
                self.check(
                    format!("Win32 frame {i}: switched to the surface"),
                    bands.is_none(),
                );
                let pixels = surface
                    .buffer_mut()
                    .map_err(|e| PlatformError::Presentation(e.to_string()))?;
                self.check(
                    format!("Win32 frame {i}: surface filled in full"),
                    pixels.age() == 1 && pixels[..] == expected_0rgb(&frame)[..],
                );
            }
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
            Ok((state, _)) => state,
            Err(error) => {
                self.missing("opengl", format!("no OpenGL context ({error})"));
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
            let next = test_frame(width, height, state.scale_factor, 10 + n as u32, damage);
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
        self.covered("opengl");
        Ok(())
    }

    /// Verify the full first copy both at startup and after a real GL
    /// presentation failure, regardless of the initial frame damage.
    fn auto_fallback(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
    ) -> Result<(), PlatformError> {
        self.auto_case(event_loop, display, BackendPreference::Auto)?;
        self.auto_case(event_loop, display, BackendPreference::OpenGl)
    }

    fn auto_case(
        &mut self,
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
        initial: BackendPreference,
    ) -> Result<(), PlatformError> {
        let frames: Rc<RefCell<VecDeque<SoftwareFrame>>> = Rc::default();
        let backends: Rc<RefCell<Vec<BackendPreference>>> = Rc::default();
        let (mut state, status) = match self.open(event_loop, display, initial, &frames, &backends)
        {
            Ok(opened) => opened,
            Err(error) if initial == BackendPreference::OpenGl => {
                self.missing("auto-runtime", format!("no OpenGL context ({error})"));
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let size = state.window.inner_size();
        let (width, height) = (size.width, size.height);
        let case = if initial == BackendPreference::OpenGl {
            assert!(matches!(state.presenter, Some(Presenter::OpenGl(_))));
            assert_eq!(status.active, BackendPreference::OpenGl);
            // Exercise the existing automatic recovery policy separately
            // from backend selection, which no longer opens GL for Auto.
            state.options.backend = BackendPreference::Auto;
            // A frame without its last row makes OpenGL's present fail. One of
            // the wrong size would not: it is drawn again as a late resize.
            let mut short = test_frame(width, height, state.scale_factor, 20, None);
            short.pixels = short.pixels[..short.stride * (height as usize - 1)]
                .to_vec()
                .into();
            frames.borrow_mut().push_back(short);
            state.redraw(display, Instant::now())?;
            let fell_back = matches!(state.presenter, Some(Presenter::Software { .. }))
                && backends.borrow().last() == Some(&BackendPreference::Software);
            self.check(
                "auto-runtime: an OpenGL present error falls back to software".into(),
                fell_back,
            );
            if !fell_back {
                return Ok(());
            }
            "auto-runtime"
        } else {
            self.check(
                "auto-creation: software from the outset without a driver failure".into(),
                matches!(state.presenter, Some(Presenter::Software { .. }))
                    && state.is_paced()
                    && status.active == BackendPreference::Software
                    && status.fallback_reason.is_none(),
            );
            "auto-creation"
        };
        let next = test_frame(
            width,
            height,
            state.scale_factor,
            21,
            Some(some_damage(width, height)),
        );
        // Also check the first buffer of the ordinary software
        // surface after a change of backend on high-DPI displays.
        #[cfg(target_os = "windows")]
        if let Some(Presenter::Software { bands, .. }) = state.presenter.as_mut() {
            *bands = None;
        }
        let Some(Presenter::Software { history, .. }) = state.presenter.as_mut() else {
            unreachable!()
        };
        self.check(
            format!("{case}: the first software frame is presented in full"),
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
        let age = buffer.age();
        if age == 1 {
            let equal = buffer[..] == expected_0rgb(&next)[..];
            drop(buffer);
            self.check(
                format!("{case}: the first software buffer equals the frame"),
                equal,
            );
        } else {
            drop(buffer);
            self.report.push(format!(
                "     {case}: buffer age {age}, contents not checked"
            ));
        }
        self.covered(case);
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
    let expected: Vec<String> = std::env::var("DIV_T2_EXPECT")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    for name in &expected {
        assert!(
            name == "auto" || CASES.contains(&name.as_str()),
            "unknown case {name}"
        );
    }
    let event_loop = builder.build().expect("an event loop on this desktop");
    let mut cases = Cases {
        proxy: event_loop.create_proxy(),
        report: Vec::new(),
        failures: Vec::new(),
        covered: Vec::new(),
        done: false,
    };
    event_loop.run_app(&mut cases).expect("the event loop ran");
    for line in &cases.report {
        eprintln!("{line}");
    }
    eprintln!("expected: {expected:?}; covered: {:?}", cases.covered);
    assert!(cases.done, "the cases never ran");
    assert!(cases.failures.is_empty(), "failed: {:?}", cases.failures);
    let uncovered: Vec<_> = expected
        .iter()
        .filter(|name| match name.as_str() {
            "auto" => !cases.covered.iter().any(|case| case.starts_with("auto-")),
            name => !cases.covered.contains(&name),
        })
        .collect();
    assert!(uncovered.is_empty(), "expected but MISSING: {uncovered:?}");
}
