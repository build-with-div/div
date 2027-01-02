//! What a window's app costs without opening the window: the first frame,
//! one text change and scrolling in a page of 10,000 nodes, pointer moves,
//! the wake-ups of an idle app, and its memory.
//!
//! Run it in release with the platform's feature:
//! `cargo run --release -p divui --features windows --example window_costs
//! [-- --idle SECONDS] [--json FILE]`, or `linux` on Linux, `macos` on macOS.
//! On macOS, /bin/ps reads this process's current resident size between
//! timing samples. The example drives the app through the calls the native
//! event loop makes, in the loop's order.
//! What the system does with a finished frame, such as an upload to the
//! graphics card, is not in the times. It is a measurement, not a test:
//! the times depend on the machine and on what else runs there.

#[cfg(any(test, all(feature = "macos", target_os = "macos")))]
#[path = "window_costs/macos.rs"]
mod macos;

#[cfg(not(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
)))]
fn main() {
    eprintln!("window_costs needs the `linux`, `macos` or `windows` feature of its platform");
    std::process::exit(2);
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
fn main() {
    costs::run();
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod costs {
    #[cfg(target_os = "macos")]
    use super::macos::memory;
    use div::prelude::*;
    use div::stylesheet;
    use div_platform::{PlatformApplication, PlatformEvent, PointerButton, PointerPhase};
    use std::time::{Duration, Instant};

    /// A window of 1280 by 900 CSS pixels.
    const SIZE: (f64, f64) = (1280.0, 900.0);
    /// Each row is five nodes: the row, two elements and their texts.
    const ROWS: u32 = 2_000;
    const FRAME: Duration = Duration::from_micros(16_667);

    stylesheet!(look {
        body { margin: 0; font-family: sans-serif; }
        ul { margin: 0; padding: 0; list-style: none; }
        li { display: flex; gap: 8px; padding: 4px 8px; border-bottom: 1px solid #ddd; }
        li:hover { background-color: #eee; }
        li span { flex: 1; color: #222; }
        li button { color: #a00; }
        .plain { height: 100%; }
        .turning { width: 40px; height: 40px; background-color: #07c; animation: turn 1s linear infinite; }
        .far { margin-top: 4000px; }
        @keyframes turn { to { transform: rotate(360deg); } }
    });

    /// The results, in the order they were taken.
    struct Report(Vec<(String, f64)>);

    impl Report {
        fn add(&mut self, name: &str, value: f64) {
            println!("{name:<44}{value:>12.3}");
            self.0.push((name.to_owned(), value));
        }

        /// The median and the 95th percentile of `times`, in milliseconds.
        fn times(&mut self, name: &str, mut times: Vec<f64>) {
            times.sort_by(f64::total_cmp);
            self.add(&format!("{name}, median ms"), times[times.len() / 2]);
            self.add(&format!("{name}, p95 ms"), times[times.len() * 95 / 100]);
        }

        fn json(&self) -> String {
            let rows: Vec<String> = self
                .0
                .iter()
                .map(|(name, value)| format!("  \"{name}\": {value:.4}"))
                .collect();
            format!("{{\n{}\n}}\n", rows.join(",\n"))
        }
    }

    fn milliseconds(start: Instant) -> f64 {
        start.elapsed().as_secs_f64() * 1000.0
    }

    fn page(text: Signal<String>) -> ViewNode {
        view! {
            <ul>
                {For(
                    move || (0..ROWS).collect::<Vec<u32>>(),
                    |id| *id,
                    move |id| {
                        if id == 5 {
                            view! {
                                <li>
                                    <span>{DynChild(move || text.get())}</span>
                                    <button>"Delete"</button>
                                </li>
                            }
                        } else {
                            view! {
                                <li>
                                    <span>{format!("Row number {id}")}</span>
                                    <button>"Delete"</button>
                                </li>
                            }
                        }
                    },
                )}
            </ul>
        }
    }

    /// An app as a window gets it, with its window open at `scale`. Its page
    /// was laid out for a window at `expected`.
    fn open(expected: f64, scale: f64, view: impl FnOnce() -> ViewNode) -> App {
        let mut app = App::builder()
            .size(LogicalSize::new(SIZE.0, SIZE.1))
            .build()
            .expect("an app");
        let document = app.document().clone();
        document.adopt_stylesheet(&look::SHEET).expect("the sheet");
        document.set_phase_timing(true).expect("phase times");
        let viewport = ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, expected);
        document
            .set_viewport(viewport.expect("a viewport"))
            .expect("the expected window");
        app.mount(view).expect("the page mounts");
        let physical = |length: f64| (length * scale).round() as u32;
        let window = ViewportMetrics::from_physical_size(physical(SIZE.0), physical(SIZE.1), scale);
        app.event(PlatformEvent::Resized(window.expect("a window")))
            .expect("the window's size");
        app
    }

    fn draw(app: &mut App, started: Instant) {
        let frame = app
            .render(started.elapsed().as_secs_f64() * 1000.0)
            .expect("a frame");
        std::hint::black_box(&frame);
    }

    /// Whether the window draws after a pointer move, as the event loop
    /// decides it.
    fn move_needs_a_frame(app: &App) -> bool {
        !app.is_settled()
    }

    /// Runs the page as the event loop does when no input comes, and returns
    /// its wake-ups and frames a minute.
    fn idle(app: &mut App, seconds: f64) -> (f64, f64) {
        let started = Instant::now();
        // The first frames, and what they start.
        for _ in 0..3 {
            draw(app, started);
        }
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        let (mut wakes, mut frames) = (0_u32, 0_u32);
        loop {
            let pending = app.dispatch_pending_events().expect("the pending events");
            let mut until = app.next_wakeup();
            if app.is_animating() || app.needs_redraw() {
                draw(app, started);
                frames += 1;
                // The loop turns once more before it sleeps.
                until = if app.is_animating() || app.needs_redraw() {
                    Some(Instant::now() + FRAME)
                } else {
                    app.next_wakeup()
                };
            } else if pending {
                until = Some(Instant::now());
            }
            let until = until.unwrap_or(end).min(end);
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
            if Instant::now() >= end {
                break;
            }
            wakes += 1;
        }
        let a_minute = 60.0 / seconds;
        (f64::from(wakes) * a_minute, f64::from(frames) * a_minute)
    }

    pub fn run() {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let value = |name: &str| {
            let at = arguments.iter().position(|argument| argument == name)?;
            arguments.get(at + 1).cloned()
        };
        let seconds: f64 = value("--idle").map_or(6.0, |text| text.parse().expect("seconds"));
        let mut report = Report(Vec::new());

        report.add("memory before, MB", memory());
        let text = create_signal("Row number 5".to_owned());
        // Each start is a new document; the process and its fonts are warm
        // from the second on.
        for (name, expected, scale) in [
            ("start 10,000 nodes, cold", 1.0, 1.0),
            ("start 10,000 nodes", 1.0, 1.0),
            ("start 10,000 nodes, laid out at 1 for 1.25", 1.0, 1.25),
            ("start 10,000 nodes, laid out at 1.25", 1.25, 1.25),
        ] {
            let mut times = Vec::new();
            for run in 0..if name.ends_with("cold") { 1 } else { 5 } {
                let started = Instant::now();
                let mut app = open(expected, scale, move || page(text));
                draw(&mut app, started);
                times.push(milliseconds(started));
                if run == 4 {
                    phases(&mut report, &app, name, 1);
                }
            }
            report.times(name, times);
        }

        let started = Instant::now();
        let mut app = open(1.0, 1.0, move || page(text));
        draw(&mut app, started);
        report.add("memory with 10,000 nodes, MB", memory());
        app.document().take_phase_times().expect("phase times");

        const CHANGES: usize = 40;
        let mut times = Vec::new();
        for index in 0..CHANGES {
            let change = Instant::now();
            text.set(format!("Changed {index}"));
            draw(&mut app, started);
            times.push(milliseconds(change));
        }
        report.times("one text change", times);
        phases(&mut report, &app, "one text change", CHANGES);

        // The wheel moves the page a little in every frame, as when it is
        // turned without a stop.
        let mut times = Vec::new();
        for _ in 0..120 {
            let frame = Instant::now();
            app.event(PlatformEvent::Wheel {
                x: 600.0,
                y: 400.0,
                delta_x: 0.0,
                delta_y: 37.0,
                delta_mode: Default::default(),
                modifiers: Default::default(),
            })
            .expect("the wheel");
            app.dispatch_pending_events().expect("the scroll event");
            draw(&mut app, started);
            times.push(milliseconds(frame));
        }
        report.times("one frame of scrolling", times);
        phases(&mut report, &app, "one frame of scrolling", 120);

        // The scroll bars of macOS fade after the last scroll and need frames
        // until then, which are not the pointer's.
        let scrolled = Instant::now();
        while !app.is_settled() && scrolled.elapsed() < Duration::from_secs(5) {
            draw(&mut app, started);
            std::thread::sleep(Duration::from_millis(8));
        }
        report.add(
            "from the last scroll to a still page, ms",
            milliseconds(scrolled),
        );

        // Within one row, and from row to row, which changes the hovered one.
        for (name, step) in [
            ("a pointer move in one row", 0.0),
            ("a pointer move to the next row", 30.0),
        ] {
            let mut times = Vec::new();
            let mut frames = 0;
            for index in 0..200_u16 {
                let (x, y) = (
                    300.0 + f32::from(index % 100),
                    100.0 + step * f32::from(index % 20),
                );
                let moved = Instant::now();
                app.event(PlatformEvent::Pointer {
                    pointer_id: 0,
                    phase: PointerPhase::Move,
                    x,
                    y,
                    button: PointerButton::Other(0),
                    modifiers: Default::default(),
                })
                .expect("a move");
                app.cursor_icon(x, y).expect("a cursor");
                if move_needs_a_frame(&app) {
                    draw(&mut app, started);
                    frames += 1;
                }
                times.push(milliseconds(moved));
            }
            report.times(name, times);
            report.add(&format!("{name}, frames for 200"), f64::from(frames));
            phases(&mut report, &app, name, 200);
        }
        report.add("memory after the changes, MB", memory());
        drop(app);

        let pages: [(&str, fn() -> ViewNode); 4] = [
            ("still page", || view! { <p>"Nothing moves here."</p> }),
            (
                "focused field",
                || view! { <input id="field" value="Text" /> },
            ),
            (
                "visible animation",
                || view! { <div class="turning"></div> },
            ),
            ("animation far below the window", || {
                view! { <div class="far"><div class="turning"></div></div> }
            }),
        ];
        for (name, build) in pages {
            let mut app = open(1.0, 1.0, build);
            app.event(PlatformEvent::Focused(true)).expect("the focus");
            if let Some(field) = app.document().element_by_id("field").expect("a lookup") {
                field.focus().expect("the field takes the focus");
            }
            let (wakes, frames) = idle(&mut app, seconds);
            report.add(&format!("idle, {name}: wake-ups a minute"), wakes);
            report.add(&format!("idle, {name}: frames a minute"), frames);
        }
        report.add("memory at the end, MB", memory());
        if let Some(file) = value("--json") {
            std::fs::write(file, report.json()).expect("the results are written");
        }
    }

    /// The mean time in each part of the engine since the last call.
    fn phases(report: &mut Report, app: &App, name: &str, count: usize) {
        let times = app.document().take_phase_times().expect("phase times");
        for (part, time) in [
            ("style", times.style),
            ("layout", times.layout),
            ("recording", times.paint_recording),
            ("scene", times.scene),
            ("other", times.other),
        ] {
            let mean = time.as_secs_f64() * 1000.0 / count as f64;
            report.add(&format!("{name}, {part}, mean ms"), mean);
        }
    }

    /// What the process holds in memory now, in MB: the working set on
    /// Windows, the resident set on Linux and macOS.
    #[cfg(target_os = "windows")]
    fn memory() -> f64 {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut counters = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        // SAFETY: `counters` is live and `size` is its size.
        unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) }
            .expect("the process's memory");
        counters.WorkingSetSize as f64 / 1e6
    }

    #[cfg(target_os = "linux")]
    fn memory() -> f64 {
        let status = std::fs::read_to_string("/proc/self/status").expect("the process's status");
        let resident = status.lines().find_map(|line| line.strip_prefix("VmRSS:"));
        let kilobytes = resident.and_then(|text| text.trim().strip_suffix(" kB"));
        kilobytes
            .and_then(|text| text.trim().parse::<f64>().ok())
            .expect("the resident set")
            * 1024.0
            / 1e6
    }
}
