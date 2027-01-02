//! What a window shows on a Mac's screen is what Div draws without a window,
//! whether the processor or Metal draws it, also after a change that covers
//! only a part of the window and after the window got another size. On a
//! virtual Mac the processor draws it also where Metal is asked for.
//!
//! Each renderer has a process of its own, as winit has one event loop in a
//! process. The window comes to the front for about a second. Without the
//! feature `macos` on a Mac the test does nothing.

#[cfg(all(feature = "macos", target_os = "macos"))]
#[path = "support/mac_desktop.rs"]
mod mac_desktop;

#[cfg(all(feature = "macos", target_os = "macos"))]
mod check {
    use crate::mac_desktop as mac;
    use div::{App, BackendPreference, Document, Element, LogicalSize, RenderOptions};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const TITLE: &str = "Div window pixels";
    const SIZE: (f64, f64) = (420.0, 300.0);
    const LARGER: (f64, f64) = (640.0, 330.0);

    /// Solid colors, which a display's own profile would shift, and text.
    const PAGE: [(&str, &str); 5] = [
        (
            "left:0;top:0;width:60px;height:60px;background-color:#f00",
            "",
        ),
        (
            "left:60px;top:0;width:60px;height:60px;background-color:#0a0",
            "",
        ),
        (
            "left:120px;top:0;width:60px;height:60px;background-color:#07c",
            "",
        ),
        (
            "left:250px;top:120px;width:20px;height:20px;background-color:#808080",
            "",
        ),
        (
            "left:10px;top:200px;font:20px Helvetica;color:#000",
            "What the screen shows",
        ),
    ];
    /// The part that changes: it lies across two tiles of a software frame.
    const CHANGING: &str = "left:240px;top:110px;width:40px;height:40px;background-color:";

    fn add(document: &Document, style: &str, text: &str) -> Element {
        let element = Element::create(document, "div").unwrap();
        element
            .set_attribute("style", &format!("position:absolute;{style}"))
            .unwrap();
        element.set_text(text).unwrap();
        document.body().append_child(&element).unwrap();
        element
    }

    /// The page as Div draws it without a window.
    fn expected(size: (f64, f64), scale: f64, color: &str) -> mac::Picture {
        let metrics = div::ViewportMetrics::from_logical_size(size.0, size.1, scale).unwrap();
        let options = div::EngineOptions {
            raster_configuration: div::RasterConfiguration::macos_grayscale(),
            ..Default::default()
        };
        let app = div::HeadlessApp::with_options(metrics, options).unwrap();
        fill(app.document(), color);
        let bitmap = app.render(RenderOptions::default()).unwrap();
        let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
        let rows = bitmap.pixels().chunks(bitmap.stride()).take(height);
        let pixels = rows.flat_map(|row| row[..width * 4].as_chunks().0.to_vec());
        (width, height, pixels.collect())
    }

    fn fill(document: &Document, color: &str) -> Element {
        let body = document.body();
        body.set_attribute("style", "margin:0;background-color:#fff")
            .unwrap();
        let changing = add(document, &format!("{CHANGING}{color}"), "");
        for (style, text) in PAGE {
            add(document, style, text);
        }
        changing
    }

    /// How many pixels differ by more than `tolerance` in a channel. The
    /// corners are left out: macOS rounds those of a window.
    fn different(one: &mac::Picture, other: &mac::Picture, tolerance: u8) -> usize {
        let (width, height, _) = *one;
        assert_eq!((width, height), (other.0, other.1), "the size");
        let corner = 60;
        let inside = |at: usize| {
            let (x, y) = (at % width, at / width);
            let near = |place: usize, length: usize| place < corner || place + corner >= length;
            !(near(x, width) && near(y, height))
        };
        (one.2.iter().zip(&other.2).enumerate())
            .filter(|(at, (one, other))| {
                inside(*at) && (0..3).any(|c| one[c].abs_diff(other[c]) > tolerance)
            })
            .count()
    }

    /// The part of the window below its title bar.
    fn content(window: mac::Window) -> Option<mac::Picture> {
        let (width, height, pixels) = mac::on_screen(window)?;
        let [_, _, _, inner] = mac::area(window)?;
        let bar = height.checked_sub(inner as usize)?;
        Some((width, height - bar, pixels[bar * width..].to_vec()))
    }

    /// Wait until the screen shows `wanted`.
    fn shows(window: mac::Window, wanted: &mac::Picture, metal: bool, what: &str) {
        // A color comes back from the screen's own profile up to five steps
        // off. Metal draws the edges of letters its own way.
        let allowed = if metal { wanted.2.len() / 200 } else { 0 };
        let start = Instant::now();
        loop {
            let found = content(window).expect("a picture of the window");
            let same_size = (found.0, found.1) == (wanted.0, wanted.1);
            let wrong = same_size.then(|| different(&found, wanted, 6));
            if wrong.is_some_and(|wrong| wrong <= allowed) {
                println!(
                    "mac_window_pixels: {what}: {} pixels differ",
                    wrong.unwrap()
                );
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "{what}: {wrong:?} of {} pixels differ, at most {allowed} may; {:?} for {:?}",
                wanted.2.len(),
                (found.0, found.1),
                (wanted.0, wanted.1),
            );
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    pub fn run(renderer: &str) {
        let backend = if renderer == "metal" {
            BackendPreference::Vulkan
        } else {
            BackendPreference::Software
        };
        let metal = renderer == "metal" && !mac::is_virtual();
        let app = App::builder()
            .title(TITLE)
            .size(LogicalSize::new(SIZE.0, SIZE.1))
            .backend(backend)
            .build()
            .unwrap();
        let changing = fill(app.document(), "#fc0");
        // The user's thread cannot have the page, so a frame callback looks
        // for the color it asks for.
        let color = Arc::new(Mutex::new(None::<&str>));
        follow(app.document().clone(), changing, color.clone());
        let user = std::thread::spawn(move || {
            let played = std::panic::catch_unwind(|| {
                let start = Instant::now();
                let window = loop {
                    let found = mac::windows().into_iter().find(|w| mac::title(*w) == TITLE);
                    if let Some(window) = found {
                        break window;
                    }
                    assert!(start.elapsed() < Duration::from_secs(20), "no window");
                    std::thread::sleep(Duration::from_millis(20));
                };
                let scale = f64::from(mac::area(window).unwrap()[2]) / SIZE.0;
                if content(window).is_none() {
                    println!("mac_window_pixels: skipped, no pictures of windows here");
                    return mac::close(window);
                }
                let wanted = expected(SIZE, scale, "#fc0");
                shows(window, &wanted, metal, "the first page");
                *color.lock().unwrap() = Some("#3c2");
                let wanted = expected(SIZE, scale, "#3c2");
                shows(window, &wanted, metal, "a part that changed");
                mac::with(window, |native, _| {
                    let size = objc2_foundation::NSSize::new(LARGER.0, LARGER.1);
                    native.setContentSize(size);
                });
                let wanted = expected(LARGER, scale, "#3c2");
                shows(window, &wanted, metal, "a larger window");
                if metal {
                    assert!(!mac::shows_a_frame(window), "Metal did not take over");
                } else {
                    assert!(mac::shows_a_frame(window), "no software frame");
                }
                mac::close(window);
            });
            if played.is_err() {
                std::process::exit(1);
            }
        });
        app.run_document().unwrap();
        user.join().unwrap();
        println!("mac_window_pixels: {renderer}: ok");
    }

    fn follow(document: Document, changing: Element, color: Arc<Mutex<Option<&'static str>>>) {
        let next = document.clone();
        document.request_animation_frame(move |_| {
            if let Some(color) = color.lock().unwrap().take() {
                changing
                    .set_attribute("style", &format!("position:absolute;{CHANGING}{color}"))
                    .unwrap();
            }
            follow(next, changing, color);
        });
    }
}

#[cfg(all(feature = "macos", target_os = "macos"))]
fn main() {
    if let Some(renderer) = std::env::args()
        .nth(1)
        .filter(|name| !name.starts_with('-'))
    {
        return check::run(&renderer);
    }
    for renderer in ["processor", "metal"] {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg(renderer)
            .env_remove("DIV_RENDERER")
            .status()
            .unwrap();
        assert!(status.success(), "{renderer}: {status}");
    }
}

#[cfg(not(all(feature = "macos", target_os = "macos")))]
fn main() {}
