//! Drive one real presenter. Only the probe adds the exit deadline.

use crate::counters::mark;
#[path = "activity.rs"]
mod activity;
#[path = "../drawing_bench/hover.rs"]
mod hover;
use div::App;
use div_platform::{
    BackendPreference, PlatformApplication, PlatformEvent, SoftwareFrame, WindowOptions,
};
use std::time::{Duration, Instant};

struct Probe {
    app: App,
    activity: activity::Activity,
    end: Instant,
    reported: std::cell::Cell<bool>,
    presented: u64,
    turns: u64,
    animate: bool,
    started: Option<Instant>,
    last_software: Option<(Instant, u64)>,
    vulkan: bool,
}

pub fn run(app: App, width: f64, height: f64, software: bool) {
    let options = WindowOptions {
        title: "Div startup measurement".to_owned(),
        width,
        height,
        backend: if software {
            BackendPreference::Software
        } else if std::env::args().any(|arg| arg == "--vulkan") {
            BackendPreference::Vulkan
        } else {
            BackendPreference::Auto
        },
        ..Default::default()
    };
    let probe = Probe {
        activity: activity::Activity::new(app.document()),
        app,
        end: Instant::now() + Duration::from_secs(15),
        reported: std::cell::Cell::new(false),
        presented: 0,
        turns: 0,
        animate: std::env::args().any(|arg| arg == "--animate"),
        started: None,
        last_software: None,
        vulkan: false,
    };
    #[cfg(feature = "startup-timing")]
    div_platform::startup::OBSERVER
        .set(activity::observe)
        .unwrap();
    mark("loop");
    div_platform::run(probe, options).unwrap();
    if std::env::args().any(|a| a == "--release-driver") {
        mark("closed");
        std::thread::sleep(Duration::from_secs(1));
        mark("released");
    }
}

impl PlatformApplication for Probe {
    fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
        match &event {
            PlatformEvent::StatusChanged(status) => self.activity.status(status.minimized),
            PlatformEvent::BackendChanged(status) => {
                if self.presented == 0 {
                    assert_eq!(status.active, BackendPreference::Software);
                    if !std::env::args().any(|arg| arg == "--hidden-window") {
                        mark("shown");
                    }
                } else if (self.animate || self.activity.scrolling())
                    && status.active == BackendPreference::Vulkan
                {
                    if let Some((last, _)) = self.last_software {
                        println!("handoff_gap_ms={:.3}", last.elapsed().as_secs_f64() * 1000.);
                    }
                }
                self.vulkan = status.active == BackendPreference::Vulkan;
                println!("backend {:?}", status.active);
            }
            PlatformEvent::Presented { frame_number, .. } => {
                self.presented = *frame_number;
                if !self.vulkan {
                    let now = Instant::now();
                    self.started.get_or_insert(now);
                    self.last_software = Some((now, *frame_number));
                }
                if *frame_number == 1 {
                    mark("presented");
                    self.activity.first(self.app.document());
                    self.end = Instant::now() + Duration::from_secs(2);
                }
            }
            _ => {}
        }
        self.app.event(event)
    }

    #[cfg(any(target_os = "macos", windows))]
    fn window_recording(&self) -> Option<div_compositor::SceneSnapshot> {
        self.app.window_recording()
    }

    fn window_workload(&self) -> Option<div_platform::WindowWorkload> {
        self.app.window_workload()
    }

    fn render(&mut self, time_ms: f64) -> Result<SoftwareFrame, String> {
        if self.presented == 0 {
            mark("drawing");
        }
        self.activity.drawing(self.presented);
        let frame = self.app.render(time_ms)?;
        self.activity.sample(self.app.document());
        if self.activity.scrolling() && self.presented <= 16 {
            let cost = self.app.window_workload().unwrap();
            let area = frame.damage.as_ref().map(|rects| {
                rects
                    .iter()
                    .map(|r| u64::from(r.width) * u64::from(r.height))
                    .sum::<u64>()
            });
            println!(
                "scroll frame={} us={} damage={area:?}",
                self.presented,
                cost.raster.as_micros()
            );
        }
        if self.presented == 0 {
            mark("picture");
            println!(
                "frame {}x{} scale={}",
                frame.width,
                frame.height,
                frame.viewport.device_scale_factor()
            );
        }
        Ok(frame)
    }

    fn render_window(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
        draw: &mut div_platform::DrawScene<'_>,
    ) -> Result<div_platform::WindowDrawing, String> {
        if !self.vulkan {
            mark("switching");
        }
        self.activity.drawing(self.presented);
        self.app.render_window(time_ms, allow_skip, draw)
    }

    fn exit_requested(&self) -> bool {
        if Instant::now() >= self.end {
            // The loop checks for exit from more than one callback.
            if self.reported.replace(true) {
                return true;
            }
            mark("idle");
            self.activity.check(self.presented, self.vulkan);
            assert!(
                self.presented > 0,
                "no picture presented before the deadline"
            );
            if let (Some(first), Some((last, count))) = (self.started, self.last_software) {
                println!(
                    "software_frames={count} span_ms={:.3} vulkan={}",
                    (last - first).as_secs_f64() * 1000.,
                    self.vulkan
                );
            }
            #[cfg(target_arch = "x86_64")]
            crate::pages::report();
            println!(
                "presentations={} event_turns={}",
                self.presented, self.turns
            );
            true
        } else {
            self.app.exit_requested()
        }
    }

    fn next_wakeup(&mut self) -> Option<Instant> {
        Some(
            self.app
                .next_wakeup()
                .map_or(self.end, |at| at.min(self.end)),
        )
    }

    fn dispatch_pending_events(&mut self) -> Result<bool, String> {
        self.turns += 1;
        self.app.dispatch_pending_events()
    }

    fn is_animating(&self) -> bool {
        self.animate || self.activity.scrolling() || self.app.is_animating()
    }
    fn is_settled(&self) -> bool {
        self.app.is_settled()
    }
    fn needs_redraw(&self) -> bool {
        self.app.needs_redraw() || self.activity.needs_frame(self.presented)
    }
    fn accessibility_requested(&mut self) -> Result<(), String> {
        mark("accessibility");
        self.app.accessibility_requested()
    }
    fn accessibility_changed(&self) -> bool {
        self.app.accessibility_changed()
    }
    fn accessibility_update(&mut self) -> Result<accesskit::TreeUpdate, String> {
        self.app.accessibility_update()
    }
    fn accessibility_action(&mut self, request: accesskit::ActionRequest) -> Result<(), String> {
        self.app.accessibility_action(request)
    }
}
