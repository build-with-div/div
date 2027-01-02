//! The frames that a real window shows in a second, and the processor time
//! they take.
//!
//! Run it in release with the platform's feature, on a desktop that shows the
//! window: `cargo run --release -p divui --features macos --example
//! window_frames [-- SCENE SECONDS WIDTH HEIGHT]`, or `linux` or `windows`.
//! The scenes are:
//!
//! - `boxes`: 100 elements with an endless CSS animation each;
//! - `scroll`: a list of 2,000 rows that scrolls a little in every frame;
//! - `small`: one box of 40 pixels that changes its color in every frame;
//! - `still`: a page on which nothing happens.
//!
//! `DIV_RENDERER` chooses what draws the window. The first second is left
//! out, as a window starts on the processor. The processor time, of all the
//! app's threads, is read on macOS and Linux only. It is a measurement, not a
//! test.

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() {
    eprintln!("window_frames needs the `linux`, `macos` or `windows` feature of its platform");
    std::process::exit(2);
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), div::Error> {
    frames::run()
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
mod frames {
    use div::prelude::*;
    use div::stylesheet;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    /// Before the times count.
    const WARM_UP: Duration = Duration::from_secs(1);

    stylesheet!(look {
        body { margin: 0; font-family: sans-serif; background-color: #fff; }
        ul { margin: 0; padding: 0; list-style: none; }
        li { display: flex; gap: 8px; padding: 4px 8px; border-bottom: 1px solid #ddd; }
        li span { flex: 1; color: #222; }
        .list { height: 100vh; overflow-y: scroll; }
        .boxes { display: flex; flex-wrap: wrap; gap: 16px; padding: 16px; }
        .box { width: 48px; height: 48px; border-radius: 8px; background-color: #07c; animation: turn 2s linear infinite; }
        .small { width: 40px; height: 40px; }
        @keyframes turn { to { transform: rotate(360deg); } }
    });

    /// What happens in frame `n`.
    type Step = Rc<dyn Fn(u64)>;

    fn scene(name: &str) -> (ViewNode, Option<Step>) {
        match name {
            "boxes" => {
                let boxes: Vec<ViewNode> = (0..100)
                    .map(|_| view! { <div class="box"></div> })
                    .collect();
                (
                    view! { <div class="boxes">{boxes}</div> },
                    Some(Rc::new(|_| {})),
                )
            }
            "scroll" => {
                let rows: Vec<ViewNode> = (0..2_000)
                    .map(|row| view! { <li><span>{format!("Row {row} of a long list")}</span><span>"with two words"</span></li> })
                    .collect();
                let list = create_node_ref();
                let view = view! { <div class="list" ref={list}><ul>{rows}</ul></div> };
                let step = move |frame: u64| {
                    if let Some(list) = list.get() {
                        // Down and up again, 8 pixels a frame.
                        let place = frame % 2_000;
                        list.scroll_to(0.0, 8.0 * place.min(2_000 - place) as f64)
                            .expect("the list scrolls");
                    }
                };
                (view, Some(Rc::new(step)))
            }
            "small" => {
                let hue = create_signal(0);
                let view = view! {
                    <div class="small" style:background-color={move || format!("hsl({} 80% 50%)", hue.get())}></div>
                };
                (view, Some(Rc::new(move |frame| hue.set(frame % 360))))
            }
            "still" => (view! { <p>"Nothing happens here."</p> }, None),
            other => panic!("no scene {other}: boxes, scroll, small or still"),
        }
    }

    /// The processor time of this process so far, where it is known.
    #[cfg(unix)]
    fn processor() -> Option<Duration> {
        #[repr(C)]
        struct Time {
            seconds: std::ffi::c_long,
            nanoseconds: std::ffi::c_long,
        }
        extern "C" {
            fn clock_gettime(clock: std::ffi::c_int, time: *mut Time) -> std::ffi::c_int;
        }
        // CLOCK_PROCESS_CPUTIME_ID
        let clock = if cfg!(target_os = "macos") { 12 } else { 2 };
        let mut time = Time {
            seconds: 0,
            nanoseconds: 0,
        };
        // SAFETY: the call writes one `timespec`, which on these 64-bit
        // systems is two C longs.
        let done = unsafe { clock_gettime(clock, &mut time) } == 0;
        done.then(|| Duration::new(time.seconds as u64, time.nanoseconds as u32))
    }

    #[cfg(not(unix))]
    fn processor() -> Option<Duration> {
        None
    }

    #[derive(Default)]
    struct Times {
        /// When counting started, and the processor time then.
        start: Option<(Instant, Option<Duration>)>,
        frames: Vec<Instant>,
    }

    impl Times {
        fn report(&self, scene: &str, length: Duration) {
            let (start, used) = self.start.expect("the time has come");
            let seconds = start.elapsed().as_secs_f64();
            let mut gaps: Vec<f64> = (self.frames.windows(2))
                .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0)
                .collect();
            gaps.sort_by(f64::total_cmp);
            let at = |part: f64| {
                let last = gaps.len().saturating_sub(1);
                gaps.get((last as f64 * part).round() as usize)
                    .copied()
                    .unwrap_or(f64::NAN)
            };
            print!(
                "{scene:<8}{:>7.1} frames/s  gap ms: median {:>6.2}  p95 {:>6.2}  p99 {:>6.2}  max {:>7.2}",
                self.frames.len() as f64 / length.as_secs_f64(),
                at(0.5),
                at(0.95),
                at(0.99),
                at(1.0),
            );
            if let (Some(before), Some(now)) = (used, processor()) {
                let share = (now - before).as_secs_f64() / seconds * 100.0;
                print!("  processor {share:>6.1}%");
            }
            println!();
        }
    }

    fn each_frame(
        document: Document,
        number: u64,
        step: Step,
        times: Rc<std::cell::RefCell<Times>>,
    ) {
        let next = document.clone();
        document.request_animation_frame(move |_| {
            step(number);
            let counts = times.borrow().start.is_some();
            if counts {
                times.borrow_mut().frames.push(Instant::now());
            }
            each_frame(next, number + 1, step, times);
        });
    }

    pub fn run() -> Result<(), Error> {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        let number = |index: usize, otherwise: f64| {
            arguments.get(index).map_or(otherwise, |text| {
                text.parse().expect("SECONDS, WIDTH and HEIGHT are numbers")
            })
        };
        let name = arguments.first().map_or("boxes", String::as_str).to_owned();
        let length = Duration::from_secs_f64(number(1, 4.0));
        let app = App::builder()
            .title("Div frames")
            .size(LogicalSize::new(number(2, 1280.0), number(3, 800.0)))
            .build()?;
        app.document().adopt_stylesheet(&look::SHEET)?;
        let times = Rc::new(std::cell::RefCell::new(Times::default()));
        app.run(move || {
            let (view, step) = scene(&name);
            let started = times.clone();
            div::task::spawn_local(async move {
                div::task::time::sleep(WARM_UP).await;
                started.borrow_mut().start = Some((Instant::now(), processor()));
                div::task::time::sleep(length).await;
                started.borrow().report(&name, length);
                div::app::exit();
            })
            .detach();
            if let Some(step) = step {
                each_frame(current_document(), 0, step, times);
            }
            view
        })
    }
}
