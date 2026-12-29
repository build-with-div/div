//! Drive one real presenter. Only the probe adds the exit deadline.

use crate::counters::mark;
use div::App;
use div_platform::{
    BackendPreference, PlatformApplication, PlatformEvent, SoftwareFrame, WindowOptions,
};
use std::time::{Duration, Instant};

struct Probe {
    app: App,
    end: Instant,
    presented: u64,
    turns: u64,
}

pub fn run(app: App, width: f64, height: f64, software: bool) {
    let options = WindowOptions {
        title: "Div startup measurement".to_owned(),
        width,
        height,
        backend: if software {
            BackendPreference::Software
        } else {
            BackendPreference::Auto
        },
        ..Default::default()
    };
    let probe = Probe {
        app,
        end: Instant::now() + Duration::from_secs(15),
        presented: 0,
        turns: 0,
    };
    #[cfg(feature = "startup-timing")]
    div_platform::startup::OBSERVER.set(mark).unwrap();
    mark("loop");
    div_platform::run(probe, options).unwrap();
}

impl PlatformApplication for Probe {
    fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
        match &event {
            PlatformEvent::BackendChanged(status) => {
                mark("shown");
                println!("backend {:?}", status.active);
            }
            PlatformEvent::Presented { frame_number, .. } => {
                self.presented = *frame_number;
                if *frame_number == 1 {
                    mark("presented");
                    self.end = Instant::now() + Duration::from_secs(2);
                }
            }
            _ => {}
        }
        self.app.event(event)
    }

    fn render(&mut self, time_ms: f64) -> Result<SoftwareFrame, String> {
        if self.presented == 0 {
            mark("drawing");
        }
        let frame = self.app.render(time_ms)?;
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

    fn exit_requested(&self) -> bool {
        if Instant::now() >= self.end {
            mark("idle");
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
        self.app.is_animating()
    }
    fn is_settled(&self) -> bool {
        self.app.is_settled()
    }
    fn needs_redraw(&self) -> bool {
        self.app.needs_redraw()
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
